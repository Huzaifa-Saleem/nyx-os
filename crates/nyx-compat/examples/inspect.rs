//! Inspect a (synthetic) Windows executable and report Prism compatibility.
//!
//!   cargo run -p nyx-compat --example inspect
//!
//! Builds a small but structurally-valid PE32+ console image importing a mix
//! of implemented / stubbed / unsupported KERNEL32 functions, then prints what
//! Prism makes of it.

use nyx_compat::{parse, Prism};

fn w16(b: &mut [u8], o: usize, v: u16) {
    b[o..o + 2].copy_from_slice(&v.to_le_bytes());
}
fn w32(b: &mut [u8], o: usize, v: u32) {
    b[o..o + 4].copy_from_slice(&v.to_le_bytes());
}
fn w64(b: &mut [u8], o: usize, v: u64) {
    b[o..o + 8].copy_from_slice(&v.to_le_bytes());
}
fn wb(b: &mut [u8], o: usize, s: &[u8]) {
    b[o..o + s.len()].copy_from_slice(s);
}

fn sample_exe() -> Vec<u8> {
    let mut b = vec![0u8; 0x400];
    wb(&mut b, 0, b"MZ");
    w32(&mut b, 0x3C, 0x80);
    wb(&mut b, 0x80, b"PE\0\0");
    // COFF
    w16(&mut b, 0x84, 0x8664); // AMD64
    w16(&mut b, 0x86, 1);
    w16(&mut b, 0x94, 0xF0);
    w16(&mut b, 0x96, 0x0022);
    // Optional header (PE32+)
    let opt = 0x98;
    w16(&mut b, opt, 0x020B);
    w32(&mut b, opt + 16, 0x1000);
    w64(&mut b, opt + 24, 0x1_4000_0000);
    w32(&mut b, opt + 32, 0x1000);
    w32(&mut b, opt + 36, 0x200);
    w16(&mut b, opt + 68, 3); // console
    w32(&mut b, opt + 108, 16);
    let dd = opt + 112;
    w32(&mut b, dd + 8, 0x1000); // import RVA
    w32(&mut b, dd + 12, 40);
    // Section .text, RVA 0x1000 -> file 0x200
    let sec = 0x188;
    wb(&mut b, sec, b".text");
    w32(&mut b, sec + 8, 0x200);
    w32(&mut b, sec + 12, 0x1000);
    w32(&mut b, sec + 16, 0x200);
    w32(&mut b, sec + 20, 0x200);
    w32(&mut b, sec + 36, 0x6000_0020);
    // Import descriptor
    w32(&mut b, 0x200, 0x1028); // OFT -> ILT
    w32(&mut b, 0x20C, 0x1050); // Name -> "KERNEL32.dll"
    w32(&mut b, 0x210, 0x1028); // FirstThunk
    // ILT at file 0x228 (RVA 0x1028): three names + terminator
    w64(&mut b, 0x228, 0x1060); // ExitProcess
    w64(&mut b, 0x230, 0x1070); // CreateFileW
    w64(&mut b, 0x238, 0x1080); // Frobnicate
    // strings
    wb(&mut b, 0x250, b"KERNEL32.dll\0");
    wb(&mut b, 0x262, b"ExitProcess\0"); // hint @0x260
    wb(&mut b, 0x272, b"CreateFileW\0"); // hint @0x270
    wb(&mut b, 0x282, b"Frobnicate\0"); // hint @0x280
    b
}

fn main() {
    let bytes = sample_exe();
    let pe = parse(&bytes).expect("valid PE");

    println!("== PE image ==");
    println!("  machine     : {}", pe.machine.label());
    println!("  format      : {}", if pe.is_pe32_plus { "PE32+" } else { "PE32" });
    println!("  entry point : {:#x}", pe.entry_point);
    println!("  image base  : {:#x}", pe.image_base);
    println!("  subsystem   : {}", pe.subsystem.label());
    println!("  kind        : {}", if pe.is_dll() { "DLL" } else { "executable" });
    println!("  sections    : {}", pe.sections.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(", "));

    println!("\n== imports ==");
    for lib in &pe.imports {
        println!("  {} ({} symbols)", lib.name, lib.functions.len());
        for f in &lib.functions {
            println!("    - {f}");
        }
    }

    let cov = Prism::new().assess(&pe);
    println!("\n== Prism compatibility ==");
    println!("  {} imports: {} implemented, {} stub, {} unsupported", cov.total, cov.implemented, cov.stub, cov.unsupported);
    println!("  fully implemented: {:.0}%", cov.implemented_ratio() * 100.0);
    println!("  verdict: {}", if cov.is_runnable() { "RUNNABLE today" } else { "blocked — needs the gaps below" });
    if !cov.gaps.is_empty() {
        println!("  gaps:");
        for g in &cov.gaps {
            println!("    · {g}");
        }
    }
}
