# App Compatibility

> **Status: mostly ROADMAP — analysis front-end shipped.** The runtime translation
> layers described here — **Prism** (Windows) and **Mirage** (macOS) — are design targets,
> not running code: Nyx cannot *execute* a foreign binary yet. What *is* built and tested is
> the first stage of *both* layers, the `nyx-compat` crate: bounds-checked parsers for
> **PE/COFF** (headers, sections, import table) and **Mach-O** (header, load commands, linked
> dylibs — thin and universal binaries), plus **Win32** (Prism) and **macOS framework**
> (Mirage) surface models that report, for any binary, which imports/links the layer covers
> and whether it could run (`cargo run -p nyx-compat --example inspect` /
> `--example inspect_macho`). The "translated WIN32 spreadsheet" you may
> see in a rendered gallery PNG is still a *static mock* drawn from design tokens to
> illustrate the intended look — it is not a real running Windows application.
> See [Architecture](ARCHITECTURE.md) and [Roadmap](ROADMAP.md) for the bigger picture.

Nyx OS aims to run software written for **Linux, Windows, and macOS** without forcing
users to dual-boot or run heavyweight virtual machines. We approach this with three
separate tracks, because the three platforms are not equally tractable. One is nearly
free; one is hard but well-trodden; one is genuinely difficult and legally delicate.

We are honest about which is which.

| Track | Mechanism | Difficulty | Lineage | Status |
|-------|-----------|-----------|---------|--------|
| Linux | Native execution | Low | — | Roadmap |
| Windows | **Prism** translation layer | Medium–High | Wine / Proton | Roadmap |
| macOS | **Mirage** translation layer | Very High | Darling | Roadmap |

---

## Track 1 — Linux apps (native)

Linux is not really a "compatibility" problem for Nyx OS; it is the path of least resistance.

The planned [nyx-compositor](ARCHITECTURE.md) (codename "Veil") is **Wayland-protocol-compatible**.
A Linux GUI application speaks Wayland to a compositor, links against `glibc` or `musl`,
and calls into the kernel via the standard Linux syscall ABI. Once the [nyx-kernel](ARCHITECTURE.md)
(codename "Umbra") presents a Linux-compatible syscall surface — and during early bring-up,
while the shell runs atop a Linux-compatible host — those applications run **natively**:
real binaries, no emulation, no translation. We provide a standard libc and a conformant
Wayland implementation; existing software does the rest.

There are still real tasks here — XWayland for legacy X11 apps, an accessibility bridge,
clipboard and drag-and-drop protocols, portal services for sandboxed file access — but
none of it requires reverse-engineering a foreign ABI. This track is "merely engineering."

---

## Track 2 — Windows apps via Prism

**Prism** is the codename for the Windows compatibility layer. It is a re-implementation of
the Win32 runtime, in the **Wine / Proton lineage**: not emulation of an x86 CPU, but
*ABI translation* — Windows binaries run as native code while Prism stands in for Windows.

### PE loading

Windows executables use the **PE/COFF** format (`.exe`, `.dll`). **Built today** (`nyx-compat`):
a parser that reads the DOS/COFF/optional headers, the section table, and the import directory
— recovering each imported DLL and the function names it pulls in (the exact surface Prism must
provide). It is bounds-checked and never panics on malformed input. **Roadmap:** Prism's loader
will then map a PE image into memory, apply base relocations, resolve the import address table
against Prism's own DLL implementations, set up thread-local storage, and transfer control to the
entry point. From the binary's perspective it has been loaded by Windows. CPU instructions
execute directly on the host x86-64 (or via a separate JIT on ARM — out of scope here);
only the *operating-system interface* is synthesized.

### The Win32 API surface

This is the hard part, and it is mostly a question of breadth. Prism must provide
work-alike implementations of the Windows DLLs that applications link against:

- `kernel32` / `ntdll` — processes, threads, memory, files, synchronization, mapped onto
  Nyx (and ultimately Umbra) primitives.
- `user32` / `gdi32` — windowing, input, and 2D drawing, bridged to nyx-compositor surfaces.
- `comctl32` / `comdlg32` / `shell32` — common controls and dialogs.
- `advapi32`, `ole32`, registry emulation, and a long tail of smaller libraries.

The Win32 surface is enormous and only partially documented. Prism is reached **incrementally**:
real applications exercise real code paths, and coverage grows app by app. We make no promise
that an arbitrary Windows binary will run on day one — or ever.

### DirectX → Vulkan graphics translation

Games and GPU-accelerated apps target **Direct3D**. Prism translates these to **Vulkan**,
which nyx-compositor speaks natively — the **DXVK-style** approach proven by Proton. Direct3D
9/10/11 (and, longer term, D3D12) calls are translated into Vulkan command buffers; HLSL
shaders are cross-compiled to SPIR-V. Because Vulkan is a thin, explicit API, this translation
is comparatively low-overhead.

### Performance expectations

