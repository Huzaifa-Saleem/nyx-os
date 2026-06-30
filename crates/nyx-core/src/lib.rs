//! # nyx-core
//!
//! The Nyx OS core security model: **capability-based** authority plus a
//! **permission broker**. Apps and AI agents never act ambiently; they hold
//! [`Capability`]s, and every exercise of one flows through a
//! [`PermissionBroker`] that grants, denies, prompts, and audits.
//!
//! This is the logic behind the OS's permission prompts — including the
//! "Aria wants to send 3 emails — [Allow once] [Deny]" card:
//!
//! ```
//! use nyx_core::{
//!     Action, ActionAuthorization, Capability, PermissionBroker, Scope, Access, Subject, Duration,
//! };
//!
//! let mut broker = PermissionBroker::new();
//! let aria = Subject::agent("aria");
//!
//! // Aria proposes an action requiring one capability.
//! let action = Action::new(
//!     aria.clone(),
//!     "Send 3 drafted replies",
//!     vec![Capability::new(Scope::Mail, Access::Send)],
//! );
//!
//! // With no standing grant, the OS must ask the user.
//! match broker.authorize(&action) {
//!     ActionAuthorization::NeedsConsent(reqs) => assert_eq!(reqs.len(), 1),
//!     _ => unreachable!(),
//! }
//!
//! // The user taps "Allow once"; now the action authorizes.
//! broker.grant(&aria, Capability::new(Scope::Mail, Access::Send), Duration::Once);
//! assert!(broker.authorize(&action).is_authorized());
//!
//! // Every decision is in the tamper-evident audit log.
//! assert!(broker.audit().len() > 0);
//! ```

mod action;
mod broker;
mod capability;

pub use action::{Action, ActionAuthorization};
pub use broker::{
    AuditEvent, AuditKind, AuditLog, ConsentRequest, Decision, Duration, Outcome, PermissionBroker,
};
pub use capability::{Access, Capability, Scope, Selector, Subject, SubjectKind};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn end_to_end_consent_flow_is_audited() {
        let mut broker = PermissionBroker::new();
        let aria = Subject::agent("aria");
        let action = Action::new(
            aria.clone(),
            "Send 3 emails",
            vec![Capability::new(Scope::Mail, Access::Send)],
        );

        // 1) prompt, 2) user allows once, 3) authorized, 4) consumed → prompt again.
        assert!(!broker.authorize(&action).is_authorized());
        broker.grant(&aria, Capability::new(Scope::Mail, Access::Send), Duration::Once);
        assert!(broker.authorize(&action).is_authorized());
        assert!(!broker.authorize(&action).is_authorized());

        // The audit trail recorded an ActionAuthorized event for Aria.
        assert!(broker
            .audit()
            .for_subject("aria")
            .any(|e| e.kind == AuditKind::ActionAuthorized));
    }

    #[test]
    fn system_subject_and_app_subject_are_distinct() {
        let mut broker = PermissionBroker::new();
        let app = Subject::app("com.acme.editor");
        let cap = Capability::named(Scope::Files, Access::ReadWrite, "~/Projects");
        broker.grant(&app, cap.clone(), Duration::Always);
        // The grant is scoped to that app, not to a different agent.
        assert!(broker.check(&app, &cap, "").is_allowed());
        assert!(!broker
            .check(&Subject::agent("aria"), &cap, "")
            .is_allowed());
    }
}
