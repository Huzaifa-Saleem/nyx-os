//! The supervisor: tracks service state, brings the system up in dependency
//! order, and decides what to do when a service exits.

use std::collections::BTreeMap;

use crate::graph::{topo_order, InitError};
use crate::service::{RestartPolicy, ServiceSpec, ServiceState};

/// What the supervisor decided to do about an exit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestartDecision {
    /// Queue the service to start again (state returns to `Pending`).
    Restart,
    /// Leave it in its terminal state.
    Leave,
    /// A critical service failed permanently — escalate to system handling.
    Escalate,
}

/// Owns the service set and their live states.
#[derive(Clone, Debug, Default)]
pub struct Supervisor {
    specs: BTreeMap<String, ServiceSpec>,
    states: BTreeMap<String, ServiceState>,
    restarts: BTreeMap<String, u32>,
}

impl Supervisor {
    pub fn new() -> Self {
        Supervisor::default()
    }

    /// Declare a service (initially `Pending`).
    pub fn register(&mut self, spec: ServiceSpec) -> &mut Self {
        self.states.insert(spec.id.clone(), ServiceState::Pending);
        self.restarts.insert(spec.id.clone(), 0);
        self.specs.insert(spec.id.clone(), spec);
        self
    }

    pub fn state(&self, id: &str) -> Option<ServiceState> {
        self.states.get(id).copied()
    }

    pub fn restart_count(&self, id: &str) -> u32 {
        self.restarts.get(id).copied().unwrap_or(0)
    }

    /// Validate dependencies and the absence of cycles.
    pub fn validate(&self) -> Result<(), InitError> {
        topo_order(&self.specs).map(|_| ())
    }

    /// The dependency-respecting start order.
    pub fn start_order(&self) -> Result<Vec<String>, InitError> {
        topo_order(&self.specs)
    }

    /// Whether every dependency of `id` is currently `Running`.
    pub fn deps_satisfied(&self, id: &str) -> bool {
        match self.specs.get(id) {
            Some(spec) => spec
                .deps
                .iter()
                .all(|d| self.state(d) == Some(ServiceState::Running)),
            None => false,
        }
    }

    /// Pending services whose dependencies are all running, in id order — the
    /// set that may start next (supports parallel startup).
    pub fn ready(&self) -> Vec<String> {
        self.specs
            .keys()
            .filter(|id| self.state(id) == Some(ServiceState::Pending) && self.deps_satisfied(id))
            .cloned()
            .collect()
    }

    /// Mark a service up. Returns false if it wasn't known.
    pub fn mark_running(&mut self, id: &str) -> bool {
        if self.states.contains_key(id) {
            self.states.insert(id.to_string(), ServiceState::Running);
            true
        } else {
            false
        }
    }

    /// Bring the whole system up in dependency order, marking each service
    /// `Running`. Returns the order actually started.
    pub fn bring_up(&mut self) -> Result<Vec<String>, InitError> {
        let order = self.start_order()?;
        for id in &order {
            // By construction, all deps precede `id` and are now Running.
            self.states.insert(id.clone(), ServiceState::Running);
        }
        Ok(order)
    }

    /// Record that a service exited, and decide what happens next.
    pub fn on_exit(&mut self, id: &str, success: bool) -> RestartDecision {
        let spec = match self.specs.get(id) {
            Some(s) => s.clone(),
            None => return RestartDecision::Leave,
        };

        let wants_restart = match spec.restart {
            RestartPolicy::Never => false,
            RestartPolicy::OnFailure => !success,
            RestartPolicy::Always => true,
        };

        if wants_restart {
            let count = self.restarts.entry(id.to_string()).or_insert(0);
            let exhausted = matches!(spec.restart_limit, Some(limit) if *count >= limit);
            if !exhausted {
                *count += 1;
                self.states.insert(id.to_string(), ServiceState::Pending);
                return RestartDecision::Restart;
            }
            // Restart budget exhausted → terminal failure.
            self.states.insert(id.to_string(), ServiceState::Failed);
            return if spec.critical {
                RestartDecision::Escalate
            } else {
                RestartDecision::Leave
            };
        }

        // No restart: settle into a terminal state.
        let terminal = if success {
            ServiceState::Exited
        } else {
            ServiceState::Failed
        };
        self.states.insert(id.to_string(), terminal);
        if !success && spec.critical {
            RestartDecision::Escalate
        } else {
            RestartDecision::Leave
        }
    }
}
