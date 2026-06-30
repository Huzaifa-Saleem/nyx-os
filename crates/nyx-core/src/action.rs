//! Agentic actions: a bundle of capabilities an agent needs to do one thing.
//!
//! When Aria proposes "send 3 emails", that's an [`Action`] requiring
//! `Mail:Send`. Authorizing it is all-or-nothing: the broker only consumes
//! one-shot grants once *every* required capability is satisfied, so a partly
//! denied action never half-executes.

use crate::broker::{ConsentRequest, Decision, PermissionBroker};
use crate::capability::{Capability, Subject};

/// The result of authorizing an [`Action`].
#[derive(Clone, Debug)]
pub enum ActionAuthorization {
    /// Every required capability is satisfied; the action may proceed.
    Authorized,
    /// One or more capabilities need the user's consent first.
    NeedsConsent(Vec<ConsentRequest>),
    /// One or more capabilities are explicitly denied; the action is blocked.
    Rejected(Vec<Capability>),
}

impl ActionAuthorization {
    pub fn is_authorized(&self) -> bool {
        matches!(self, ActionAuthorization::Authorized)
    }
}

/// A named action an agent wants to perform, and the capabilities it needs.
#[derive(Clone, Debug)]
pub struct Action {
    pub name: String,
    pub subject: Subject,
    pub required: Vec<Capability>,
}

impl Action {
    pub fn new(subject: Subject, name: impl Into<String>, required: Vec<Capability>) -> Self {
        Action { subject, name: name.into(), required }
    }
}

impl PermissionBroker {
    /// Authorize an action atomically. Evaluates every required capability
    /// without side effects; only if all are allowed does it consume one-shot
    /// grants and record the authorization.
    pub fn authorize(&mut self, action: &Action) -> ActionAuthorization {
        let mut denied = Vec::new();
        let mut prompts = Vec::new();
        for cap in &action.required {
            match self.evaluate(&action.subject, cap) {
                Decision::Deny => denied.push(cap.clone()),
                Decision::Prompt => prompts.push(ConsentRequest {
                    subject: action.subject.clone(),
                    capability: cap.clone(),
                    rationale: action.name.clone(),
                }),
                Decision::Allow => {}
            }
        }
        if !denied.is_empty() {
            return ActionAuthorization::Rejected(denied);
        }
        if !prompts.is_empty() {
            return ActionAuthorization::NeedsConsent(prompts);
        }
        // Everything is allowed — commit (consume one-shots) and audit.
        for cap in &action.required {
            let _ = self.check(&action.subject, cap, &action.name);
        }
        self.record_action(
            &action.subject.id,
            format!("{} ({} capabilities)", action.name, action.required.len()),
        );
        ActionAuthorization::Authorized
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::broker::{Duration, PermissionBroker};
    use crate::capability::{Access, Scope};

    fn send_emails() -> Action {
        Action::new(
            Subject::agent("aria"),
            "Send 3 emails",
            vec![Capability::new(Scope::Mail, Access::Send)],
        )
    }

    #[test]
    fn action_needs_consent_then_authorizes() {
        let mut b = PermissionBroker::new();
        let action = send_emails();
        // No standing grant → consent required.
        assert!(matches!(b.authorize(&action), ActionAuthorization::NeedsConsent(_)));
        // User clicks "Allow once".
        b.grant(&action.subject, Capability::new(Scope::Mail, Access::Send), Duration::Once);
        assert!(matches!(b.authorize(&action), ActionAuthorization::Authorized));
        // The one-shot is consumed → the next attempt prompts again.
        assert!(matches!(b.authorize(&action), ActionAuthorization::NeedsConsent(_)));
    }

    #[test]
    fn multi_capability_action_blocks_on_the_missing_one() {
        let mut b = PermissionBroker::new();
        let subject = Subject::agent("aria");
        let action = Action::new(
            subject.clone(),
            "Draft replies from inbox",
            vec![
                Capability::new(Scope::Mail, Access::Read),
                Capability::new(Scope::Calendar, Access::Read),
            ],
        );
        // Grant only one of the two.
        b.grant(&subject, Capability::new(Scope::Mail, Access::Read), Duration::Always);
        match b.authorize(&action) {
            ActionAuthorization::NeedsConsent(reqs) => {
                assert_eq!(reqs.len(), 1);
                assert_eq!(reqs[0].capability.scope, Scope::Calendar);
            }
            other => panic!("expected consent for calendar, got {other:?}"),
        }
    }

    #[test]
    fn denied_capability_rejects_action() {
        let mut b = PermissionBroker::new();
        let subject = Subject::agent("aria");
        b.deny(&subject, Capability::new(Scope::Mail, Access::Send));
        let action = send_emails();
        assert!(matches!(b.authorize(&action), ActionAuthorization::Rejected(_)));
    }
}
