#!/usr/bin/env bash
# Render the full Nyx OS theme gallery to out/ using the optimized binary.
#
# Usage: ./scripts/render-gallery.sh [WIDTH HEIGHT]
set -euo pipefail

cd "$(dirname "$0")/.."

W="${1:-2560}"
H="${2:-1600}"

echo "Building release renderer…"
cargo build --release -p nyx-compositor-preview >/dev/null

BIN=target/release/nyx-preview
mkdir -p out

render() { # <theme-or-toml> <slug>
  "$BIN" --theme "$1" --width "$W" --height "$H" --out "out/nyx-$2.png"
}
render_settings() { # <theme-or-toml> <slug>
  "$BIN" --theme "$1" --scene settings --width "$W" --height "$H" --out "out/nyx-$2-settings.png"
}
render_aria() { # <theme-or-toml> <slug>
  "$BIN" --theme "$1" --scene aria --width "$W" --height "$H" --out "out/nyx-$2-aria.png"
}
render_music() { # <theme-or-toml> <slug>
  "$BIN" --theme "$1" --scene music --width "$W" --height "$H" --out "out/nyx-$2-music.png"
}
render_lock() { # <theme-or-toml> <slug>
  "$BIN" --theme "$1" --scene lock --width "$W" --height "$H" --out "out/nyx-$2-lock.png"
}
render_control() { # <theme-or-toml> <slug>
  "$BIN" --theme "$1" --scene control --width "$W" --height "$H" --out "out/nyx-$2-control.png"
}
render_terminal() { # <theme-or-toml> <slug>
  "$BIN" --theme "$1" --scene terminal --width "$W" --height "$H" --out "out/nyx-$2-terminal.png"
}
render_files() { # <theme-or-toml> <slug>
  "$BIN" --theme "$1" --scene files --width "$W" --height "$H" --out "out/nyx-$2-files.png"
}
render_calendar() { # <theme-or-toml> <slug>
  "$BIN" --theme "$1" --scene calendar --width "$W" --height "$H" --out "out/nyx-$2-calendar.png"
}

# Desktop (Oracle command palette) across all themes.
render obsidian             obsidian
render paper                paper
render graphite             graphite
render themes/nocturne.toml nocturne

# Settings → Appearance (the live theme customizer).
render_settings obsidian             obsidian
render_settings paper                paper
render_settings themes/nocturne.toml nocturne

# Aria — the AI workspace (assistant + provider routing + permission broker).
render_aria obsidian             obsidian
render_aria paper                paper
render_aria themes/nocturne.toml nocturne

# Nyx Music — an app whose interior is laid out by the nyx-ui engine.
render_music obsidian             obsidian
render_music paper                paper
render_music themes/nocturne.toml nocturne

# Lock / login screen.
render_lock obsidian             obsidian
render_lock paper                paper
render_lock themes/nocturne.toml nocturne

# Control Center (driven by the power/audio/net/notify models).
render_control obsidian             obsidian
render_control paper                paper
render_control themes/nocturne.toml nocturne

# Terminal emulator (nyx-term cell grid).
render_terminal obsidian             obsidian
render_terminal paper                paper
render_terminal themes/nocturne.toml nocturne

# Files browser (nyx-ui layout + nyx-vfs tree).
render_files obsidian             obsidian
render_files paper                paper
render_files themes/nocturne.toml nocturne

# Calendar month view (nyx-calendar + nyx-time).
render_calendar obsidian             obsidian
render_calendar paper                paper
render_calendar themes/nocturne.toml nocturne

echo "Gallery written to out/ (${W}x${H})."
ls -1 out/*.png
