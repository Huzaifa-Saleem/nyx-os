//! The permission broker: the single chokepoint that decides whether a
//! subject may exercise a capability, records every decision, and asks the
//! user when there is no standing answer.
//!
//! This is the logic behind the "Aria wants to send 3 emails — [Allow once]
//! [Deny]" card: an agent's request with no standing grant becomes a
//! [`Outcome::NeedsConsent`]; the user's choice becomes a [`Grant`] of some
//! [`Duration`]; and everything lands in the [`AuditLog`].

use crate::capability::{Capability, Subject};

/// How long a granted permission lasts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Duration {
    /// A single use; consumed the next time it authorizes something.
    Once,
    /// Until the session ends.
    Session,
    /// Persisted until explicitly revoked.
    Always,
}

/// The standing answer for a (subject, capability) pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Deny,
    /// No standing answer — the user must be asked.
    Prompt,
}

#[derive(Clone, Debug)]
struct Rule {
    subject_id: String,
    capability: Capability,
    allow: bool,
    duration: Duration,
}

/// A request surfaced to the user when there is no standing decision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConsentRequest {
    pub subject: Subject,
    pub capability: Capability,
    pub rationale: String,
}

/// The result of checking a capability.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Allowed { duration: Duration },
    Denied { reason: String },
    NeedsConsent(ConsentRequest),
}

impl Outcome {
    pub fn is_allowed(&self) -> bool {
        matches!(self, Outcome::Allowed { .. })
    }
}

/// What happened, for the audit trail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuditKind {
    Requested,
    Allowed,
    Denied,
    Granted,
    Revoked,
    ConsentNeeded,
    ActionAuthorized,
}

/// A single audit entry. `seq` is a monotonic logical clock (no wall-clock, so
/// the log is deterministic and testable).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditEvent {
    pub seq: u64,
    pub subject_id: String,
    pub kind: AuditKind,
    pub detail: String,
}

/// An append-only record of every brokered decision.
#[derive(Clone, Debug, Default)]
pub struct AuditLog {
    events: Vec<AuditEvent>,
    seq: u64,
}

impl AuditLog {
    fn record(&mut self, subject_id: &str, kind: AuditKind, detail: String) {
        self.seq += 1;
        self.events.push(AuditEvent {
            seq: self.seq,
            subject_id: subject_id.to_string(),
            kind,
            detail,
        });
    }

    pub fn events(&self) -> &[AuditEvent] {
        &self.events
    }

    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    /// Events involving a given subject.
    pub fn for_subject<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a AuditEvent> {
        self.events.iter().filter(move |e| e.subject_id == id)
    }
}

/// The capability authority. Holds standing grants/denials, consumes one-shot
/// grants, and writes the audit log.
#[derive(Clone, Debug, Default)]
pub struct PermissionBroker {
    rules: Vec<Rule>,
    audit: AuditLog,
}

impl PermissionBroker {
    pub fn new() -> Self {
        PermissionBroker::default()
    }

    pub fn audit(&self) -> &AuditLog {
        &self.audit
    }

    // -- standing policy mutation ----------------------------------------

    /// Grant `capability` to `subject` for `duration` (e.g. the user pressed
    /// "Allow once" or "Always allow").
    pub fn grant(&mut self, subject: &Subject, capability: Capability, duration: Duration) {
        self.audit.record(
            &subject.id,
            AuditKind::Granted,
            format!("{capability} ({duration:?})"),
        );
        self.rules.push(Rule {
            subject_id: subject.id.clone(),
            capability,
            allow: true,
            duration,
        });
    }

    /// Persistently deny `capability` to `subject` (the user pressed "Deny").
    pub fn deny(&mut self, subject: &Subject, capability: Capability) {
        self.audit
            .record(&subject.id, AuditKind::Denied, format!("{capability}"));
        self.rules.push(Rule {
            subject_id: subject.id.clone(),
            capability,
            allow: false,
            duration: Duration::Always,
        });
    }

    /// Revoke every standing rule for `subject` within `scope`.
    pub fn revoke_scope(&mut self, subject: &Subject, scope: crate::capability::Scope) {
        let before = self.rules.len();
        self.rules
            .retain(|r| !(r.subject_id == subject.id && r.capability.scope == scope));
        if self.rules.len() != before {
            self.audit
                .record(&subject.id, AuditKind::Revoked, scope.label().to_string());
        }
    }

    // -- evaluation ------------------------------------------------------

    /// Decide without side effects (no consumption, no audit). Deny wins over
    /// allow; absence of either is a prompt.
    pub fn evaluate(&self, subject: &Subject, required: &Capability) -> Decision {
        let mut allow = false;
        for r in &self.rules {
            if r.subject_id == subject.id && r.capability.implies(required) {
                if !r.allow {
                    return Decision::Deny;
                }
                allow = true;
            }
        }
        if allow {
            Decision::Allow
        } else {
            Decision::Prompt
        }
    }

