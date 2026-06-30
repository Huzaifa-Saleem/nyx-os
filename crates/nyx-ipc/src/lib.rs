//! # nyx-ipc
//!
//! Inter-service communication for Nyx: **named message ports** with FIFO
//! mailboxes, plus **capability delegation** — because in a capability OS,
//! handing a capability to another service over a port *is* how authority is
//! delegated. This is the in-memory model of the microkernel's core duty.
//!
//! ```
//! use nyx_ipc::{Ipc, Message};
//! use nyx_core::{Subject, Capability, Scope, Access};
//!
//! let mut ipc = Ipc::new();
//! let netd = Subject::system("netd");
//! let aria = Subject::agent("aria");
//!
//! // Aria publishes an inbox; other services discover it by name.
//! let inbox = ipc.create_port(&aria, "aria.inbox").unwrap();
//!
//! // netd delegates a Network:Send capability to Aria over the port.
//! let msg = Message::text(netd, "you may use the network")
//!     .with_capability(Capability::new(Scope::Network, Access::Send));
//! ipc.send_to("aria.inbox", msg).unwrap();
//!
//! let received = ipc.recv(inbox).unwrap();
//! assert_eq!(received.text_body(), "you may use the network");
//!
//! // Delegation took effect: Aria now holds the capability.
//! assert!(ipc.has_capability("aria", &Capability::new(Scope::Network, Access::Send)));
//! ```

mod ipc;
mod port;

pub use ipc::{Ipc, IpcError};
pub use port::{Endpoint, Message, PortId};

#[cfg(test)]
mod tests {
    use super::*;
    use nyx_core::{Access, Capability, Scope, Subject};

    #[test]
    fn create_lookup_and_name_uniqueness() {
        let mut ipc = Ipc::new();
        let svc = Subject::system("netd");
        let id = ipc.create_port(&svc, "netd.ctl").unwrap();
        assert_eq!(ipc.lookup("netd.ctl"), Some(id));
        assert_eq!(ipc.endpoint(id).unwrap().owner.id, "netd");
        assert!(matches!(
            ipc.create_port(&svc, "netd.ctl"),
            Err(IpcError::NameTaken(_))
        ));
    }

    #[test]
    fn fifo_send_and_receive() {
        let mut ipc = Ipc::new();
        let a = Subject::app("a");
        let b = Subject::app("b");
        let port = ipc.create_port(&b, "b.inbox").unwrap();
        ipc.send(port, Message::text(a.clone(), "first")).unwrap();
        ipc.send_to("b.inbox", Message::text(a.clone(), "second")).unwrap();
        assert_eq!(ipc.pending(port), 2);
        assert_eq!(ipc.recv(port).unwrap().text_body(), "first");
        assert_eq!(ipc.recv(port).unwrap().text_body(), "second");
        assert!(ipc.recv(port).is_none());
    }

    #[test]
    fn send_errors() {
        let mut ipc = Ipc::new();
        let a = Subject::app("a");
        assert!(matches!(
            ipc.send(PortId(999), Message::new(a.clone())),
            Err(IpcError::NoSuchPort(_))
        ));
        assert!(matches!(
            ipc.send_to("nope", Message::new(a)),
            Err(IpcError::NoSuchName(_))
        ));
    }

    #[test]
    fn capability_delegation_on_receive() {
        let mut ipc = Ipc::new();
        let files_svc = Subject::system("filesd");
        let editor = Subject::app("com.acme.editor");
        let port = ipc.create_port(&editor, "editor.inbox").unwrap();

        // Before delegation, the editor holds nothing.
        assert!(!ipc.has_capability("com.acme.editor", &Capability::new(Scope::Files, Access::Read)));

        // filesd delegates read/write on a specific path.
        let cap = Capability::named(Scope::Files, Access::ReadWrite, "~/Projects");
        ipc.send(port, Message::text(files_svc, "granted").with_capability(cap)).unwrap();
        ipc.recv(port).unwrap();

        // The editor now holds it, and ReadWrite implies Read.
        assert!(ipc.has_capability("com.acme.editor", &Capability::named(Scope::Files, Access::Read, "~/Projects")));
        // ...but not on a different path.
        assert!(!ipc.has_capability("com.acme.editor", &Capability::named(Scope::Files, Access::Read, "~/Secrets")));
        assert_eq!(ipc.held_capabilities("com.acme.editor").len(), 1);
    }

    #[test]
    fn capabilities_only_delegate_on_recv() {
        // A queued-but-unreceived message does not yet confer authority.
        let mut ipc = Ipc::new();
        let src = Subject::system("src");
        let dst = Subject::app("dst");
        let port = ipc.create_port(&dst, "dst.inbox").unwrap();
        ipc.send(port, Message::new(src).with_capability(Capability::new(Scope::Camera, Access::Read))).unwrap();
        assert!(!ipc.has_capability("dst", &Capability::new(Scope::Camera, Access::Read)));
        ipc.recv(port).unwrap();
        assert!(ipc.has_capability("dst", &Capability::new(Scope::Camera, Access::Read)));
    }
}
