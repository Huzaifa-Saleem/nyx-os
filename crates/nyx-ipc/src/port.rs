//! Ports and messages — the units of inter-service communication.

use nyx_core::{Capability, Subject};

/// A message-port handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PortId(pub u64);

/// A registered port: an owner plus a discoverable name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoint {
    pub id: PortId,
    pub name: String,
    pub owner: Subject,
}

/// A message delivered to a port. Besides its byte payload it can carry
/// **capabilities** — and delivering a capability over a port is exactly how
/// authority is delegated between services in Nyx.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub from: Subject,
    pub bytes: Vec<u8>,
    pub capabilities: Vec<Capability>,
}

impl Message {
    pub fn new(from: Subject) -> Self {
        Message { from, bytes: Vec::new(), capabilities: Vec::new() }
    }

    /// A text message.
    pub fn text(from: Subject, body: &str) -> Self {
        Message { from, bytes: body.as_bytes().to_vec(), capabilities: Vec::new() }
    }

    /// Raw bytes.
    pub fn bytes(from: Subject, bytes: impl Into<Vec<u8>>) -> Self {
        Message { from, bytes: bytes.into(), capabilities: Vec::new() }
    }

    /// Attach a capability to delegate over the port.
    pub fn with_capability(mut self, cap: Capability) -> Self {
        self.capabilities.push(cap);
        self
    }

    /// The payload decoded as UTF-8 (lossily).
    pub fn text_body(&self) -> String {
        String::from_utf8_lossy(&self.bytes).into_owned()
    }
}
