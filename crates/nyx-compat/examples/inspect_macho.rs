//! Inspect a (synthetic) macOS executable and report Mirage compatibility.
//!
//!   cargo run -p nyx-compat --example inspect_macho
//!
//! Builds a small Mach-O (arm64) that links libSystem, Foundation and AppKit,
//! then prints what Mirage makes of it.

use nyx_compat::{parse_macho, Mirage};

fn pu32(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_le_bytes());
}
fn pu64(v: &mut Vec<u8>, x: u64) {
    v.extend_from_slice(&x.to_le_bytes());
}

fn load_dylib(path: &str) -> Vec<u8> {
    let mut name = path.as_bytes().to_vec();
    name.push(0);
    let mut total = 24 + name.len();
    while total % 8 != 0 {
        name.push(0);
        total += 1;
    }
    let mut c = Vec::new();
    pu32(&mut c, 0x0C); // LC_LOAD_DYLIB
    pu32(&mut c, total as u32);
    pu32(&mut c, 24); // name offset
    pu32(&mut c, 0);
    pu32(&mut c, 0);
    pu32(&mut c, 0);
    c.extend_from_slice(&name);
    c
}

fn sample_macho() -> Vec<u8> {
    let mut cmds = Vec::new();
    cmds.extend(load_dylib("/usr/lib/libSystem.B.dylib"));
    cmds.extend(load_dylib("/System/Library/Frameworks/Foundation.framework/Foundation"));
    cmds.extend(load_dylib("/System/Library/Frameworks/AppKit.framework/AppKit"));
    pu32(&mut cmds, 0x8000_0028); // LC_MAIN
    pu32(&mut cmds, 24);
    pu64(&mut cmds, 0x3000);
    pu64(&mut cmds, 0);

    let mut b = Vec::new();
    b.extend_from_slice(&[0xCF, 0xFA, 0xED, 0xFE]); // MH_MAGIC_64 LE
    pu32(&mut b, 0x0100_000C); // arm64
    pu32(&mut b, 0);
    pu32(&mut b, 2); // executable
    pu32(&mut b, 4); // ncmds
    pu32(&mut b, cmds.len() as u32);
    pu32(&mut b, 0);
    pu32(&mut b, 0);
    b.extend_from_slice(&cmds);
    b
}

fn main() {
    let m = parse_macho(&sample_macho()).expect("valid Mach-O");

    println!("== Mach-O image ==");
    println!("  architecture : {}", m.cpu_type.label());
    println!("  format       : {}{}", if m.is_64 { "64-bit" } else { "32-bit" }, if m.is_fat { " (from universal binary)" } else { "" });
    println!("  kind         : {}", m.file_type.label());
    println!("  load commands: {}", m.ncmds);
    if let Some(e) = m.entry_offset {
        println!("  entry offset : {e:#x}");
    }

    println!("\n== linked libraries ==");
    for d in &m.dylibs {
        println!("    - {d}");
    }

    let cov = Mirage::new().assess(&m);
    println!("\n== Mirage compatibility ==");
    println!("  {} links: {} implemented, {} stub, {} unsupported", cov.total, cov.implemented, cov.stub, cov.unsupported);
    println!("  verdict: {}", if cov.is_runnable() { "RUNNABLE today" } else { "blocked — needs the gaps below" });
    if !cov.gaps.is_empty() {
        println!("  gaps:");
        for g in &cov.gaps {
            println!("    · {g}");
        }
    }
}
