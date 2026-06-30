//! Capabilities: the unforgeable unit of authority in Nyx.
//!
//! Nothing in Nyx acts "as root". A subject (an app, or an AI agent like Aria)
//! can only touch a resource if it holds a [`Capability`] for it. A capability
//! names a [`Scope`] (which resource domain), an [`Access`] (what it may do),
//! and a [`Selector`] (which instances). One capability *implies* another when
//! it is at least as broad on every axis — that's the core check the
//! permission broker and the app sandbox both rely on.

use std::fmt;

use serde::{Deserialize, Serialize};

/// A resource domain the OS mediates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    Mail,
    Calendar,
    Contacts,
    Files,
    Camera,
    Microphone,
    Location,
    Network,
    Clipboard,
    Notifications,
    Screen,
    Browser,
    Shell,
}

impl Scope {
    /// A human label for prompts and the audit log.
    pub fn label(self) -> &'static str {
        match self {
            Scope::Mail => "Mail",
            Scope::Calendar => "Calendar",
            Scope::Contacts => "Contacts",
            Scope::Files => "Files",
            Scope::Camera => "Camera",
            Scope::Microphone => "Microphone",
            Scope::Location => "Location",
            Scope::Network => "Network",
            Scope::Clipboard => "Clipboard",
            Scope::Notifications => "Notifications",
            Scope::Screen => "Screen",
            Scope::Browser => "Browser",
            Scope::Shell => "Shell",
        }
    }
}

/// What a capability permits. Composite variants (`ReadWrite`) cover their
/// constituents.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Access {
    Read,
    Write,
    ReadWrite,
    Execute,
    Send,
}

impl Access {
    const READ: u8 = 0b0001;
    const WRITE: u8 = 0b0010;
    const EXEC: u8 = 0b0100;
    const SEND: u8 = 0b1000;

    /// The primitive permission bits this access grants.
    fn bits(self) -> u8 {
        match self {
            Access::Read => Self::READ,
            Access::Write => Self::WRITE,
            Access::ReadWrite => Self::READ | Self::WRITE,
            Access::Execute => Self::EXEC,
            Access::Send => Self::SEND,
        }
    }

    /// Whether holding `self` is enough to perform `required`.
    pub fn satisfies(self, required: Access) -> bool {
        (required.bits() & !self.bits()) == 0
    }

    pub fn label(self) -> &'static str {
        match self {
            Access::Read => "Read",
            Access::Write => "Write",
            Access::ReadWrite => "Read/Write",
            Access::Execute => "Execute",
            Access::Send => "Send",
        }
    }
}

/// Which instances within a scope a capability applies to.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Selector {
    /// Every instance in the scope.
    All,
    /// A single named instance (a path, a mailbox, a device id, …).
    Named(String),
}

impl Selector {
    /// Whether this selector covers (is at least as broad as) `other`.
    pub fn covers(&self, other: &Selector) -> bool {
        match (self, other) {
            (Selector::All, _) => true,
            (Selector::Named(a), Selector::Named(b)) => a == b,
            (Selector::Named(_), Selector::All) => false,
        }
    }
}

/// An authority over a resource: scope + access + selector.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Capability {
    pub scope: Scope,
    pub access: Access,
    pub selector: Selector,
}

impl Capability {
    /// A capability over every instance in a scope.
    pub fn new(scope: Scope, access: Access) -> Self {
        Capability { scope, access, selector: Selector::All }
    }

    /// A capability over a single named instance.
    pub fn named(scope: Scope, access: Access, name: impl Into<String>) -> Self {
        Capability { scope, access, selector: Selector::Named(name.into()) }
    }

    /// Whether holding `self` authorizes the action described by `required`.
    pub fn implies(&self, required: &Capability) -> bool {
        self.scope == required.scope
            && self.access.satisfies(required.access)
            && self.selector.covers(&required.selector)
    }
}

impl fmt::Display for Capability {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.scope.label(), self.access.label())?;
        if let Selector::Named(n) = &self.selector {
            write!(f, "({n})")?;
        }
        Ok(())
    }
}

/// Who is asking for authority.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubjectKind {
    /// An installed application.
    App,
    /// An AI agent (e.g. Aria) acting on the user's behalf.
    Agent,
    /// A trusted system component.
    System,
}

/// An identified principal that can hold or request capabilities.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Subject {
    pub id: String,
    pub kind: SubjectKind,
}

impl Subject {
    pub fn app(id: impl Into<String>) -> Self {
        Subject { id: id.into(), kind: SubjectKind::App }
    }
    pub fn agent(id: impl Into<String>) -> Self {
        Subject { id: id.into(), kind: SubjectKind::Agent }
    }
    pub fn system(id: impl Into<String>) -> Self {
        Subject { id: id.into(), kind: SubjectKind::System }
    }
}

impl fmt::Display for Subject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readwrite_implies_read_and_write() {
        let rw = Capability::new(Scope::Files, Access::ReadWrite);
        assert!(rw.implies(&Capability::new(Scope::Files, Access::Read)));
        assert!(rw.implies(&Capability::new(Scope::Files, Access::Write)));
        // ...but not execute.
        assert!(!rw.implies(&Capability::new(Scope::Files, Access::Execute)));
    }

    #[test]
    fn scope_must_match() {
        let mail = Capability::new(Scope::Mail, Access::Send);
        assert!(!mail.implies(&Capability::new(Scope::Calendar, Access::Send)));
    }

    #[test]
    fn all_selector_covers_named_but_not_vice_versa() {
        let all = Capability::new(Scope::Files, Access::Read);
        let one = Capability::named(Scope::Files, Access::Read, "~/notes.md");
        assert!(all.implies(&one));
        assert!(!one.implies(&all));
        assert!(one.implies(&Capability::named(Scope::Files, Access::Read, "~/notes.md")));
        assert!(!one.implies(&Capability::named(Scope::Files, Access::Read, "~/secrets")));
    }

    #[test]
    fn display_is_readable() {
        assert_eq!(Capability::new(Scope::Mail, Access::Send).to_string(), "Mail:Send");
        assert_eq!(
            Capability::named(Scope::Files, Access::Read, "~/a").to_string(),
            "Files:Read(~/a)"
        );
    }
}
