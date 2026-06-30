# Contributing to Nyx OS

Nyx OS is an early, ambitious project: *the monochrome, AI-native operating
system*. Most of it is still ahead of us (see the [Roadmap](ROADMAP.md)), which
means there is a lot of high-impact, well-scoped work available. Contributions
of code, design, docs, and ideas are all welcome.

> Nyx values honesty about status. When you add a feature, also update the docs
> and the [Roadmap](ROADMAP.md) so "shipped" always means *actually shipped*.

## Getting set up

You need a recent stable Rust toolchain (1.92+).

```bash
git clone <your-fork>
cd os
cargo build --workspace      # build all crates
cargo test  --workspace      # run all tests + doc-tests
```

Render the desktop preview (this is the fastest way to see design changes):

```bash
# Desktop with the Oracle command palette
cargo run -p nyx-compositor-preview -- --theme obsidian --out out/desktop.png

# Settings → Appearance (the live theme customizer)
cargo run -p nyx-compositor-preview -- --theme paper --scene settings --out out/settings.png

# Any custom theme file
cargo run -p nyx-compositor-preview -- --theme themes/nocturne.toml

# Or render the whole gallery at once
./scripts/render-gallery.sh
```

Try the AI Fabric routing demo:

```bash
cargo run -p nyx-ai --example route
```

## Where the code lives

| Crate / dir | What it is | Status |
|---|---|---|
| `crates/nyx-design` | Monochrome theme + token engine | Shipped |
| `crates/nyx-ai` | The AI Fabric (providers + policy router) | Shipped |
| `crates/nyx-core` | Capabilities + permission broker | Shipped |
| `crates/nyx-compat` | Prism/Mirage: PE + Mach-O parsers & surface models | Shipped |
| `crates/nyx-pkg` | `.nyx` package manifest + install assessment | Shipped |
| `crates/nyx-ui` | flexbox-style layout engine | Shipped |
| `crates/nyx-init` | service supervisor / init system | Shipped |
| `crates/nyx-ipc` | capability-passing message ports | Shipped |
| `crates/nyx-vfs` | capability-scoped virtual filesystem | Shipped |
| `crates/nyx-{time,units,log,power,notify,keymap,net,search}` | utility kit (formatting, logging, power, input, net, search) | Shipped |
| `crates/nyx-{clipboard,locale,process,window,scheduler,settings,audio,display,term}` | more OS utility crates | Shipped |
| `crates/nyx-{semver,hash,hex,base64,mime,cron,shell,json}` | format & developer utilities | Shipped |
| `crates/nyx-{uuid,ini,glob,env,account,update,trash,archive}` | system-service utilities | Shipped |
| `crates/nyx-{bitset,lru,ratelimit,csv,regex,diff,calendar,permbits}` | data-structure & text utilities | Shipped |
| `crates/nyx-{url,querystring,base32,statemachine,trie,pqueue,interval,color}` | web & data utilities | Shipped |
| `crates/nyx-{markdown,table,wrap,levenshtein,humantime,slug,toml,progress}` | text & format utilities | Shipped |
| `crates/nyxctl` · `crates/nyxsh` | CLI system report · mini-shell | Shipped |
| `crates/nyx-compositor-preview` | tiny-skia desktop renderer (PNG) | Shipped |
| `themes/` | Example theme TOML files | — |
| `docs/` | Vision, architecture, roadmap, deep dives | — |

## Project conventions

- **Match the surrounding code.** Keep comment density, naming, and idioms
  consistent with the file you're editing.
- **Everything reads from tokens.** UI code must pull colors, spacing, type,
  motion and elevation from `nyx-design` — never hard-code a color. Re-theming
  is a one-flag change; keep it that way.
- **Tests are part of the change.** `nyx-design` and `nyx-ai` are pure and
  fully testable offline; add unit tests for new behavior. Run
  `cargo test --workspace` and keep the build warning-free.
- **No network in the default build.** Cloud providers expose pure
  `build_request` / `parse_response` functions that are unit-tested; live HTTP
  is gated behind the future `net` feature. Keep that boundary.
- **Accessibility is non-negotiable.** Themes must keep primary ink at WCAG AAA
  (≥ 7:1) over the base surface. There is a test for this.

## Good first areas

- New built-in themes or token presets (pure `nyx-design` work).
- More vector icons / polish in the renderer.
- Additional providers for the AI Fabric (implement the `Provider` trait).
- Improving routing policies / scoring in `nyx-ai`.
- Docs: examples, diagrams, and keeping the [Roadmap](ROADMAP.md) honest.

## Submitting changes

1. Branch from the default branch.
2. Keep commits focused; write clear messages.
3. Ensure `cargo test --workspace` passes and the build is warning-free.
4. Open a PR describing the change and linking any relevant roadmap milestone.

By contributing you agree your work is licensed under the project's
[Apache-2.0](../LICENSE) license.
