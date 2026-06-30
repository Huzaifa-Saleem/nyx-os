//! The IPC registry: named ports, FIFO mailboxes, and capability delegation.

use std::collections::{BTreeMap, VecDeque};

use nyx_core::{Capability, Subject};

use crate::port::{Endpoint, Message, PortId};

/// Errors from IPC operations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IpcError {
    NoSuchPort(PortId),
    NoSuchName(String),
    NameTaken(String),
}

impl std::fmt::Display for IpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            IpcError::NoSuchPort(p) => write!(f, "no such port: {p:?}"),
            IpcError::NoSuchName(n) => write!(f, "no port named '{n}'"),
            IpcError::NameTaken(n) => write!(f, "port name '{n}' is already registered"),
        }
    }
}

impl std::error::Error for IpcError {}

/// An in-memory IPC bus: the microkernel duty of routing messages and
/// delegating capabilities between services.
#[derive(Clone, Debug, Default)]
pub struct Ipc {
    next: u64,
    ports: BTreeMap<PortId, Endpoint>,
    names: BTreeMap<String, PortId>,
    mailboxes: BTreeMap<PortId, VecDeque<Message>>,
    /// Capabilities each subject has accepted via delegation, keyed by id.
    held: BTreeMap<String, Vec<Capability>>,
}

impl Ipc {
    pub fn new() -> Self {
        Ipc::default()
    }

    /// Create a named port owned by `owner`. Names are a simple service-
    /// discovery registry and must be unique.
    pub fn create_port(&mut self, owner: &Subject, name: &str) -> Result<PortId, IpcError> {
        if self.names.contains_key(name) {
            return Err(IpcError::NameTaken(name.to_string()));
        }
        self.next += 1;
        let id = PortId(self.next);
        self.ports.insert(id, Endpoint { id, name: name.to_string(), owner: owner.clone() });
        self.names.insert(name.to_string(), id);
        self.mailboxes.insert(id, VecDeque::new());
        Ok(id)
    }

    /// Resolve a port by name (service discovery).
    pub fn lookup(&self, name: &str) -> Option<PortId> {
        self.names.get(name).copied()
    }

    pub fn endpoint(&self, id: PortId) -> Option<&Endpoint> {
        self.ports.get(&id)
    }

    /// Deliver a message to a port.
    pub fn send(&mut self, to: PortId, msg: Message) -> Result<(), IpcError> {
        let mb = self.mailboxes.get_mut(&to).ok_or(IpcError::NoSuchPort(to))?;
        mb.push_back(msg);
        Ok(())
    }

    /// Deliver to a port by name.
    pub fn send_to(&mut self, name: &str, msg: Message) -> Result<(), IpcError> {
        let id = self.lookup(name).ok_or_else(|| IpcError::NoSuchName(name.to_string()))?;
        self.send(id, msg)
    }

    /// Receive the next message (FIFO). Any capabilities it carries are
    /// **accepted into the receiving port owner's held set** — this is the act
    /// of delegation taking effect.
    pub fn recv(&mut self, port: PortId) -> Option<Message> {
        let msg = self.mailboxes.get_mut(&port)?.pop_front()?;
        if !msg.capabilities.is_empty() {
            if let Some(owner) = self.ports.get(&port).map(|e| e.owner.id.clone()) {
                let entry = self.held.entry(owner).or_default();
                entry.extend(msg.capabilities.iter().cloned());
            }
        }
        Some(msg)
    }

    /// Number of queued messages on a port.
    pub fn pending(&self, port: PortId) -> usize {
        self.mailboxes.get(&port).map(VecDeque::len).unwrap_or(0)
    }

    /// Capabilities a subject has accepted via IPC.
    pub fn held_capabilities(&self, subject_id: &str) -> &[Capability] {
        self.held.get(subject_id).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Whether `subject_id` holds (via delegation) a capability implying
    /// `required`.
    pub fn has_capability(&self, subject_id: &str, required: &Capability) -> bool {
        self.held_capabilities(subject_id)
            .iter()
            .any(|c| c.implies(required))
    }
}
