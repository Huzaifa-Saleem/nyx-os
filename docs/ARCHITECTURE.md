# Nyx OS Architecture

Nyx OS — codename **Nyx** — is a monochrome, AI-native operating system written
in Rust. This document describes the full system architecture, layer by layer,
from hardware up to applications and the AI Fabric.

A note on honesty before anything else: most of what follows is **designed, not
yet built**. Nyx is early-stage. To keep the line sharp, every layer below is
tagged either **Shipped** (exists and is tested in this repository today) or
**Roadmap** (specified here, implementation pending). Three library crates are
real and compiling — [`nyx-design`](../crates/nyx-design),
[`nyx-ai`](../crates/nyx-ai), and a software
[`nyx-compositor-preview`](../crates/nyx-compositor-preview). The kernel,
display server, shell, app-compatibility layers, and package format are
designs. We will not pretend otherwise.

## The layered stack

```
            ┌─────────────────────────────────────────────────────────────┐
            │  Applications                                                 │
            │  .nyx packages · native Linux · Prism (Win32) · Mirage (macOS)│   Roadmap
            ├───────────────────────────────┬─────────────────────────────┤
            │  nyx-shell  (Atrium)          │  AI Fabric  (nyx-ai)        │
            │  desktop env · Oracle · Aria  │  providers · policy router  │   Shell: Roadmap
            ├───────────────────────────────┴─────────────────────────────┤   Fabric: SHIPPED (lib)
            │  nyx-compositor  (Veil)        nyx-design                    │
            │  Vulkan · Wayland-compatible   tokens · themes (SHIPPED lib) │   Compositor: Roadmap
            ├─────────────────────────────────────────────────────────────┤   (preview: SHIPPED)
            │  System services                                             │
            │  drivers · filesystem · network · permission broker         │   Roadmap
            ├─────────────────────────────────────────────────────────────┤
            │  nyx-kernel  (Umbra)                                         │
            │  capability-based microkernel · IPC · scheduler · memory    │   Roadmap
            ├─────────────────────────────────────────────────────────────┤
            │  Hardware  (x86-64 / aarch64 · GPU · NPU)                    │
            └─────────────────────────────────────────────────────────────┘
```

During bring-up the bottom two layers are stood in for by a Linux host: the
shell and services run as ordinary Rust processes atop a Linux-compatible kernel
and Wayland session while Umbra and Veil mature. Each native layer is designed to
replace its host stand-in without rewriting the layers above it.

## nyx-kernel — "Umbra" (Roadmap)

Umbra is a **capability-based microkernel** in Rust. A microkernel keeps the
trusted computing base small: only scheduling, virtual memory, and inter-process
communication run in kernel mode. Drivers, the filesystem, the network stack,
and the permission broker run as ordinary user-space services. The motivation
is direct — a driver fault should not be a kernel fault, and a security review
should be able to fit the privileged core in one person's head. Rust extends
that argument: memory safety without a garbage collector means the smaller
TCB is also far less likely to contain the classic memory-corruption bugs that
dominate kernel CVEs.

"Capability-based" means authority is explicit and unforgeable. There is no
ambient global namespace a process can reach into; a task can only act on a
resource for which it holds a capability — a token, granted at spawn or passed
over IPC, that names an object and the operations permitted on it. This is the
substrate the entire security model is built on (see below).

**Pragmatic bring-up.** A production kernel is a multi-year effort, so Nyx does
not block on it. Early development runs the shell and services on a
Linux-compatible host, treating Linux as a temporary capability provider, so the
upper layers can be built and tested today while Umbra matures and is swapped in
underneath.

## System services (Roadmap)

Above the kernel sit the user-space services that, on a monolithic OS, would
live in the kernel: **device drivers**, the **filesystem**, the **network
stack**, and the **permission broker**. Each is an isolated process holding only
the capabilities it needs — a GPU driver can touch the GPU and nothing else.
Services communicate exclusively through kernel IPC, so any one of them can
crash and be restarted without taking down its peers.

The **permission broker** is the security-critical service and is described with
the capability model below.

## nyx-compositor — "Veil" (Roadmap; software preview Shipped)

