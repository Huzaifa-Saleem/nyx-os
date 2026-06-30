//! A runnable tour of the Nyx AI Fabric routing.
//!
//!   cargo run -p nyx-ai --example route
//!
//! Uses the fully-offline demo fabric (an on-device mock + a frontier mock),
//! so it needs no network or API keys.

use nyx_ai::{AiFabric, Capability, CompletionRequest, Policy};

fn main() {
    let fabric = AiFabric::demo();
    println!("Nyx AI Fabric — {} providers registered\n", fabric.len());

    let policies = [
        Policy::PreferLocal,
        Policy::Best,
        Policy::Cheapest,
        Policy::Fastest,
        Policy::Private,
        Policy::Balanced,
    ];

    for p in policies {
        println!("Policy {p:?}:");
        for (i, c) in fabric.rank(p, &[Capability::Chat]).iter().enumerate() {
            let m = &c.meta;
            println!(
                "  {}. {:<20} score {:>8.2}   [{:?}, ${:.1}/Mtok, {}ms, q{}]",
                i + 1,
                m.display_name,
                c.score,
                m.privacy,
                m.cost_per_mtok_usd,
                m.typical_latency_ms,
                m.quality,
            );
        }
        println!();
    }

    // Capability filtering: only the frontier model has Vision.
    print!("Cheapest provider that supports Vision: ");
    match fabric.select(Policy::Cheapest, &[Capability::Vision]) {
        Some(p) => println!("{}", p.meta().display_name),
        None => println!("(none)"),
    }
    println!();

    // Run a private (on-device) completion through the router.
    let req = CompletionRequest::prompt(Some("You are Aria, a helpful OS assistant."), "Summarize my unread email.");
    println!("Private completion (data stays on device):");
    match pollster::block_on(fabric.complete(Policy::Private, &[Capability::Chat], &req)) {
        Ok(c) => {
            println!("  model: {}", c.model);
            println!("  text:  {}", c.text);
            println!("  usage: {} in / {} out tokens", c.usage.input_tokens, c.usage.output_tokens);
        }
        Err(e) => println!("  error: {e}"),
    }
}
