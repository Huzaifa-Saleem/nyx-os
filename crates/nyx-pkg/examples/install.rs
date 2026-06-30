//! Walk through installing a `.nyx` package: read its manifest, show the
//! consent prompts the OS would present, judge the binary, then "accept".
//!
//!   cargo run -p nyx-pkg --example install

use nyx_core::{Duration, PermissionBroker};
use nyx_pkg::{approve_all, assess_binary, plan_install, CompatVerdict, Manifest};

fn main() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/sample.nyx.toml");
    let src = std::fs::read_to_string(path).expect("read sample manifest");
    let manifest = Manifest::from_toml(&src).expect("parse manifest");

    println!(
        "Installing {} v{}  ({})",
        manifest.package.name, manifest.package.version, manifest.package.id
    );
    println!("  binary format: {:?}\n", manifest.binary.format);

    let mut broker = PermissionBroker::new();

    // What the OS would ask the user to approve.
    let plan = plan_install(&manifest, &broker);
    println!("This app requests {} capabilities:", plan.prompts.len());
    for p in &plan.prompts {
        let mark = if p.already_granted { "✓ already granted" } else { "• needs consent" };
        println!("  {mark}: {}  — {}", p.capability, p.reason);
    }
    println!("  → {} require your consent.\n", plan.needs_consent());

    // Judge the carried binary. (Native here; a Windows/macOS payload would be
    // routed through Prism/Mirage.)
    let verdict = assess_binary(manifest.binary.format, b"");
    let runnable = if verdict.is_runnable() { "yes" } else { "no" };
    match &verdict {
        CompatVerdict::Native => println!("Binary: native Nyx executable — runnable: {runnable}\n"),
        other => println!("Binary verdict: {other:?} — runnable: {runnable}\n"),
    }

    // The user accepts the install.
    println!("User accepts the install prompt → granting capabilities…");
    approve_all(&manifest, &mut broker, Duration::Always);

    let after = plan_install(&manifest, &broker);
    println!("After install: {} capabilities pending.\n", after.needs_consent());

    println!("Broker audit log:");
    for e in broker.audit().events() {
        println!("  #{:<2} {:<10} {:<16} {}", e.seq, format!("{:?}", e.kind), e.subject_id, e.detail);
    }
}