Veil is the display server and compositor: **GPU-accelerated via Vulkan** and
**Wayland-protocol-compatible**. Vulkan gives explicit, low-overhead control of
the GPU, which serves the performance pillar — every window is a texture, every
frame is composited on the GPU, animations run on easing curves defined in
`nyx-design`. Speaking Wayland protocols means existing Linux/Wayland clients
can connect without modification, which is also how native Linux apps render.

**What exists today** is not Veil but a stand-in that proves the visual layer
end-to-end: [`nyx-compositor-preview`](../crates/nyx-compositor-preview), a pure
Rust software renderer (`tiny-skia` + `fontdue`) that composes a full Nyx
desktop — wallpaper with bloom and dot-grid, a frosted menubar with the Aria
pill, app windows (including a translated WIN32 spreadsheet mock), the Oracle
command palette, and a dock — entirely from `nyx-design` tokens, and writes a
PNG. Re-theming is a single flag. It renders a 2560×1600 frame in roughly 2.1s.

```
cargo run -p nyx-compositor-preview -- --theme obsidian --out out/nyx-obsidian.png
```

The preview is deliberately a CPU renderer with no GPU, no input, and no live
windows. Its job is to validate the design system and the desktop's visual
language; Veil will reimplement that composition on Vulkan with real surfaces.
Rendered frames live in [`out/`](../out).

## nyx-design (Shipped)

The design system is a real, tested library crate and the foundation every
visual layer renders from. A complete, accessible monochrome palette is derived
from two seed colors (a base and an ink) through a fixed ramp, exposing semantic
roles — `base`, `surface`, `surface_raised`, `overlay`, the `ink` family,
`line`/`line_strong`, `accent`, `positive`/`negative`, and more — plus tokens
for typography (a modular scale), spacing, radii, motion (cubic-bezier easing),
and elevation. Themes load from TOML with per-role overrides; presets
**Obsidian**, **Paper**, and **Graphite** ship built in, and **Nocturne** is a
custom TOML example. Every preset meets **WCAG AAA (≥ 7:1)** contrast, verified
in tests. Key entry points: `DesignSystem::obsidian()/paper()/graphite()`,
`DesignSystem::from_toml(&str)`, `Theme::mono(...)`, `Theme::with_accent(...)`,
`Color::from_hex`, and `color.contrast_ratio(&other)`. See
[Design System](DESIGN-SYSTEM.md).

## nyx-shell — "Atrium" (Roadmap)

Atrium is the desktop environment: window management, the menubar, the dock,
notifications, and system settings. It is a Veil client that renders entirely
from `nyx-design` tokens, so the whole shell re-themes from one source of truth.
Two shell-level surfaces are central to the Nyx experience and bridge into the
AI Fabric:

- **Aria** — the omnipresent system assistant, reachable from anywhere in the
  shell.
- **The Oracle** — the system command palette and AI omnibox, opened with
  **⌘K**, that turns natural-language intent into actions and answers.

Both are designed; today they appear only as rendered surfaces in the preview.

## AI Fabric — nyx-ai (Shipped)

AI is a first-class OS service in Nyx, not an app bolted on. `nyx-ai` is a real,
tested crate that makes "many AI options, everywhere" tractable. Every model
backend implements one trait:

```rust
trait Provider {
    fn id(&self) -> &str;
    fn meta(&self) -> ProviderMeta;
    async fn complete(&self, req: &CompletionRequest) -> Result<Completion, ProviderError>;
}
```

Four providers exist: `MockProvider` (fully offline), `AnthropicProvider`,
`OpenAiProvider`, and `OllamaProvider` (local). The router, `AiFabric`, scores
every registered provider against a `Policy` — `PreferLocal`, `Cheapest`,
`Fastest`, `Best`, `Private`, or `Balanced` — filters by `Capability` (`Chat`,
`Tools`, `Vision`, `Embeddings`, `Code`, `LongContext`), and exposes `rank()`,
`select()`, and `complete()`, the last failing over to the next candidate on
error. Scoring draws on `ProviderMeta`: a `Privacy` axis (`OnDevice`,
`PrivateCloud`, `PublicCloud`), `cost_per_mtok_usd`, `typical_latency_ms`,
`quality`, and capabilities. **Private by default** is mechanical, not a promise:
the `Private` policy excludes public-cloud providers outright, so "answer this
privately" provably never leaves the device.

