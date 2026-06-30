# Nyx OS

**The monochrome, AI-native operating system.**

![Nyx OS — the monochrome, AI-native desktop, rendered from design tokens by the pure-Rust previewer](out/nyx-obsidian.png)

<sub>The Nyx desktop in the flagship **Obsidian** theme — wallpaper bloom, frosted menubar with the Aria pill, app windows, the Oracle command palette, and the dock — every pixel composed from `nyx-design` tokens by a pure-Rust renderer. Re-theming is a one-flag change; see the [gallery](#gallery) for Paper, Graphite, Nocturne, and the app surfaces.</sub>

Nyx OS (codename **Nyx**) is an open-source operating system written in **Rust**, designed around a
small idea taken seriously: a desktop should be calm, fast, and intelligent. Calm, because the interface
is monochrome by design — black, white, and at most one accent — yet infinitely themeable. Fast, because
it is built in Rust from the kernel up, with zero-cost abstractions and a GPU compositor. Intelligent,
because AI is not a bolted-on app but an OS service named **Aria**, reachable anywhere through **the
Oracle** command palette (⌘K), private by default and provider-agnostic.

## Status: early and honest

Nyx OS is at the *foundations* stage. The design language and the AI fabric are real, compiling Rust
crates with passing tests, and a software renderer already paints the full desktop to a PNG. The kernel,
the GPU compositor, the shell, the app-compatibility layers, and the `.nyx` package format are **designed
but not built** — they live on the [roadmap](docs/ROADMAP.md), not on disk. Nothing below presents a
roadmap item as if it ships today.

## What works today

**Seventy-seven crates** in one Cargo workspace, all compiling, with **1,253 tests** (unit + doc-tests) passing.

- **nyx-design** — the monochrome design system. A `Theme` is derived from two seeds (a `base` and an
  `ink`) through a fixed ramp, producing semantic color roles (`surface`, `overlay`, `ink_muted`,
  `line`, `accent`, …) plus tokens for typography, spacing, radii, motion, and elevation. Presets
  Obsidian / Paper / Graphite ship in-crate; custom themes load from TOML. WCAG AAA (≥ 7:1) contrast is
  checked in tests.
- **nyx-ai** — the provider-agnostic AI Fabric behind Aria. A `Provider` trait with Mock, Anthropic,
  OpenAI, and Ollama implementations; a router (`AiFabric`) that ranks and selects providers by `Policy`
  (PreferLocal, Cheapest, Fastest, Best, Private, Balanced) and required `Capability`, with automatic
  failover. Cloud providers ship pure, unit-tested request/response codecs; live calls go through a
  blocking HTTP transport behind the `net` feature (`cargo … --features net`), verified end-to-end by a
  local round-trip test. The default build stays fully offline.
- **nyx-core** — the capability-based security model. Apps and agents hold `Capability`s (a `Scope` like
  Mail/Calendar/Files/Camera × an `Access` × a `Selector`); a `PermissionBroker` grants, denies, prompts,
  and audits. Agentic actions authorize atomically with one-shot / session / always grants — this is the
  logic behind the "Aria wants to send 3 emails — [Allow once] [Deny]" prompt. (`cargo run -p nyx-core
  --example permission_flow`.)
- **nyx-compat** — the start of **Prism** (Windows) and **Mirage** (macOS) app compatibility.
  Bounds-checked, panic-free parsers for both **PE/COFF** (headers, sections, the full import table —
  DLL + function names) and **Mach-O** (header, load commands, linked dylibs; thin *and* universal
  binaries), plus surface models that score an app's imports/links against what each layer implements
  and report "could we run this, and what's missing?". (`cargo run -p nyx-compat --example inspect`
  for a `.exe`, `--example inspect_macho` for a Mach-O.)
- **nyx-pkg** — the **`.nyx` package format**. A manifest (TOML) declares an app's identity, its
  binary kind (native / windows / macos), and the exact capabilities it requests — each with a
  user-facing reason. `nyx-pkg` parses it into `nyx-core` capabilities (so install becomes a consent
  plan the broker enforces) and routes the carried binary through `nyx-compat` for a runnability
  verdict. This closes the packaging → sandbox → capability loop. (`cargo run -p nyx-pkg --example install`.)
- **nyx-ui** — a dependency-free, **flexbox-style layout engine** over a `Node` tree: row/column flow,
  fixed / auto / weighted-flex sizing, gap, padding, justify + align (including stretch), and nested
  offset accumulation, computing absolute pixel rects. It's the data-driven foundation the interactive
  shell and renderer scenes will build on instead of hand-placed pixels. (`cargo run -p nyx-ui --example
  shell_layout`.)
- **nyx-init** — the OS **service supervisor** (init system). Services declare dependencies and a
  restart policy; it resolves a deterministic, dependency-respecting start order (detecting cycles and
  missing deps), brings the system up, exposes the ready-to-start tier for parallel boot, and decides
  restart vs. escalate when a service exits — including escalating permanent failures of *critical*
  services. (`cargo run -p nyx-init --example boot`.)
- **nyx-ipc** — inter-service communication: **named message ports** with FIFO mailboxes and
  service-discovery, plus **capability delegation** — handing a `nyx-core` capability to another
  service over a port *is* how authority moves between processes. The in-memory model of the
  microkernel's core IPC duty. (`cargo run -p nyx-ipc --example relay`.)
- **nyx-vfs** — a **capability-scoped virtual filesystem**. Every operation is gated by a `nyx-core`
  Files capability with path-prefix semantics: hand an app read/write on `/home/aria` and it can touch
  exactly that subtree and nothing else. Path normalization, read/write/list/stat/remove, and the
  sandbox's "apps see only what they were granted" rule, made concrete and tested.
- **nyx-compositor-preview** — a pure-Rust (tiny-skia + fontdue) renderer that composes the entire Nyx
  desktop — wallpaper with bloom, frosted menubar with the Aria pill, app windows (including a translated
  WIN32 spreadsheet), the Oracle palette with on-device drafting, and a dock — from nyx-design tokens
  alone, then writes a PNG. Re-theming is a one-flag change. Renders ~2.1s at 2560×1600.

…plus a kit of small, dependency-free, fully-tested **OS utility crates** — the unglamorous things every
OS needs:

| Crate | What it provides |
| --- | --- |
| **nyx-time** | Deterministic time/duration/civil-calendar (no real clock): `Duration`, `Date`, `Weekday`, `format_clock`, `format_uptime`, a tick-driven `Monotonic`. |
| **nyx-units** | Human formatting/parsing of magnitudes: `format_bytes` (binary + SI), `format_bitrate`, `format_count`, `format_percent`, `parse_bytes`. |
| **nyx-log** | In-memory structured logging: ordered `Level`, `Record`, a bounded `RingBuffer`, a `Logger` with level/target filters and per-level counts. |
| **nyx-power** | Battery + power model: `PowerSource`, `ThermalState`, `Battery` with health, low-power heuristics, and deterministic time-remaining estimates. |
| **nyx-notify** | Notification center: `Priority`, grouping by app, unread counts, and Do-Not-Disturb (Critical always breaks through). |
| **nyx-keymap** | Keyboard shortcuts: `Key`/`Mods`/`Chord`, `parse_chord("⌘⇧K")`, `display()`, and a conflict-checked keymap registry. |
| **nyx-net** | Networking value types: own `Ipv4`/`Ipv6`/`Mac` parse+format, `Cidr` with `contains`/`network`/`broadcast`, interfaces, connectivity state. |
| **nyx-search** | The Oracle's fuzzy matcher: subsequence scoring with word-start/consecutive bonuses, match indices for highlighting, and ranking. |
| **nyx-clipboard** | Clipboard with a bounded, de-duplicating history ring and pinning. |
| **nyx-locale** | i18n basics: `language-REGION` parsing, RTL detection, locale-aware number grouping, plural categories. |
| **nyx-process** | A process-table model: `Pid`/`ProcState`/`ProcInfo`, cycle-safe parent graph, `tree()`, `by_cpu()`, total memory. |
| **nyx-window** | Window-manager geometry: z-order stack, focus, raise/lower, minimize/maximize, hit-testing, even tiling. |
| **nyx-scheduler** | A deterministic task scheduler: one-shot + recurring schedules, `due(now)`/`run_due(now)` with catch-up, `next_wakeup()`. |
| **nyx-settings** | A typed settings registry: schemas with defaults + ranges/enums, validated `set`, `reset`, and `changed()`. |
| **nyx-audio** | Audio routing/volume: devices, per-device + per-app volume, mute, and an `effective(app)` mixer. |
| **nyx-display** | Display arrangement: resolutions, HiDPI scale, logical/physical conversion, multi-monitor bounds + hit-testing. |
| **nyx-term** | A terminal/ANSI core: a cell `Grid` + a `Parser` for text, SGR colors/styles, cursor moves, and erase sequences. |

…and a set of **format & developer utilities**: **nyx-semver** (version parse/compare + requirements),
**nyx-hash** (CRC-32, FNV, DJB2, and a verified SHA-256), **nyx-hex** + **nyx-base64** (encodings),
**nyx-mime** (extension/magic-byte type guessing), **nyx-cron** (cron-expression parser), **nyx-shell**
(a POSIX-ish command-line tokenizer + pipeline parser), and **nyx-json** (a small, correct JSON parser).
And a system-services kit: **nyx-uuid** (UUIDs incl. deterministic v5/SHA-1), **nyx-ini** (config),
**nyx-glob** (pattern matching), **nyx-env** (variables + `$VAR` expansion), **nyx-account** (users/groups),
**nyx-update** (release channels), **nyx-trash** (recycle bin), and **nyx-archive** (a ustar TAR reader).
And data-structure & text utilities: **nyx-bitset**, **nyx-lru** (cache), **nyx-ratelimit** (token bucket),
**nyx-csv**, **nyx-regex** (a Thompson-NFA engine, linear-time), **nyx-diff** (LCS + unified diff),
**nyx-calendar** (events), and **nyx-permbits** (Unix mode bits). And web/data crates: **nyx-url**,
**nyx-querystring**, **nyx-base32**, **nyx-statemachine**, **nyx-trie**, **nyx-pqueue** (priority queue),
**nyx-interval** (interval sets), and **nyx-color** (RGB/HSL/HSV math). And text/format crates:
**nyx-markdown** (Markdown→HTML), **nyx-table** (box-drawing tables), **nyx-wrap** (word wrap),
**nyx-levenshtein** (edit distance + did-you-mean), **nyx-humantime** (parse/format durations),
**nyx-slug**, **nyx-toml** (a pure-std TOML-subset parser), and **nyx-progress** (progress bars). And
editor/terminal & algorithm crates: **nyx-rope** (a chunked editable text buffer for editors),
**nyx-graph** (directed graph with BFS/DFS/shortest-path/topo-sort), **nyx-ulid** (sortable 128-bit IDs),
**nyx-quote** (POSIX shell quoting — the inverse of a tokenizer), **nyx-wcwidth** (terminal display width
via East-Asian Width rules), **nyx-ansi** (an ANSI escape-sequence builder), **nyx-geo** (haversine
distance, bearing, bounding boxes), and **nyx-rle** (run-length encoding). Plus
**`nyxsh`**, a mini-shell that runs `nyx-shell`-parsed commands (pipelines, redirects, `$VAR` expansion)
over a `nyx-vfs` + `nyx-env`.

And a CLI, **`nyxctl`**, that ties several of these together into a live system report (`cargo run -p nyxctl`) —
real clock, CPU cores, and memory, plus the battery/network models, the `nyx-init` boot order, and `nyx-search`.

## Gallery

The flagship themes, rendered by the previewer:

| Obsidian (dark) | Paper (light) |
| --- | --- |
| ![Obsidian theme](out/nyx-obsidian.png) | ![Paper theme](out/nyx-paper.png) |

| Graphite (mid-dark) | Nocturne (custom TOML) |
| --- | --- |
| ![Graphite theme](out/nyx-graphite.png) | ![Nocturne theme](out/nyx-nocturne.png) |

The previewer also renders **Settings → Appearance**, the live theme customizer — theme cards, the
`base → ink` derived ramp, palette swatches, density sliders, and effect toggles, all driven by the same
tokens. Here it is in Obsidian and in the custom Nocturne accent:

| Appearance — Obsidian | Appearance — Nocturne |
| --- | --- |
| ![Settings, Obsidian](out/nyx-obsidian-settings.png) | ![Settings, Nocturne](out/nyx-nocturne-settings.png) |

And the **Aria** AI workspace — a rendered design preview of the assistant surface, showing the
`nyx-ai` fabric made visible: a provider/policy selector (`Private · Balanced · Best`, routed to an
on-device model), capability tool chips, a context rail of on-device permission toggles, and the
**permission broker** gating an agentic action:

| Aria — Obsidian | Aria — Paper |
| --- | --- |
| ![Aria, Obsidian](out/nyx-obsidian-aria.png) | ![Aria, Paper](out/nyx-paper-aria.png) |

And **Nyx Music** — an app whose *entire interior* (toolbar, sidebar, album header, track list, and
now-playing bar) is positioned by the `nyx-ui` flexbox layout engine, then painted with the design
tokens. The layout is identical across themes; only the skin changes:

| Nyx Music — Obsidian | Nyx Music — Nocturne |
| --- | --- |
| ![Music, Obsidian](out/nyx-obsidian-music.png) | ![Music, Nocturne](out/nyx-nocturne-music.png) |

And the **lock screen** — a calm, full-screen composition (blurred wallpaper, oversized clock, the
Nyx crescent avatar, an Aria greeting, and a frosted unlock field), the same in dark and light:

| Lock — Obsidian | Lock — Paper |
| --- | --- |
| ![Lock, Obsidian](out/nyx-obsidian-lock.png) | ![Lock, Paper](out/nyx-paper-lock.png) |

And the **Control Center** — toggles, sliders, and notification banners whose *values come from the
`nyx-power`, `nyx-audio`, `nyx-net`, and `nyx-notify` models*, laid out by `nyx-ui`. The model crates
drive the UI:

| Control Center — Obsidian | Control Center — Nocturne |
| --- | --- |
| ![Control, Obsidian](out/nyx-obsidian-control.png) | ![Control, Nocturne](out/nyx-nocturne-control.png) |

And a **terminal emulator** — real ANSI output (SGR colors/bold, a reverse-video cursor) parsed by
`nyx-term` into a cell grid, then drawn in monospace with ANSI colors mapped onto the monochrome theme:

| Terminal — Obsidian | Terminal — Nocturne |
| --- | --- |
| ![Terminal, Obsidian](out/nyx-obsidian-terminal.png) | ![Terminal, Nocturne](out/nyx-nocturne-terminal.png) |

And a **Files** browser — toolbar / sidebar / file grid laid out by `nyx-ui`, populated from a real
`nyx-vfs` tree (folder item-counts and file sizes come from `stat`/`list` + `nyx-units`):

| Files — Obsidian | Files — Paper |
| --- | --- |
| ![Files, Obsidian](out/nyx-obsidian-files.png) | ![Files, Paper](out/nyx-paper-files.png) |

And a **Calendar** — a month grid whose day placement is computed by `nyx-time` and whose events come
from a `nyx-calendar` model (queried per day):

| Calendar — Obsidian | Calendar — Nocturne |
| --- | --- |
| ![Calendar, Obsidian](out/nyx-obsidian-calendar.png) | ![Calendar, Nocturne](out/nyx-nocturne-calendar.png) |

## The five pillars

1. **Beautiful & monochrome-by-design** — black/white plus one optional accent, yet infinitely
   customizable. Every theme meets WCAG AAA out of the box.
2. **AI-native** — AI is an OS service available everywhere via Aria and the Oracle. Many providers,
   local and cloud, private by default.
3. **Blazing fast** — Rust, a GPU (Vulkan) compositor, zero-cost abstractions.
4. **Compatible** — designed to run Windows, macOS, and Linux apps through translation layers.
5. **Yours** — fully customizable, fully open (Apache-2.0).

## Install

Nyx OS is at the *foundations* stage — there is no bootable disk image yet (that lives on the
[roadmap](docs/ROADMAP.md)). What you can install today are the real, tested Nyx command-line tools
and the pure-Rust desktop previewer.

**Prerequisite:** the Rust toolchain (edition 2021, `rustc ≥ 1.92`). If you don't have it:

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

**One-line install** — clone, build (release), test, and install `nyxctl`, `nyxsh`, and `nyx-preview`
into your Cargo bin directory:

```sh
git clone https://github.com/Huzaifa-Saleem/nyx-os.git
cd nyx-os
./install.sh            # add --gallery to also render every theme to out/
```

Then:

```sh
nyxctl                  # live system report (clock, cores, memory, boot order…)
nyxsh                   # the Nyx mini-shell
nyx-preview --theme obsidian --scene desktop --out out/nyx.png   # render the desktop
```

Prefer to do it by hand? `./install.sh --no-install` builds and tests without installing, or follow the
[Quickstart](#quickstart) below to run any crate straight from the workspace with `cargo run`.

## Quickstart

```sh
# Build everything and run the test suite.
cargo build --workspace
cargo test  --workspace

# Render the desktop in each built-in theme.
cargo run -p nyx-compositor-preview -- --theme obsidian --out out/nyx-obsidian.png
cargo run -p nyx-compositor-preview -- --theme paper    --out out/nyx-paper.png
cargo run -p nyx-compositor-preview -- --theme graphite --out out/nyx-graphite.png

# Render a fully custom theme from TOML.
cargo run -p nyx-compositor-preview -- --theme themes/nocturne.toml --out out/nyx-nocturne.png

# Render a different view: Appearance customizer, Aria AI workspace, or the
# layout-engine-driven Nyx Music app.
cargo run -p nyx-compositor-preview -- --theme obsidian --scene settings
cargo run -p nyx-compositor-preview -- --theme obsidian --scene aria
cargo run -p nyx-compositor-preview -- --theme obsidian --scene music
cargo run -p nyx-compositor-preview -- --theme obsidian --scene lock
cargo run -p nyx-compositor-preview -- --theme obsidian --scene control
cargo run -p nyx-compositor-preview -- --theme obsidian --scene terminal
cargo run -p nyx-compositor-preview -- --theme obsidian --scene files
cargo run -p nyx-compositor-preview -- --theme obsidian --scene calendar

# Or render the whole gallery (every theme × both scenes) in one go.
./scripts/render-gallery.sh

# See the AI Fabric routing in action (offline; no API keys needed).
cargo run -p nyx-ai --example route

# Print a live Nyx system report (clock, cores, memory, boot order, fuzzy search…).
cargo run -p nyxctl

# Run the mini-shell demo: nyx-shell parsing over a nyx-vfs + nyx-env.
cargo run -p nyxsh

# Walk through the permission broker (the "Allow once / Deny" logic).
cargo run -p nyx-core --example permission_flow

# Inspect a (synthetic) Windows .exe / macOS Mach-O and report compatibility.
cargo run -p nyx-compat --example inspect          # Prism (Windows)
cargo run -p nyx-compat --example inspect_macho    # Mirage (macOS)

# Install a .nyx package: show the consent plan + binary verdict + audit log.
cargo run -p nyx-pkg --example install

# Lay out a desktop shell with the layout engine and print the computed boxes.
cargo run -p nyx-ui --example shell_layout

# Simulate a Nyx boot: dependency-ordered service startup + restart/escalation.
cargo run -p nyx-init --example boot

# Delegate a capability between two services over an IPC port.
cargo run -p nyx-ipc --example relay
```

## Repository layout

```text
.
├── Cargo.toml                      # workspace manifest
├── crates/
│   ├── nyx-design/                 # monochrome design system (built)
│   ├── nyx-ai/                     # provider-agnostic AI fabric (built)
│   ├── nyx-core/                   # capabilities + permission broker (built)
│   ├── nyx-compat/                 # Prism/Mirage: PE + Mach-O parsers (built)
│   ├── nyx-pkg/                    # .nyx package manifest + install (built)
│   ├── nyx-ui/                     # flexbox-style layout engine (built)
│   ├── nyx-init/                   # service supervisor / init system (built)
│   ├── nyx-ipc/                    # capability-passing message ports (built)
│   ├── nyx-vfs/                    # capability-scoped filesystem (built)
│   ├── nyx-{time,units,log,power,notify,keymap,net,search}/      # utility kit (built)
│   ├── nyx-{clipboard,locale,process,window,scheduler,settings}/ # …more (built)
│   ├── nyx-{audio,display,term}/   # …and more utilities (built)
│   ├── nyx-{semver,hash,hex,base64,mime,cron,shell,json}/  # format/dev utils (built)
│   ├── nyx-{uuid,ini,glob,env,account,update,trash,archive}/  # system services (built)
│   ├── nyx-{bitset,lru,ratelimit,csv,regex,diff,calendar,permbits}/  # data/text utils (built)
│   ├── nyx-{url,querystring,base32,statemachine,trie,pqueue,interval,color}/  # web/data (built)
│   ├── nyx-{markdown,table,wrap,levenshtein,humantime,slug,toml,progress}/  # text/format (built)
│   ├── nyx-{rope,graph,ulid,quote,wcwidth,ansi,geo,rle}/  # editor/algorithm utils (built)
│   ├── nyxctl/                     # CLI system report (built)
│   ├── nyxsh/                      # mini-shell (built)
│   └── nyx-compositor-preview/     # software desktop renderer (built)
├── themes/
│   └── nocturne.toml               # example custom theme
├── out/                            # rendered gallery PNGs
├── docs/                           # architecture, design, AI, roadmap, …
└── README.md
```

## Design + AI in 60 seconds

Build a design system and check that two roles are legible:

```rust
use nyx_design::DesignSystem;

let ds = DesignSystem::obsidian();                 // or paper(), graphite()
let ratio = ds.theme.ink.contrast_ratio(&ds.theme.base);
assert!(ratio >= 7.0);                             // WCAG AAA

// A bespoke monochrome theme with one accent, straight from hex seeds.
use nyx_design::{Theme, Color, Appearance};
let custom = Theme::mono("Dusk", Color::from_hex("#0B0D12")?, Color::from_hex("#ECEDF4")?, Appearance::Dark)
    .with_accent(Color::from_hex("#7C9CFF")?);
# Ok::<(), nyx_design::ColorError>(())
```

Route a request through the AI Fabric, preferring on-device providers:

```rust
use std::sync::Arc;
use nyx_ai::{AiFabric, Policy, Capability, MockProvider, CompletionRequest};

let mut fabric = AiFabric::new();
fabric.register(Arc::new(MockProvider::local()));      // fast, private, on-device
fabric.register(Arc::new(MockProvider::frontier()));   // higher quality, cloud

let req = CompletionRequest::prompt(Some("Be concise."), "Summarize the five pillars.");
let reply = fabric.complete(Policy::PreferLocal, &[Capability::Chat], &req).await?;
println!("{}", reply.text);
# Ok::<(), nyx_ai::ProviderError>(())
```

## Documentation

- [Architecture](docs/ARCHITECTURE.md) — the full system: nyx-kernel (Umbra), nyx-compositor (Veil),
  nyx-shell (Atrium), and how today's crates fit the picture.
- [Design system](docs/DESIGN-SYSTEM.md) — the monochrome model, color roles, tokens, and theming.
- [AI fabric](docs/AI-FABRIC.md) — Aria, the Oracle, providers, policies, and the permission broker.
- [Compatibility](docs/APP-COMPATIBILITY.md) — Prism (Windows), Mirage (macOS), native Linux, and the legal
  caveats.
- [Roadmap](docs/ROADMAP.md) — what is shipped, what is next, and what is still a sketch.
- [Contributing](docs/CONTRIBUTING.md) — how to get involved.

## License

Apache-2.0.
