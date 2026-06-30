//! Simulate a Nyx boot: resolve the service graph, bring everything up in
//! dependency order, then exercise a restart and a critical-failure escalation.
//!
//!   cargo run -p nyx-init --example boot

use nyx_init::{RestartDecision, RestartPolicy, ServiceSpec, Supervisor};

fn main() {
    let mut sup = Supervisor::new();
    // A plausible (illustrative) Nyx service graph.
    sup.register(ServiceSpec::new("logd").critical());
    sup.register(ServiceSpec::new("permissiond").depends_on(["logd"]).critical());
    sup.register(ServiceSpec::new("netd").depends_on(["logd"]).restart(RestartPolicy::Always));
    sup.register(
        ServiceSpec::new("displayd")
            .depends_on(["logd"])
            .restart(RestartPolicy::Never)
            .critical(),
    ); // compositor (Veil)
    sup.register(ServiceSpec::new("aria").depends_on(["permissiond", "netd"])); // AI fabric
    sup.register(ServiceSpec::new("shell").depends_on(["displayd", "permissiond"]).critical()); // Atrium
    sup.register(ServiceSpec::new("dock").depends_on(["shell"]));

    println!("Nyx boot — resolving service graph…\n");
    match sup.start_order() {
        Ok(order) => {
            for (i, id) in order.iter().enumerate() {
                println!("  [{:>2}] start {id}", i + 1);
            }
        }
        Err(e) => {
            println!("  init error: {e}");
            return;
        }
    }

    sup.bring_up().unwrap();
    println!("\nAll services running.\n");

    println!("netd exited unexpectedly (failure)…");
    if sup.on_exit("netd", false) == RestartDecision::Restart {
        println!(
            "  → supervisor: restarting netd (Always policy). state={:?}, restarts={}",
            sup.state("netd").unwrap(),
            sup.restart_count("netd")
        );
        sup.mark_running("netd");
    }

    println!("\ndisplayd failed permanently (Never restart, critical)…");
    match sup.on_exit("displayd", false) {
        RestartDecision::Escalate => {
            println!("  → supervisor: ESCALATE — a critical service is down; system recovery needed.")
        }
        d => println!("  → {d:?}"),
    }

    println!("\nFinal states:");
    for id in ["logd", "permissiond", "netd", "displayd", "aria", "shell", "dock"] {
        println!("  {:<12} {:?}", id, sup.state(id).unwrap());
    }
}