**The honest boundary:** cloud providers are split into pure, unit-tested
`build_request`/`parse_response` halves, but live HTTP is gated behind a future
`net` feature that is **not yet wired**. Calling `complete()` on a cloud
provider today returns `NotConfigured`; only `MockProvider` (and a local Ollama
runtime, where present) actually generates text. See [AI Fabric](AI-FABRIC.md).

In the running OS, Aria and the Oracle will be Fabric clients, and the Fabric
will route through the permission broker so that any tool-use action an AI
proposes is capability-gated like any other.

## App compatibility (Roadmap)

Nyx targets three app worlds. **Linux** apps run natively against the
Wayland-compatible compositor and glibc/musl. Windows and macOS apps run through
translation layers: **Prism** (Win32 + DirectX→Vulkan, Wine/Proton-style) and
**Mirage** (Cocoa/AppKit + Mach-O, Darling-style). These are large
undertakings with real technical limits and real **legal** caveats — Apple's
frameworks in particular are not redistributable, so Mirage can only translate,
never bundle. None of this is built. See
[App Compatibility](APP-COMPATIBILITY.md) for depth and the honest caveats.

## Security: capabilities, sandbox, permission broker (model Shipped; kernel enforcement Roadmap)

The security model is one idea applied consistently: **nothing has authority it
was not explicitly granted.** Each app runs in a **sandbox** with an empty
capability set by default. A `.nyx` package declares the capabilities it wants
in a manifest; at install and launch the **permission broker** decides which to
grant, mediating every sensitive operation thereafter — filesystem paths,
devices, network, and AI actions alike. Because authority flows as
kernel-enforced capabilities rather than ambient permissions, an app cannot
reach a resource it was never handed, and a compromised app cannot escalate
beyond its granted set. AI is held to the same rule: when Aria proposes an
action, the broker gates it exactly as it would gate the app itself.

The **capability model and the permission broker ship today** as the
`nyx-core` crate (built and tested): `Capability` (a `Scope` × `Access` ×
`Selector`), a `PermissionBroker` that grants/denies/prompts with one-shot,
session, or always durations, atomic authorization of agentic `Action`s, and a
tamper-evident audit log. What remains roadmap is *enforcement* — having the
microkernel and sandbox actually confine processes to their granted set, and
deriving grants from a `.nyx` manifest. The decision logic the OS will enforce
already exists and is exercised by `cargo run -p nyx-core --example permission_flow`.

## IPC, filesystem, and packages (Roadmap)

**IPC** is the microkernel's core duty and the only channel between isolated
services: capability-passing message ports, where sending a capability over a
port is itself how authority is delegated. The **port model ships today** in
the `nyx-ipc` crate (built and tested): named ports with service discovery,
FIFO mailboxes, and capability delegation that takes effect on receive — so an
editor can be handed read/write on `~/Projects` by a file service and gain
exactly that authority and no more (`cargo run -p nyx-ipc --example relay`).
Wiring it to real isolated address spaces is the kernel's job (roadmap).

The **filesystem** is a user-space service reached over IPC. Apps do not see a
global tree; they see only the paths granted to them as capabilities, which is
what makes the per-app sandbox meaningful in practice.

**`.nyx` packages** are the application format: sandboxed, content-addressed
bundles carrying a **capability manifest** that declares exactly what the app
may touch. The manifest is the contract the permission broker enforces, closing
the loop between packaging, sandboxing, and the capability model. The **manifest
format itself ships today** in the `nyx-pkg` crate (built and tested): it parses
a TOML manifest into `nyx-core` capabilities, turns an install into a consent
plan the broker evaluates, and routes the carried binary through `nyx-compat`
(Prism/Mirage) for a runnability verdict — see
`cargo run -p nyx-pkg --example install`. Content-addressed storage, signing,
and the sandbox that *enforces* the manifest remain roadmap.

---

See also: [Architecture overview in the README](../README.md) ·
[Design System](DESIGN-SYSTEM.md) · [AI Fabric](AI-FABRIC.md) ·
[App Compatibility](APP-COMPATIBILITY.md).