    /// Check a capability, consuming a matching one-shot grant and writing the
    /// audit trail.
    pub fn check(&mut self, subject: &Subject, required: &Capability, rationale: &str) -> Outcome {
        self.audit
            .record(&subject.id, AuditKind::Requested, format!("{required}"));
        match self.evaluate(subject, required) {
            Decision::Deny => {
                self.audit
                    .record(&subject.id, AuditKind::Denied, format!("{required}"));
                Outcome::Denied {
                    reason: format!("{required} is denied for {}", subject.id),
                }
            }
            Decision::Allow => {
                let duration = self.consume_once(subject, required);
                self.audit
                    .record(&subject.id, AuditKind::Allowed, format!("{required}"));
                Outcome::Allowed { duration }
            }
            Decision::Prompt => {
                self.audit
                    .record(&subject.id, AuditKind::ConsentNeeded, format!("{required}"));
                Outcome::NeedsConsent(ConsentRequest {
                    subject: subject.clone(),
                    capability: required.clone(),
                    rationale: rationale.to_string(),
                })
            }
        }
    }

    /// If the allowing rule was `Once`, remove it and report `Once`; otherwise
    /// report the (longer) duration that allowed the request.
    fn consume_once(&mut self, subject: &Subject, required: &Capability) -> Duration {
        if let Some(idx) = self.rules.iter().position(|r| {
            r.allow
                && r.duration == Duration::Once
                && r.subject_id == subject.id
                && r.capability.implies(required)
        }) {
            self.rules.remove(idx);
            return Duration::Once;
        }
        // Otherwise report the strongest standing allow.
        self.rules
            .iter()
            .filter(|r| r.allow && r.subject_id == subject.id && r.capability.implies(required))
            .map(|r| r.duration)
            .next()
            .unwrap_or(Duration::Session)
    }

    pub(crate) fn record_action(&mut self, subject_id: &str, detail: String) {
        self.audit
            .record(subject_id, AuditKind::ActionAuthorized, detail);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capability::{Access, Scope};

    fn aria() -> Subject {
        Subject::agent("aria")
    }

    #[test]
    fn unknown_request_needs_consent() {
        let mut b = PermissionBroker::new();
        let cap = Capability::new(Scope::Mail, Access::Send);
        match b.check(&aria(), &cap, "send drafted replies") {
            Outcome::NeedsConsent(req) => assert_eq!(req.capability, cap),
            other => panic!("expected consent, got {other:?}"),
        }
    }

    #[test]
    fn allow_once_is_consumed() {
        let mut b = PermissionBroker::new();
        let cap = Capability::new(Scope::Mail, Access::Send);
        b.grant(&aria(), cap.clone(), Duration::Once);
        assert!(matches!(
            b.check(&aria(), &cap, ""),
            Outcome::Allowed { duration: Duration::Once }
        ));
        // Second time: the one-shot is gone, so we prompt again.
        assert!(matches!(b.check(&aria(), &cap, ""), Outcome::NeedsConsent(_)));
    }

    #[test]
    fn always_grant_persists() {
        let mut b = PermissionBroker::new();
        let cap = Capability::new(Scope::Calendar, Access::ReadWrite);
        b.grant(&aria(), cap.clone(), Duration::Always);
        for _ in 0..3 {
            assert!(b.check(&aria(), &Capability::new(Scope::Calendar, Access::Read), "").is_allowed());
        }
    }

    #[test]
    fn deny_beats_allow() {
        let mut b = PermissionBroker::new();
        let cap = Capability::new(Scope::Camera, Access::Read);
        b.grant(&aria(), cap.clone(), Duration::Always);
        b.deny(&aria(), cap.clone());
        assert!(matches!(b.check(&aria(), &cap, ""), Outcome::Denied { .. }));
    }

    #[test]
    fn revoke_clears_scope() {
        let mut b = PermissionBroker::new();
        b.grant(&aria(), Capability::new(Scope::Files, Access::ReadWrite), Duration::Always);
        b.revoke_scope(&aria(), Scope::Files);
        assert!(matches!(
            b.check(&aria(), &Capability::new(Scope::Files, Access::Read), ""),
            Outcome::NeedsConsent(_)
        ));
    }

    #[test]
    fn audit_log_grows() {
        let mut b = PermissionBroker::new();
        let cap = Capability::new(Scope::Mail, Access::Send);
        b.check(&aria(), &cap, "");
        b.grant(&aria(), cap.clone(), Duration::Once);
        b.check(&aria(), &cap, "");
        assert!(b.audit().len() >= 4);
        assert!(b.audit().for_subject("aria").count() >= 4);
    }
}
