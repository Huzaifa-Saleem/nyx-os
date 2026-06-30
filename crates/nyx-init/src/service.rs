//! Service descriptions and lifecycle state.

/// What to do when a service exits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestartPolicy {
    /// Never restart automatically.
    Never,
    /// Restart only if it exited unsuccessfully.
    OnFailure,
    /// Always restart, success or failure.
    Always,
}

/// Where a service is in its lifecycle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceState {
    /// Declared, not yet started (or queued for restart).
    Pending,
    /// Starting up (dependencies satisfied, not yet ready).
    Starting,
    /// Up and ready; dependents may now start.
    Running,
    /// Exited cleanly and will not restart.
    Exited,
    /// Exited unsuccessfully and will not (or no longer) restart.
    Failed,
}

impl ServiceState {
    pub fn is_running(self) -> bool {
        self == ServiceState::Running
    }
    pub fn is_terminal(self) -> bool {
        matches!(self, ServiceState::Exited | ServiceState::Failed)
    }
}

/// A declared service and how to supervise it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceSpec {
    pub id: String,
    /// Service ids that must be `Running` before this one starts.
    pub deps: Vec<String>,
    pub restart: RestartPolicy,
    /// If true, a permanent failure escalates to a system-level decision.
    pub critical: bool,
    /// Optional cap on automatic restarts (`None` = unlimited).
    pub restart_limit: Option<u32>,
}

impl ServiceSpec {
    pub fn new(id: impl Into<String>) -> Self {
        ServiceSpec {
            id: id.into(),
            deps: Vec::new(),
            restart: RestartPolicy::OnFailure,
            critical: false,
            restart_limit: None,
        }
    }

    pub fn depends_on<I, S>(mut self, deps: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.deps = deps.into_iter().map(Into::into).collect();
        self
    }

    pub fn restart(mut self, policy: RestartPolicy) -> Self {
        self.restart = policy;
        self
    }

    pub fn critical(mut self) -> Self {
        self.critical = true;
        self
    }

    pub fn restart_limit(mut self, n: u32) -> Self {
        self.restart_limit = Some(n);
        self
    }
}
