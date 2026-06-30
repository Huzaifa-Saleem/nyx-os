//! `nyx-preview` — renders the Nyx OS desktop from design tokens to a PNG.
//!
//! Usage:
//!   nyx-preview [--theme obsidian|paper|graphite|<file.toml>]
//!               [--out PATH] [--width N] [--height N] [--scale F]
//!
//! With no arguments it renders the flagship Obsidian theme to
//! `out/nyx-obsidian.png`.

mod canvas;
mod icons;
mod scene;
mod text;

use nyx_design::DesignSystem;

use scene::{Scene, SceneKind};
use text::Fonts;

struct Args {
    theme: String,
    out: Option<String>,
    width: u32,
    height: u32,
    scale: Option<f32>,
    scene: SceneKind,
}

fn parse_args() -> Args {
    let mut a = Args {
        theme: "obsidian".to_string(),
        out: None,
        width: 2560,
        height: 1600,
        scale: None,
        scene: SceneKind::Desktop,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--theme" | "-t" => {
                if let Some(v) = it.next() {
                    a.theme = v;
                }
            }
            "--out" | "-o" => a.out = it.next(),
            "--width" | "-w" => {
                if let Some(v) = it.next() {
                    a.width = v.parse().unwrap_or(a.width);
                }
            }
            "--height" | "-h" => {
                if let Some(v) = it.next() {
                    a.height = v.parse().unwrap_or(a.height);
                }
            }
            "--scale" | "-s" => {
                if let Some(v) = it.next() {
                    a.scale = v.parse().ok();
                }
            }
            "--scene" => {
                if let Some(v) = it.next() {
                    a.scene = match v.as_str() {
                        "settings" | "appearance" => SceneKind::Settings,
                        "aria" | "assistant" | "ai" => SceneKind::Aria,
                        "music" => SceneKind::Music,
                        "lock" | "login" => SceneKind::Lock,
                        "control" | "center" => SceneKind::Control,
                        "terminal" | "term" => SceneKind::Terminal,
                        "files" | "finder" => SceneKind::Files,
                        "calendar" | "cal" => SceneKind::Calendar,
                        _ => SceneKind::Desktop,
                    };
                }
            }
            other => {
                // Bare token is treated as the theme.
                if !other.starts_with('-') {
                    a.theme = other.to_string();
                }
            }
        }
    }
    a
}

fn resolve_design(theme: &str) -> Result<(DesignSystem, String), String> {
    if theme.ends_with(".toml") {
        let src = std::fs::read_to_string(theme).map_err(|e| format!("read {theme}: {e}"))?;
        let ds = DesignSystem::from_toml(&src).map_err(|e| e.to_string())?;
        let name = ds.theme.name.to_lowercase().replace(' ', "-");
        Ok((ds, name))
    } else {
        let ds = match theme {
            "paper" => DesignSystem::paper(),
            "graphite" => DesignSystem::graphite(),
            "obsidian" => DesignSystem::obsidian(),
            other => {
                eprintln!("unknown preset '{other}', using obsidian");
                DesignSystem::obsidian()
            }
        };
        Ok((ds, theme.to_string()))
    }
}

fn main() {
    let args = parse_args();
    let (ds, slug) = match resolve_design(&args.theme) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
    };
    let fonts = match Fonts::load() {
        Ok(f) => f,
        Err(e) => {
            eprintln!("font error: {e}");
            std::process::exit(1);
        }
    };
    let scale = args.scale.unwrap_or(args.width as f32 / 1440.0);
    let scene_suffix = match args.scene {
        SceneKind::Desktop => "",
        SceneKind::Settings => "-settings",
        SceneKind::Aria => "-aria",
        SceneKind::Music => "-music",
        SceneKind::Lock => "-lock",
        SceneKind::Control => "-control",
        SceneKind::Terminal => "-terminal",
        SceneKind::Files => "-files",
        SceneKind::Calendar => "-calendar",
    };
    let out = args
        .out
        .unwrap_or_else(|| format!("out/nyx-{slug}{scene_suffix}.png"));

    let started = std::time::Instant::now();
    let canvas = Scene::render(&ds, &fonts, args.width, args.height, scale, args.scene);
    let render_ms = started.elapsed().as_secs_f32() * 1000.0;

    if let Some(parent) = std::path::Path::new(&out).parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    match canvas.pixmap.save_png(&out) {
        Ok(()) => println!(
            "rendered '{}' theme → {} ({}×{}, {:.0} ms)",
            ds.theme.name, out, args.width, args.height, render_ms
        ),
        Err(e) => {
            eprintln!("save error: {e}");
            std::process::exit(1);
        }
    }
}
