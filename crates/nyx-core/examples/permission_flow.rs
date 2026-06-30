//! A runnable walkthrough of the permission broker — the logic behind the
//! "Aria wants to send 3 emails — [Allow once] [Deny]" card.
//!
//!   cargo run -p nyx-core --example permission_flow

use nyx_core::{
    Access, Action, ActionAuthorization, Capability, Duration, PermissionBroker, Scope, Subject,
};

fn main() {
    let mut broker = PermissionBroker::new();
    let aria = Subject::agent("aria");

    let action = Action::new(
        aria.clone(),
        "Send 3 drafted email replies",
        vec![Capability::new(Scope::Mail, Access::Send)],
    );
    let needs: Vec<String> = action.required.iter().map(|c| c.to_string()).collect();
    println!("Aria proposes: \"{}\"", action.name);
    println!("  requires: {}\n", needs.join(", "));

    print!("1) First authorization attempt … ");
    match broker.authorize(&action) {
        ActionAuthorization::NeedsConsent(reqs) => {
            println!("NEEDS CONSENT (no standing grant)");
            for r in &reqs {
                println!("     ↳ ask user: allow {} for '{}'?", r.capability, r.subject);
            }
        }
        other => println!("{other:?}"),
    }

    println!("\n2) User taps [Allow once].");
    broker.grant(&aria, Capability::new(Scope::Mail, Access::Send), Duration::Once);

    print!("3) Second attempt … ");
    println!(
        "{}",
        if broker.authorize(&action).is_authorized() {
            "AUTHORIZED — the action runs."
        } else {
            "blocked"
        }
    );

    print!("4) Third attempt (one-shot already consumed) … ");
    println!(
        "{}",
        if broker.authorize(&action).is_authorized() {
            "authorized"
        } else {
            "NEEDS CONSENT again (as expected)."
        }
    );

    println!("\nTamper-evident audit log:");
    for e in broker.audit().events() {
        println!("  #{:<2} {:<16} {:<6} {}", e.seq, format!("{:?}", e.kind), e.subject_id, e.detail);
    }
}
