//! `nyxctl` — a Nyx OS system report.
//!
//! Ties the utility crates together into one runnable command. A few figures
//! are read live (clock via the system time, CPU cores, total memory); the
//! rest are illustrative inputs fed through the real formatting/modeling code,
//! since reading live battery/network state needs platform APIs Nyx doesn't
//! depend on yet.
//!
//!   cargo run -p nyxctl

use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use nyx_init::{ServiceSpec, Supervisor};
use nyx_net::{Cidr, ConnectivityState, Ipv4Addr};
use nyx_power::{Battery, PowerSource, ThermalState};
use nyx_search::rank;
use nyx_time::{format_clock, format_uptime, weekday, Date};
use nyx_units::format_bytes;

fn row(label: &str, value: &str) {
    println!("  {label:<11} {value}");
}

/// Best-effort read of a macOS `sysctl` integer (None elsewhere / on failure).
fn sysctl_u64(key: &str) -> Option<u64> {
    let out = Command::new("sysctl").args(["-n", key]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8(out.stdout).ok()?.trim().parse().ok()
}

fn main() {
    let epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as i64;
    let date = Date::from_epoch_secs(epoch);
    let month = date.month_enum().map(|m| m.name()).unwrap_or("?");
    let wd = weekday(epoch).name();

    println!("\n  ◐ NYX OS — system report\n");

    // --- Live-ish ---------------------------------------------------------
    row(
        "Time",
        &format!("{} UTC · {wd}, {month} {} {}", format_clock(epoch, 0), date.day, date.year),
    );
    row("Uptime", &format!("{}  (illustrative)", format_uptime(273_540)));
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0);
    row("CPU", &format!("{cores} logical cores"));
    match sysctl_u64("hw.memsize") {
        Some(m) => row("Memory", &format!("{} total", format_bytes(m))),
        None => row("Memory", "unknown"),
    }
    println!();

    // --- Power (illustrative inputs, real model) -------------------------
    let battery = Battery::new(87, PowerSource::Battery, false, 6000, 5200, 142);
    row("Power", &format!("{}  ({:?})", battery.summary(), PowerSource::Battery));
    row("Thermal", &format!("{:?}", ThermalState::Nominal));
    println!();

    // --- Network (illustrative inputs, real model) -----------------------
    if let Ok(cidr) = Cidr::new(Ipv4Addr::new(192, 168, 1, 0), 24) {
        let state = ConnectivityState::Online;
        row("Network", &format!("en0 · 192.168.1.42/24 · {state}"));
        row(
            "",
            &format!(
                "gateway {} · {} hosts · {}",
                Ipv4Addr::new(192, 168, 1, 1),
                cidr.host_count(),
                if state.is_connected() { "connected" } else { "offline" },
            ),
        );
    }
    println!();

    // --- Services boot order (real computation via nyx-init) -------------
    let mut sup = Supervisor::new();
    sup.register(ServiceSpec::new("logd"));
    sup.register(ServiceSpec::new("permissiond").depends_on(["logd"]));
    sup.register(ServiceSpec::new("netd").depends_on(["logd"]));
    sup.register(ServiceSpec::new("displayd").depends_on(["logd"]));
    sup.register(ServiceSpec::new("aria").depends_on(["permissiond", "netd"]));
    sup.register(ServiceSpec::new("shell").depends_on(["displayd", "permissiond"]));
    match sup.start_order() {
        Ok(order) => row("Services", &format!("boot order: {}", order.join(" → "))),
        Err(e) => row("Services", &format!("error: {e}")),
    }
    println!();

    // --- Oracle fuzzy search (real, via nyx-search) ----------------------
    let items = ["Settings", "Sound", "Search", "Reset", "Network", "Displays", "Software Update"];
    let ranked = rank("set", &items);
    let top: Vec<&str> = ranked.iter().take(3).map(|(s, _)| *s).collect();
    row("Oracle", &format!("fuzzy \"set\" → {}", top.join(", ")));
    println!();
}
