#!/usr/bin/env bash
#
# Nyx OS installer — builds the workspace and installs the Nyx command-line
# tools (nyxctl, nyxsh) and the desktop previewer into your Cargo bin dir.
#
# Nyx OS is at the foundations stage: there is no bootable disk image yet.
# What this installs are the real, tested userland tools and the pure-Rust
# desktop renderer. See docs/ROADMAP.md for what "install" will mean later.
#
# Usage:
#   ./install.sh                 # build (release) + install the CLIs
#   ./install.sh --gallery       # also render the full theme gallery to out/
#   ./install.sh --no-install    # build + test only, don't install binaries
#   ./install.sh --help
#
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT"

GALLERY=0
DO_INSTALL=1
for arg in "$@"; do
  case "$arg" in
    --gallery)    GALLERY=1 ;;
    --no-install) DO_INSTALL=0 ;;
    -h|--help)
      sed -n '2,18p' "$0" | sed 's/^# \{0,1\}//'
      exit 0 ;;
    *)
      echo "nyx: unknown option '$arg' (try --help)" >&2
      exit 2 ;;
  esac
done

say() { printf '\033[1m▸ %s\033[0m\n' "$*"; }

# ---- 1. Toolchain check -----------------------------------------------------
if ! command -v cargo >/dev/null 2>&1; then
  cat >&2 <<'EOF'
nyx: Rust toolchain not found.

Nyx OS is built with Rust (edition 2021, rustc >= 1.92). Install it with:

    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

then re-run ./install.sh
EOF
  exit 1
fi

say "Toolchain: $(cargo --version)"

# ---- 2. Build + test --------------------------------------------------------
say "Building the workspace (release)…"
cargo build --workspace --release

say "Running the test suite…"
cargo test --workspace

# ---- 3. Install the binaries ------------------------------------------------
if [ "$DO_INSTALL" -eq 1 ]; then
  say "Installing nyxctl, nyxsh, and the previewer into your Cargo bin dir…"
  cargo install --path crates/nyxctl  --force
  cargo install --path crates/nyxsh   --force
  cargo install --path crates/nyx-compositor-preview --force

  BIN_DIR="${CARGO_HOME:-$HOME/.cargo}/bin"
  say "Installed:"
  printf '    %s/nyxctl\n    %s/nyxsh\n    %s/nyx-preview\n' "$BIN_DIR" "$BIN_DIR" "$BIN_DIR"
  case ":$PATH:" in
    *":$BIN_DIR:"*) : ;;
    *) echo "    (add $BIN_DIR to your PATH to run them by name)" ;;
  esac
fi

# ---- 4. Optional gallery ----------------------------------------------------
if [ "$GALLERY" -eq 1 ]; then
  say "Rendering the theme gallery to out/ …"
  ./scripts/render-gallery.sh
fi

# ---- 5. Done ----------------------------------------------------------------
cat <<'EOF'

✓ Nyx OS is installed.

  nyxctl                  # live system report (clock, cores, memory, boot order)
  nyxsh                   # the Nyx mini-shell
  nyx-preview --help      # render the desktop to a PNG

Try:  nyx-preview --theme obsidian --scene desktop --out out/nyx.png
EOF
