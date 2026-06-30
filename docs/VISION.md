# Vision

**Nyx OS** — the monochrome, AI-native operating system.

Nyx is an attempt to build the desktop we actually want to use: calm to look
at, fast to the touch, with intelligence woven into the system rather than
bolted on, and honest enough to still run the software you already depend on.
It is written in **Rust**, open under **Apache-2.0**, and very early. This
document describes where we are going. For what runs *today*, see
[Status](../README.md) and the [Architecture](ARCHITECTURE.md).

## Why Nyx

Modern desktops pull in three uncomfortable directions at once.

They are **loud**. Color, badges, gradients, and motion compete for attention
in service of engagement metrics, not focus. They are **bolting on AI** —
a chat box in a sidebar, a separate app, a feature you visit — rather than
treating intelligence as a capability the whole system can offer. And they
force a **false choice**: the polished, locked platforms (Windows, macOS) ask
you to give up control and, increasingly, privacy; the open one (Linux) gives
you control but asks you to assemble the experience yourself.

The thesis of Nyx is that you should not have to choose. An operating system
can be **quiet and beautiful by default**, with intelligence available
*everywhere* as a first-class OS service, *and* be fully open and yours — while
still running the apps you have today. That last clause is the hard part, and
the one most "clean-slate OS" projects quietly drop. We are not dropping it.

The system assistant, **Aria**, is designed to be omnipresent — reachable from
any context. The command surface, **the Oracle** (`⌘K`), is designed as a
single AI-aware omnibox: a place to find anything, ask anything, and act.

## Principles

These are the commitments we hold ourselves to. Where a principle is already
real in code, we say so; where it is a goal, we say that too.

### Monochrome by design, infinitely customizable
Every interface is black, white, and the grays between — plus **one optional
accent**. Constraint is the feature: a disciplined palette is calmer, more
legible, and ages better than a rainbow. This is **shipped today** in the
`nyx-design` crate: a complete, semantic palette (surfaces, ink strengths,
lines, shadows, accent) is *derived* from two seed colors, and every theme —
**Obsidian**, **Paper**, **Graphite**, and the custom **Nocturne** — meets
**WCAG AAA (≥ 7:1)** contrast, verified in tests. Themes are plain TOML; a
custom look is a file, not a fork.

### AI as an OS service
AI in Nyx is infrastructure, like the filesystem or the network — not an app.
The **AI Fabric** (`nyx-ai`, **shipped today**) is a provider-agnostic
registry: callers express *intent* (a policy and the capabilities they need),
and the Fabric routes to the right model — on-device, private cloud, or
frontier — with automatic failover. Aria and the Oracle are the human-facing
surfaces of this same fabric.

### Speed
The OS should disappear into the work. Rust gives us memory safety without a
garbage collector and zero-cost abstractions; the planned compositor is
GPU-accelerated. Today this is visible in the preview renderer, which composes
a full themed desktop at 2560×1600 in roughly **2.1 seconds** of pure-Rust
software rasterization — a floor we expect a GPU pipeline to leave far behind.

### Privacy and local-first
Private by default is a setting you should never have to find. The Fabric
models privacy as a first-class property of every provider
(`OnDevice` / `PrivateCloud` / `PublicCloud`), and a **`Private` policy keeps a
request on the device, full stop** — tested behavior today. AI actions that
touch your data or system will be gated by a **permission broker** (roadmap),
so intelligence is something you grant, not something you discover after the
fact.

### Infinite customization
Open all the way down. Themes are data. The design system, the Fabric, and the
package format are libraries and specifications, not a sealed product. You can
swap the model, retheme the desktop, or replace a component.

### Compatibility
A beautiful OS that runs nothing is a tech demo. Nyx is designed to run Linux
apps natively (Wayland-compatible compositor + glibc/musl), Windows apps via
**Prism** (Win32 + DirectX→Vulkan translation), and macOS apps via **Mirage**
(Cocoa/AppKit + Mach-O translation). These layers are **roadmap**, technically
deep, and legally constrained — see [Compatibility](APP-COMPATIBILITY.md) for an
honest accounting.

## Who it's for

- **Developers and power users** who want a fast, scriptable, open system and
  are comfortable on a frontier.
- **Designers and people who value calm** — anyone tired of visual noise who
  wants a focused, monochrome environment.
- **The privacy-conscious**, who want local-first AI and explicit control over
  what leaves their machine.
- **Tinkerers and contributors** who want to shape an OS while it is still
  small enough to understand end to end.

Nyx is **not yet** for people who need a stable daily driver. It is an early
open-source project; today it is a workspace of Rust crates and a desktop
*preview*, not an installable OS.

## What makes it different

| | Windows | macOS | Linux desktops | **Nyx** |
|---|---|---|---|---|
| Aesthetic | Vendor-set | Vendor-set | Varies; you assemble | **Monochrome by design**, one accent, AAA contrast |
| AI | App / sidebar | App / sidebar | Add-on | **OS service** (the Fabric), everywhere |
| Privacy default | Cloud-leaning | Mixed | Yours to configure | **Local-first**, `Private` keeps data on device |
| Openness | Closed | Closed | Open | **Open** (Apache-2.0), themes & fabric as libraries |
| Runs others' apps | — | Limited | Wine/etc. | **Designed** to run Win/macOS/Linux apps (roadmap) |
| Language / safety | Mixed | Mixed | Mixed | **Rust** throughout |

The combination is the point: not just monochrome, not just AI-native, not just
open — all three, without surrendering your existing software.

## Non-goals and honesty

We would rather under-promise. To be clear about what Nyx is **not**, today:

- **Not a shipping OS.** There is no installable Nyx, no bootable image. The
  kernel (**nyx-kernel** / "Umbra"), compositor (**nyx-compositor** / "Veil"),
  and shell (**nyx-shell** / "Atrium") are **roadmap**. Early bring-up will run
  the shell atop a Linux-compatible host while the microkernel matures.
- **Live cloud AI is not wired up.** Cloud providers have pure, unit-tested
  request/response logic, but networking is behind a future `net` feature;
  calling a cloud model today returns `NotConfigured`. The offline path
  (mock and local) works now.
- **Compatibility layers do not exist yet.** Prism and Mirage are designs.
  They carry real technical risk and **legal caveats** (Apple frameworks in
  particular); we will not ship anything we cannot ship lawfully.
- **Not a chatbot with a wallpaper.** AI is plumbing, not the product. The
  product is a fast, calm, open desktop.
- **Not chasing maximal configurability for its own sake.** The monochrome
  constraint is deliberate and stays.

If a feature is not in [Status](../README.md), assume it is a goal, not a fact.
That separation — ambition above, scrupulous honesty below — is itself a
principle.
