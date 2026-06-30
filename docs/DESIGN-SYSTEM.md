# nyx-design — The Nyx OS Design System

`nyx-design` is the visual foundation of **Nyx OS**, the monochrome, AI-native
operating system. It is a **library crate that is built and tested today**: a
complete, accessible UI palette and a full set of design tokens, all derived
from a tiny number of human decisions and overridable from plain TOML.

The premise is simple and load-bearing for the whole OS: Nyx is **monochrome by
design, yet infinitely customizable**. You pick two colors — a background and a
foreground — and an entire coherent theme falls out. Add one optional accent for
personality without breaking the monochrome character. Every theme that ships
meets **WCAG AAA (≥ 7:1)** contrast for body text out of the box.

> Status: `nyx-design` is real, compiles, and is covered by unit tests including
> contrast assertions. The desktop you see in the [gallery](#the-gallery) is
> produced by `nyx-compositor-preview`, a software renderer that reads these
> tokens. The GPU compositor (codename **Veil**) and the shell (**Atrium**) are
> roadmap; see [Architecture](ARCHITECTURE.md).

## The two-seed monochrome derivation

A theme is generated from exactly two **seed** colors:

- `base` — the deepest background.
- `ink` — the strongest foreground.

`Theme::mono` interpolates a **fixed ramp** between these seeds. Each role is a
`mix(base, ink, t)` at a constant stop `t`, so the same stops produce a correct
dark theme (light ink over dark base) or light theme (dark ink over light base)
— the mix is symmetric in its seeds. The stops are:

| Role             | Stop `t` | Direction          |
| ---------------- | -------- | ------------------ |
| `base`           | 0.000    | seed (background)  |
| `surface`        | 0.045    | toward ink         |
| `surface_raised` | 0.085    | toward ink         |
| `overlay`        | 0.120    | toward ink         |
| `line`           | 0.160    | toward ink         |
| `line_strong`    | 0.280    | toward ink         |
| `ink_faint`      | 0.400    | toward ink         |
| `ink_subtle`     | 0.560    | toward ink         |
| `ink_muted`      | 0.740    | toward ink         |
| `ink`            | 1.000    | seed (foreground)  |

```rust
use nyx_design::{Color, Theme, Appearance};

// Two seeds in, a full accessible palette out.
let theme = Theme::mono(
    "Midnight",
    Color::from_hex("#0A0A0B").unwrap(),
    Color::from_hex("#F5F5F4").unwrap(),
    Appearance::Dark,
);

assert!(theme.ink_contrast() >= 7.0); // AAA body text, guaranteed by the ramp
```

Because the ramp is monotone, surfaces step predictably from `base` upward and
ink strengths step down toward the base — a property the tests assert directly.
`Theme::inverted()` simply swaps the two seeds and re-derives, so
`obsidian().inverted()` is a clean light counterpart of a dark theme.

### The optional accent

A monochrome theme defaults `accent` to `ink` (i.e. no color at all).
`Theme::with_accent` layers in one color and auto-picks a readable `accent_ink`
(black or white) for text drawn on it:

```rust
let theme = Theme::obsidian().with_accent(Color::from_hex("#7C9CFF").unwrap());
// accent_ink chosen by best contrast against the accent
```

## Semantic color roles

The renderer never reaches for raw colors; it consumes **semantic roles**. This
is what makes re-skinning a one-line change — swap the seeds, every role moves
with them. The resolved `Theme` exposes:

- **Surfaces** (deepest → highest): `base`, `surface`, `surface_raised`,
  `overlay`.
- **Foreground inks** (strongest → faintest): `ink`, `ink_muted`, `ink_subtle`,
  `ink_faint`.
- **Structure**: `line`, `line_strong`.
- **Accent**: `accent`, `accent_ink`.
- **Effects**: `shadow`, `glow`, `scrim`.
- **Status inks**: `positive`, `negative` (kept near-monochrome by default; the
  presets tint them gently).

The two seeds are also retained on the theme as `base_seed` and `ink_seed` so a
theme editor can re-derive the ramp after a tweak.

## Token groups

Color is only half of the system. `DesignSystem` bundles the resolved `Theme`
with non-color tokens, all of them plain, overridable data:

### Typography — a modular scale

One `base_size` and one `scale_ratio` drive the entire type hierarchy.
`Typography::size(step)` returns `base_size * scale_ratio.powi(step)`, so the UI
rescales coherently from a single number:

```rust
let ds = nyx_design::DesignSystem::obsidian();
let t = &ds.typography;
let caption = t.size(-1);  // one ratio step down
let body    = t.size(0);   // == base_size
let heading = t.size(2);   // two steps up
let leading = t.line_px(0); // size(0) * line_height
```

Typography also carries `display`/`text`/`mono` font stacks (tried in order by
the renderer), `line_height`, `tracking` (em), and named `weights`.

### Spacing, radii

Spacing is built from a single base `unit` (default `4.0`); `Spacing::at(n)`
returns `unit * n`. Radii are a named scale `xs / sm / md / lg / xl / pill`,
where `pill` is effectively a full pill or circle.

### Motion — cubic-Bézier easing

Motion tokens pair durations (`instant`, `fast`, `base`, `slow`, in ms) with a
vocabulary of CSS-style `cubic-bezier` curves: `STANDARD`, `DECELERATE`,
`ACCELERATE`, `EMPHASIZED`, and `LINEAR`. `Easing::at(x)` evaluates the eased
output for input progress, solving for the curve parameter with Newton–Raphson
and a bisection fallback:

```rust
use nyx_design::Easing;
let y = Easing::DECELERATE.at(0.5); // eased progress at the midpoint
```

### Elevation

`Elevation` is a four-step shadow ramp (`low`, `medium`, `high`, `overlay`)
tuned separately for dark and light surfaces (`Elevation::for_dark()` /
`for_light()`). When a theme resolves, the elevation shadows are tinted toward
the theme's own `shadow` color so floating surfaces stay cohesive with the
palette.

## TOML theme files and per-role overrides

Themes are authored in human-friendly TOML and loaded with
`DesignSystem::from_toml`. A document either names a built-in `preset`
(`obsidian` | `paper` | `graphite`) **or** supplies ad-hoc `base`/`ink` seeds,
then overrides anything it cares about. Every field is optional — an empty file
is a valid Obsidian theme, and unknown fields are rejected (`deny_unknown_fields`)
to keep theme files honest.

Override precedence is: **preset or seeds → accent → explicit `[theme]` role
overrides**, with token sections (`[typography]`, `[spacing]`, `[radii]`)
applied on top.

```rust
let ds = nyx_design::DesignSystem::from_toml(r##"
    preset = "paper"
    accent = "#3B82F6"
    name = "Studio Light"

    [typography]
    base_size = 16.0
    scale_ratio = 1.25

    [theme]            # individual role overrides win over the preset
    overlay = "#EFEFEA"
"##).unwrap();
```

### The Nocturne example

`themes/nocturne.toml` is the bundled custom theme: a blue-black base, a warm
near-white ink, and a single electric periwinkle accent. Everything else — every
surface, ink strength, border, and shadow — is derived from those seeds.

```toml
name = "Nocturne"
base = "#0B0D12"      # deep blue-black background
ink  = "#ECEDF4"      # near-white foreground
appearance = "dark"
accent = "#7C9CFF"    # the one splash of color: electric periwinkle

[typography]
base_size = 15.0
scale_ratio = 1.22
display = ["SF Pro Display", "Inter", "Helvetica Neue", "sans-serif"]

[radii]
md = 14.0
lg = 20.0
xl = 30.0

[theme]
# A touch more separation between the palette overlay and the wallpaper.
overlay = "#161A22"
```

Note that Nocturne uses **ad-hoc seeds** (no `preset`) plus exactly one `[theme]`
override (`overlay`) — proof that the ramp does almost all the work.

## Accessibility (WCAG AAA)

Contrast is computed, not eyeballed. `Color` implements WCAG
`relative_luminance()` and `contrast_ratio()`, and `Theme::ink_contrast()`
reports primary ink over base. The crate's tests assert that **every built-in
preset clears 7:1** (AAA for body text), that inverted themes stay accessible,
and that auto-chosen `accent_ink` remains readable on its accent. Because real
themes are derived from the same ramp and validated by the same checks,
accessibility is a structural property of the system rather than a manual audit.

## The gallery

`nyx-compositor-preview` composes the full Nyx desktop — wallpaper with bloom and
dot-grid, frosted menubar with the Aria pill, app windows (including a translated
Win32 spreadsheet), the [Oracle](AI-FABRIC.md) command palette, and a dock —
entirely from `nyx-design` tokens, then writes a PNG. Re-skinning the entire
desktop is **a one-flag change**: pass a different theme and every role,
shadow, and type size moves with it.

```bash
cargo run -p nyx-compositor-preview -- --theme obsidian          --out out/nyx-obsidian.png
cargo run -p nyx-compositor-preview -- --theme paper             --out out/nyx-paper.png
cargo run -p nyx-compositor-preview -- --theme graphite          --out out/nyx-graphite.png
cargo run -p nyx-compositor-preview -- --theme themes/nocturne.toml --out out/nyx-nocturne.png
```

| Theme | Seeds | Render |
| ----- | ----- | ------ |
| **Obsidian** (flagship dark) | `#0A0A0B` / `#F5F5F4` | [out/nyx-obsidian.png](../out/nyx-obsidian.png) |
| **Paper** (flagship light)   | `#FAFAF7` / `#0B0B0C` | [out/nyx-paper.png](../out/nyx-paper.png) |
| **Graphite** (mid-dark)      | `#17181A` / `#E7E8EA` | [out/nyx-graphite.png](../out/nyx-graphite.png) |
| **Nocturne** (custom, TOML)  | `#0B0D12` / `#ECEDF4` + periwinkle | [out/nyx-nocturne.png](../out/nyx-nocturne.png) |

The same image was produced four times from the same renderer; only the theme
changed. That is the design system working as intended — and the contract the
GPU compositor will inherit once **Veil** is real.

## See also

- [Architecture](ARCHITECTURE.md) — how the pieces fit and what is shipped vs.
  roadmap.
- [AI Fabric](AI-FABRIC.md) — `nyx-ai`, Aria, and the Oracle.

---

`nyx-design` is part of Nyx OS and is licensed under **Apache-2.0**.