Honestly stated: **CPU-bound code runs at near-native speed**, because the instructions are
native — only the OS boundary is crossed. The overhead lives in API translation, which is
amortized and, for graphics, has been shown by the Proton ecosystem to be small. Realistic
expectation: **80–100% of native** for many applications and games, with outliers in both
directions. This is an aspiration grounded in a well-understood technique, not a benchmark
of Prism, which does not yet exist.

---

## Track 3 — macOS apps via Mirage

**Mirage** is the macOS compatibility layer, in the **Darling lineage**. It is the hardest of
the three tracks, and we want to be candid about *why*.

### Mach-O loading

macOS binaries use the **Mach-O** format and the `dyld` dynamic linker. **Built today**
(`nyx-compat`): a parser that reads the Mach-O header (architecture, file type), walks the load
commands, recovers every linked dylib/framework via the `LC_LOAD_DYLIB` family and the entry
point via `LC_MAIN`, and transparently descends into the first slice of a universal ("fat")
binary. **Roadmap:** Mirage's loader must then honor the remaining load commands, resolve
dependencies via a re-implemented dynamic
linker, and translate the **macOS/BSD syscall ABI** into Nyx primitives. This part is tractable
and structurally similar to Prism's PE work.

### Cocoa / AppKit — why this is so hard

The difficulty is not the binary format; it is the **frameworks**. A real macOS application is
not "an executable plus some syscalls." It is a thin shell over enormous, proprietary Objective-C
and Swift frameworks — **Foundation, AppKit, Core Animation, Core Graphics, Metal**, and dozens
more — that embody decades of behavior, much of it undocumented and quietly relied upon.

To run such an app, Mirage must provide a **clean-room reimplementation** of those frameworks:
its own Objective-C runtime, its own AppKit work-alikes rendering to nyx-compositor, its own
Core Graphics drawing, and a **Metal → Vulkan** translation layer analogous to DXVK. This is a
multi-year effort, and full fidelity for complex apps is not realistically achievable. We expect
Mirage to target **well-behaved, framework-conservative applications first**, and we expect the
long tail to remain unsupported for a long time — possibly indefinitely.

### The legal gray area

macOS compatibility also carries the sharpest **legal** considerations of the three tracks, which
is the subject of the next section.

---

## Legal & ethical considerations

We take this seriously and design around it from the start.

- **Clean-room reimplementation only.** Prism and Mirage are built by reimplementing *documented
  and observed behavior* of public APIs — Win32, Cocoa, AppKit — from scratch. We do not, and
  will not, copy proprietary source code or disassemble shipping system binaries to lift their
  internals.
- **We ship no proprietary frameworks.** Nyx OS will **never** redistribute Microsoft's or Apple's
  DLLs, dylibs, frameworks, fonts, or other copyrighted system components. Prism and Mirage are
  *our* implementations of the *interfaces*. Where a user legally owns components and wishes to
  supply them, that is the user's responsibility, not ours.
- **APIs vs. expression.** Our work rests on the principle that an API — the set of function names,
  signatures, and behaviors needed for interoperability — is a functional interface. We reimplement
  the interface; we do not copy the implementation.
- **Trademarks.** "Windows," "macOS," "DirectX," "Metal," "Cocoa," and "Wine" are trademarks of their
  respective owners. We use them only nominatively, to describe compatibility. Nyx OS, Prism, and
  Mirage are not affiliated with, endorsed by, or sponsored by Microsoft or Apple.
- **DMCA and anti-circumvention.** We will not bypass DRM, code-signing enforcement, or other
  technical protection measures (e.g. Apple's notarization or activation systems). Software that
  requires such circumvention to run is **out of scope**.
- **No piracy.** These layers exist to run software users are licensed to use. They are not a tool
  for evading licensing, and we will not optimize for that use case.

This is our engineering and ethical posture; it is **not legal advice**, and the law here is
unsettled and jurisdiction-dependent. Anyone redistributing or building on this work should seek
their own counsel.

---

## What this is NOT

To prevent misunderstanding:

- **Not shipped.** None of this runs today. Prism and Mirage are roadmap codenames, not binaries.
- **Not emulation.** Prism and Mirage translate the OS ABI; they do not emulate a CPU. (Running an
  x86 binary on ARM would require a separate JIT, which is a distinct, later concern.)
- **Not a virtual machine.** There is no guest Windows or guest macOS, and no Microsoft or Apple
  code involved. If you want a full, legitimate copy of those OSes, use a VM — that is a different
  product with different licensing.
- **Not a redistribution of proprietary frameworks.** We ship our own clean-room code, never
  Microsoft's or Apple's.
- **Not "100% compatibility."** Compatibility is incremental and app-specific. Many applications
  will work eventually; some never will. We will publish honest, tested compatibility data rather
  than blanket claims — and we will not present aspiration as fact.

---

### Related documents

- [Architecture](ARCHITECTURE.md) — kernel, compositor, and shell design.
- [Roadmap](ROADMAP.md) — sequencing and milestones.
- [Security](ARCHITECTURE.md) — sandboxing, capabilities, and the permission broker that gates
  translated apps.

*Licensed under Apache-2.0.*
