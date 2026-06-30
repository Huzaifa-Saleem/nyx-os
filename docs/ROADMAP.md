# Nyx OS Roadmap

Nyx OS is **the monochrome, AI-native operating system** — written in Rust, beautiful
by design, and built so AI is an OS service available everywhere. This document tracks
where we are honestly. Each milestone is a checklist; **checked items are shipped and
verifiable in this repository**, unchecked items are designed or on the roadmap and do
**not** exist yet.

The milestones below are ordered by dependency, not by calendar date. We avoid hard
dates on purpose: this is an early-stage open-source project and we would rather ship
the next thing well than miss an invented deadline. Later milestones assume the earlier
ones have landed.

For the layered design these milestones build toward, see the
[Architecture](ARCHITECTURE.md) overview.

---

## M0 — Foundations (today)

**Goal:** a compiling, tested workspace that proves the aesthetic and the AI-routing
model, plus a software preview that renders the desktop end to end.

- [x] Cargo workspace with three crates, all compiling, 39 unit tests plus doc-tests passing.
- [x] **nyx-design**: monochrome `Theme` derived from two seeds (base + ink) via a fixed
      ramp; full semantic role set (`base`, `surface`, `surface_raised`, `overlay`, the
      `ink*` family, `line`/`line_strong`, `accent`, `accent_ink`, `shadow`, `glow`,
      `scrim`, `positive`, `negative`); tokens for typography, spacing, radii, motion, and
      elevation; TOML loading with per-role overrides; **Obsidian / Paper / Graphite**
      presets; WCAG AAA (>= 7:1) contrast checks in tests.
- [x] **nyx-ai**: provider-agnostic AI Fabric with a `Provider` trait; Mock, Anthropic,
      OpenAI, and Ollama providers; cloud providers expose pure, unit-tested
      `build_request`/`parse_response`; live HTTP now goes through a blocking transport behind
      the `net` feature (verified by a local round-trip test); `AiFabric` router with `Policy`,
      capability filtering, `rank`/`select`, and failover.
- [x] **nyx-core**: capability-based security model — `Capability` (`Scope` × `Access` ×
      `Selector`), a `PermissionBroker` (grant/deny/prompt with once/session/always durations),
      atomic authorization of agentic `Action`s, and a tamper-evident audit log. Demo:
      `cargo run -p nyx-core --example permission_flow`.
- [x] **nyx-compat** (Prism + Mirage analysis front-ends): bounds-checked, panic-free parsers for
      PE/COFF (headers, sections, import table → DLL + function names) and Mach-O (header, load
      commands, linked dylibs; thin + universal), plus Win32 and macOS-framework surface models that
      score a binary's imports/links and report runnability. Demos:
      `cargo run -p nyx-compat --example inspect` and `--example inspect_macho`.
- [x] **nyx-pkg**: the `.nyx` package manifest — declares identity, binary format, and requested
      capabilities (with reasons); parses into `nyx-core` capabilities for an install consent plan,
      and routes the binary through `nyx-compat` for a runnability verdict. Demo:
      `cargo run -p nyx-pkg --example install`.
- [x] **nyx-ui**: a dependency-free flexbox-style layout engine (row/column, fixed/auto/flex sizing,
      gap, padding, justify/align, nesting) computing absolute rects. Demo:
      `cargo run -p nyx-ui --example shell_layout`. The renderer's Music scene is laid out by it.
- [x] **nyx-init**: the service supervisor — dependency-ordered start (topological, with cycle and
      missing-dep detection), a parallel-ready tier set, and restart policies (never/on-failure/always,
      with limits and critical escalation). Demo: `cargo run -p nyx-init --example boot`.
