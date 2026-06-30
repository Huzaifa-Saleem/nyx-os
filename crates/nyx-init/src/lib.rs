//! # nyx-init
//!
//! The Nyx OS service supervisor — its `init` system. Services declare their
//! dependencies and a restart policy; the supervisor resolves a deterministic,
//! dependency-respecting **start order** (detecting cycles and missing
//! dependencies), brings the system up, and decides what to do when a service
//! exits.
//!
//! ```
//! use nyx_init::{Supervisor, ServiceSpec};
//!
//! let mut sup = Supervisor::new();
//! sup.register(ServiceSpec::new("logd"));
//! sup.register(ServiceSpec::new("netd").depends_on(["logd"]));
//! sup.register(ServiceSpec::new("ui").depends_on(["netd", "logd"]).critical());
//!
//! // Boot: every service starts after its dependencies.
//! let started = sup.bring_up().unwrap();
//! let order: Vec<&str> = started.iter().map(String::as_str).collect();
//! assert_eq!(order, ["logd", "netd", "ui"]);
//! ```

mod graph;
mod service;
mod supervisor;

pub use graph::{topo_order, InitError};
pub use service::{RestartPolicy, ServiceSpec, ServiceState};
pub use supervisor::{RestartDecision, Supervisor};

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(v: &[String]) -> Vec<&str> {
        v.iter().map(String::as_str).collect()
    }

    fn sample() -> Supervisor {
        let mut sup = Supervisor::new();
        sup.register(ServiceSpec::new("logd"));
        sup.register(ServiceSpec::new("netd").depends_on(["logd"]));
        sup.register(ServiceSpec::new("displayd").depends_on(["logd"]));
        sup.register(ServiceSpec::new("ui").depends_on(["netd", "displayd"]));
        sup
    }

    #[test]
    fn start_order_respects_dependencies() {
        let sup = sample();
        let order = sup.start_order().unwrap();
        let pos = |id: &str| order.iter().position(|x| x == id).unwrap();
        assert!(pos("logd") < pos("netd"));
        assert!(pos("logd") < pos("displayd"));
        assert!(pos("netd") < pos("ui"));
        assert!(pos("displayd") < pos("ui"));
    }

    #[test]
    fn bring_up_runs_everything_in_order() {
        let mut sup = sample();
        let started = sup.bring_up().unwrap();
        assert_eq!(started.len(), 4);
        for id in ["logd", "netd", "displayd", "ui"] {
            assert_eq!(sup.state(id), Some(ServiceState::Running));
        }
    }

    #[test]
    fn cycle_is_detected() {
        let mut sup = Supervisor::new();
        sup.register(ServiceSpec::new("a").depends_on(["b"]));
        sup.register(ServiceSpec::new("b").depends_on(["a"]));
        match sup.validate() {
            Err(InitError::Cycle(path)) => assert!(path.len() >= 2),
            other => panic!("expected cycle, got {other:?}"),
        }
    }

    #[test]
    fn unknown_dependency_is_reported() {
        let mut sup = Supervisor::new();
        sup.register(ServiceSpec::new("a").depends_on(["ghost"]));
        assert_eq!(
            sup.validate(),
            Err(InitError::UnknownDependency {
                service: "a".into(),
                dep: "ghost".into()
            })
        );
    }

    #[test]
    fn ready_set_advances_by_tier() {
        let mut sup = sample();
        assert_eq!(ids(&sup.ready()), ["logd"]); // only the root has no deps
        sup.mark_running("logd");
        // Now both first-tier dependents become ready.
        assert_eq!(ids(&sup.ready()), ["displayd", "netd"]);
        sup.mark_running("netd");
        sup.mark_running("displayd");
        assert_eq!(ids(&sup.ready()), ["ui"]);
    }

    #[test]
    fn on_failure_restarts_and_counts() {
        let mut sup = Supervisor::new();
        sup.register(ServiceSpec::new("svc").restart(RestartPolicy::OnFailure));
        sup.bring_up().unwrap();
        assert_eq!(sup.on_exit("svc", false), RestartDecision::Restart);
        assert_eq!(sup.state("svc"), Some(ServiceState::Pending));
        assert_eq!(sup.restart_count("svc"), 1);
        // A clean exit of an OnFailure service is left alone.
        sup.mark_running("svc");
        assert_eq!(sup.on_exit("svc", true), RestartDecision::Leave);
        assert_eq!(sup.state("svc"), Some(ServiceState::Exited));
    }

    #[test]
    fn always_restarts_even_on_success() {
        let mut sup = Supervisor::new();
        sup.register(ServiceSpec::new("svc").restart(RestartPolicy::Always));
        sup.bring_up().unwrap();
        assert_eq!(sup.on_exit("svc", true), RestartDecision::Restart);
    }

    #[test]
    fn critical_permanent_failure_escalates() {
        let mut sup = Supervisor::new();
        sup.register(ServiceSpec::new("kerneld").restart(RestartPolicy::Never).critical());
        sup.bring_up().unwrap();
        assert_eq!(sup.on_exit("kerneld", false), RestartDecision::Escalate);
        assert_eq!(sup.state("kerneld"), Some(ServiceState::Failed));
    }

    #[test]
    fn restart_limit_exhausts_to_failure() {
        let mut sup = Supervisor::new();
        sup.register(
            ServiceSpec::new("flaky")
                .restart(RestartPolicy::OnFailure)
                .restart_limit(1),
        );
        sup.bring_up().unwrap();
        assert_eq!(sup.on_exit("flaky", false), RestartDecision::Restart); // count -> 1
        assert_eq!(sup.on_exit("flaky", false), RestartDecision::Leave); // exhausted
        assert_eq!(sup.state("flaky"), Some(ServiceState::Failed));
    }
}