- [x] **nyx-ipc**: capability-passing message ports — named ports + service discovery, FIFO mailboxes,
      and capability delegation on receive (the microkernel's core IPC duty, modeled in memory).
      Demo: `cargo run -p nyx-ipc --example relay`.
- [x] **nyx-vfs**: a capability-scoped virtual filesystem — every op gated by a `nyx-core` Files
      capability with path-prefix semantics; path normalization, read/write/list/stat/remove.
- [x] **OS utility kit** (16 dependency-free, fully-tested crates): `nyx-time` (clock/calendar/duration),
      `nyx-units` (byte/bitrate/count/percent), `nyx-log` (structured logging), `nyx-power` (battery/thermal),
      `nyx-notify` (notifications + DnD), `nyx-keymap` (chords + keymap), `nyx-net` (IP/CIDR/MAC),
      `nyx-search` (fuzzy matcher), `nyx-clipboard` (history + pinning), `nyx-locale` (i18n basics),
      `nyx-process` (process table), `nyx-window` (WM geometry), `nyx-scheduler` (timers), `nyx-settings`
      (typed registry), `nyx-audio` (mixer), `nyx-display` (monitor arrangement), `nyx-term` (ANSI/grid).
- [x] **Format & dev utility kit** (8 more crates): `nyx-semver`, `nyx-hash` (incl. SHA-256), `nyx-hex`,
      `nyx-base64`, `nyx-mime`, `nyx-cron`, `nyx-shell` (tokenizer + pipeline parser), `nyx-json`.
- [x] **System-services kit** (8 more crates): `nyx-uuid` (incl. deterministic v5/SHA-1), `nyx-ini`,
      `nyx-glob`, `nyx-env`, `nyx-account` (users/groups), `nyx-update` (release channels), `nyx-trash`,
      `nyx-archive` (ustar TAR reader).
- [x] **Data-structure & text kit** (8 more crates): `nyx-bitset`, `nyx-lru`, `nyx-ratelimit` (token
      bucket), `nyx-csv`, `nyx-regex` (linear-time Thompson NFA), `nyx-diff` (LCS + unified), `nyx-calendar`,
      `nyx-permbits`.
- [x] **Web & data kit** (8 more crates): `nyx-url`, `nyx-querystring`, `nyx-base32`, `nyx-statemachine`,
      `nyx-trie`, `nyx-pqueue` (priority queue), `nyx-interval` (interval sets), `nyx-color` (RGB/HSL/HSV).
- [x] **Text & format kit** (8 more crates): `nyx-markdown`, `nyx-table`, `nyx-wrap`, `nyx-levenshtein`,
      `nyx-humantime`, `nyx-slug`, `nyx-toml` (subset parser), `nyx-progress`.
- [x] **nyxsh**: a mini-shell composing `nyx-shell` (parsing) + `nyx-vfs` + `nyx-env`
      (`cargo run -p nyxsh`).
- [x] **nyxctl**: a CLI that composes the utility crates into a live system report
      (`cargo run -p nyxctl`).
- [x] Renderer scenes: desktop (Oracle), Settings → Appearance, Aria workspace, Nyx Music
      (laid out by `nyx-ui`), lock screen, a Control Center driven by the
      power/audio/net/notify models, a terminal emulator rendering a `nyx-term` grid, a Files
      browser (nyx-ui layout + nyx-vfs tree), and a Calendar month view (nyx-calendar + nyx-time) —
      each across every theme.
- [x] **nyx-compositor-preview**: a pure-Rust (tiny-skia + fontdue) renderer that composes
      the full desktop, the Settings → Appearance customizer, and the Aria AI workspace — all
      from design tokens, across every theme — and writes a PNG (~1–2s at 2560x1600).
- [x] Rendered gallery in [`out/`](../out): desktop, settings, and Aria views across
      Obsidian / Paper / Graphite / the custom `themes/nocturne.toml`.

**Risks:** the preview renders *pictures* of the desktop, not a running shell. The capability
model is built but **not yet enforced** by a kernel/sandbox. Cloud AI works via `net` but is
unverified against live frontier endpoints (no keys in CI). Everything below this line is unbuilt.

---

## M1 — Design System & AI Fabric hardening

**Goal:** make the two shipped libraries production-grade so everything downstream can lean
on them.

- [x] Wire the `net` feature: a blocking HTTP transport (`ureq`) so providers make real calls,
      verified by a local round-trip test (M0).
- [ ] Upgrade `net` to async with streaming, retries, and timeouts behind the same seam.
- [ ] Secret handling and a config story for API keys and provider endpoints.
- [ ] Expand `nyx-design`: component-level tokens (controls, inputs, focus rings), motion
      curves validated against the easing tokens, and a token-stability guarantee.
- [ ] Property tests for the contrast invariant — *every* derived role pair must hold
      AAA across arbitrary seed inputs.
- [ ] Public API review and 0.x stabilization of both crates; docs and examples.

**Risks:** live provider APIs drift; rate limits and auth complicate testing. Locking the
token API too early could constrain the shell.
**Depends on:** M0.

---

## M2 — Interactive shell preview

**Goal:** turn the static render into a real, interactive window — the first time you can
*use* Nyx.

- [ ] Real GPU window via **wgpu** on the host (Windows/macOS/Linux) presenting the same
      token-driven scene the preview composes today, with widgets placed by the `nyx-ui`
      layout engine (shipped in M0) instead of hand-coded coordinates.
- [ ] Live **Oracle** (⌘K) palette: type a query, route it through `AiFabric`, stream a
      response — backed by Ollama locally, cloud optionally.
- [ ] Live **Aria** assistant surface, private-by-default, honoring `Policy::Private`.
- [ ] Input, focus, and keyboard navigation; live re-theming at runtime.
- [ ] Permission-broker prototype gating any AI action that touches the system.

**Risks:** wgpu portability quirks; latency of local models on modest hardware; designing
the broker's consent UX without it becoming nagware.
**Depends on:** M1 (net + hardened tokens).

---

## M3 — Compositor (Veil) on a Linux host

**Goal:** a real display server, **nyx-compositor** (codename *Veil*), running on a Linux
host while the microkernel matures.

- [ ] Vulkan-backed, GPU-accelerated compositor with the Nyx visual language native.
- [ ] **Wayland-protocol compatibility** so Linux apps run natively via the compositor
      plus glibc/musl.
- [ ] Multi-window management, the dock, and the menubar promoted from preview to shell
      (codename *Atrium*, **nyx-shell**).
- [ ] Damage tracking and frame pacing to honor the "blazing fast" pillar.

**Risks:** Wayland protocol surface is large; GPU driver variance; reaching 60fps+ with
the bloom/frost effects under real compositing load.
**Depends on:** M2 (working GPU shell), M1.

---

## M4 — Prism (Windows app compatibility) — alpha

**Goal:** run real Windows apps through **Prism** — a Win32 plus DirectX-to-Vulkan
translation layer in the Wine/Proton tradition.

- [x] PE/COFF parsing + Win32 API-surface assessment (`nyx-compat`, M0).
- [ ] PE image loader: memory mapping, base relocations, import resolution against Prism DLLs.
- [ ] Win32 syscall/ABI translation for a curated set of apps.
- [ ] DirectX-to-Vulkan command translation atop Veil.
- [ ] `.nyx` packaging of translated apps with a capability manifest and sandbox.

**Risks (technical):** Win32 is vast; GPU translation is hard to get correct and fast;
anti-cheat and DRM may never work.
**Risks (legal):** redistribution of Microsoft components is prohibited — Prism translates,
it does **not** bundle Windows; users must supply their own licensed runtimes where the law
requires. We will document compatibility and licensing caveats honestly and ship nothing
that infringes.
**Depends on:** M3 (Veil + Vulkan).

---

## M5 — Mirage (macOS) — experiments

**Goal:** exploratory **Mirage** — Cocoa/AppKit plus Mach-O translation, in the Darling
tradition.

- [x] Mach-O parsing (thin + universal) + framework-surface assessment (`nyx-compat`, M0).
- [ ] Mach-O image loader + dyld-style dependency resolution.
- [ ] A minimal Foundation/AppKit shim sufficient for trivial apps.
- [ ] Bridge Mirage surfaces into Veil.

**Risks (technical):** AppKit is enormous and underdocumented; Apple frameworks evolve fast.
**Risks (legal):** Apple frameworks and system libraries are **not** redistributable. Mirage
will require the user to provide their own copies where applicable; some software may be
impossible to run legally. This milestone is explicitly experimental.
**Depends on:** M3; informed by M4.

---

## M6 — Microkernel (Umbra) bring-up

**Goal:** stand up **nyx-kernel** (codename *Umbra*) — a capability-based microkernel in
Rust — and begin moving Nyx off the Linux host.

- [ ] Boot, memory management, scheduling, and IPC primitives (the port + delegation *model* ships
      in `nyx-ipc`, M0; the kernel must back it with real isolated address spaces).
- [ ] Capability model as the single source of truth for the security story
      (the model itself ships in `nyx-core`, M0).
- [ ] First user-space service set supervised by `nyx-init` (shipped M0): logd, the permission
      broker, the display server, and the shell, in dependency order.
- [ ] Port Veil and the shell to run atop Umbra.
- [ ] Driver strategy for storage, input, and GPU.

**Risks:** writing a kernel is a multi-year effort; drivers are the long pole; the
host-to-kernel port will surface assumptions baked in during M2–M5.
**Depends on:** all prior milestones for the userspace it must host.

---

## M7 — Daily driver

**Goal:** Nyx OS as a system you can actually live in.

- [ ] Stable installer, updates, and recovery.
- [ ] First-class native app ecosystem distributed as `.nyx` packages.
- [ ] Linux/Windows/macOS app compatibility mature enough for everyday use.
- [ ] Performance, accessibility (AAA throughout), and security audited end to end.

**Risks:** the cumulative integration risk of every layer above; hardware support breadth;
sustaining an open community at this scale.
**Depends on:** M6 and the maturity of M1–M5.

---

Want to help bring a milestone forward? Start at [M0](#m0--foundations-today), read the
[Architecture](ARCHITECTURE.md), and pick something one tier above what already works.
Nyx OS is Apache-2.0 and open — it is **Yours**.
