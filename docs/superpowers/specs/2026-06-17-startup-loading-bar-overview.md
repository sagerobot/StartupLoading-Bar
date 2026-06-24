# Startup Loading Bar — Project Overview & Roadmap

**Date:** 2026-06-17
**Status:** Phase 1 built & merged; Phase 2 split into 2A (theme contract) → 2B (engine), 2A next
**Author:** sagerobot + Claude

---

## 1. Vision

A lightweight Windows 11 desktop overlay that appears the moment you reach the
desktop after login and shows, in real time, the progress of your startup
programs coming online — so you know **when your PC has stopped thrashing and is
actually ready to use.**

What began as a personal utility has a larger ambition: the loading bar is a
**theming canvas**. Themes are the headline feature — sleek, animated, deeply
customizable, and ultimately shareable. The end goal is a polished product
people install for the utility and stay for the customization.

### The core user problem
"When I turn on my PC it takes a while, and I want to know once everything is
open and I can use my PC without it being sluggish."

### The "done" signal (combined A + B)
There is no single Windows event meaning "startup is complete," so we combine two
signals:
- **A — App checklist:** enumerate the expected autostart apps and tick each off
  as its process appears. Gives a concrete, segmented progress display.
- **B — System settling:** watch CPU + disk activity drop from the post-login
  spike to a stable idle baseline. This is the signal that best matches the felt
  sense of "it's not sluggish anymore."

The headline is the **"✓ Ready" moment** (driven mostly by B); the app checklist
(A) is the supporting, visible detail.

---

## 2. Non-negotiable constraints

1. **Lightweight.** A tool that reports when startup is done must not itself be a
   heavy startup program. Small binary, low RAM, minimal CPU.
2. **Appears first (or near-first) and is always correct.** See §4.

---

## 3. Tech stack — Tauri (locked)

**Tauri** = a Rust core + a web frontend rendered through Windows 11's
already-installed, already-warm **WebView2** runtime.

Why it wins for this product:
- **Tiny footprint** (~5–10MB binary, low RAM) — satisfies constraint #1.
  Electron (~100–150MB, Chromium bundled, RAM-hungry) was rejected for this
  reason; it's ironic for a startup-performance tool.
- **Web-based theming.** Themes are HTML/CSS/JS bundles — ideal for the
  animation-rich, community-authored theming vision (Phases 2–3).
- **Clean native access.** Rust handles the Windows internals (registry,
  processes, performance counters).
- Native C#/.NET (WPF/WinUI) was rejected: expressive theming + community-authored
  skins are very hard to deliver natively.

---

## 4. The "first to open" strategy

"Be the first program to open" has two parts, handled separately:

- **Appear first (visual, best-effort):**
  - **Launch mechanism (revised in Phase 1D):** a logon **scheduled task** fires
    earlier than `Run`-key entries, BUT on locked-down Windows 11 creating one
    requires **elevation** (confirmed on the dev machine: `schtasks /create` and
    the COM API both return access-denied non-elevated). Forcing a UAC prompt on
    a consumer utility is bad UX, so we **default to the HKCU `Run` key** (no
    elevation — the same mechanism Steam/Discord/OneDrive use), and only use a
    scheduled task when it can be created without elevation. Net: we usually
    launch alongside other `Run` entries, not strictly first.
  - Keep our own startup cost minimal; **show the overlay window instantly** and
    do heavier initialization asynchronously behind it.
  - Result: near the front of the launch order in practice; exact "first" is not
    guaranteed (and doesn't need to be — see below).
- **Track correctly (guaranteed, not dependent on being first):**
  - On launch, enumerate the **complete expected autostart set** (so we know
    everything that *should* start regardless of order).
  - **Reconcile against already-running processes** — anything that beat us shows
    correctly as "already done." We never miss an app.

This decoupling means accuracy never depends on winning the launch race.

---

## 5. High-level architecture

Five independently-testable components:

1. **Startup Detector** (Rust) — enumerates the expected autostart set; resolves
   each entry's display name + icon (extracted from the `.exe`).
2. **Readiness Monitor** (Rust) — watches process creation (segments tick off
   live) and the system-settling signal (CPU/disk → stable idle baseline) to
   decide the "✓ Ready" moment. Emits events.
3. **Overlay Window** (Tauri) — transparent, borderless, always-on-top,
   click-through; positioned top-center ~50px down; instant to show.
4. **Theme Engine** (web frontend) — renders the bar from a theme bundle
   (HTML/CSS/JS + a manifest of customizable params). Grows skins → animations →
   full templates across phases.
5. **Config & Settings** — persists chosen theme, per-theme customizations, and
   behavior options. Settings UI grows across phases.

### Data flow
```
Startup Detector → expected app list
        │
        ▼
Readiness Monitor ── emits ──▶ app-launched · settling · ready
        │                              │
        └──────────────────────────────┘
                       ▼
            Theme Engine (frontend) renders & animates current state
                       ▼
        on "ready": play completion animation → fade →
        lingering "✓ Ready (took Ns)" confirmation (auto-dismiss/dismissable)
```

---

## 6. Settled UX decisions (apply across phases)

- **Placement:** top-center of the primary monitor, ~50px down.
- **Shape:** a **segmented bar** — one segment per app, each showing the app's
  **icon + name**. Sleek, **rounded pill ends**. (Rounding rule: only the outer
  bar ends are rounded; the moving fill has a **flat leading edge** and inherits
  rounding via the container clip — avoids the "pill-within-a-pill" bug.)
- **Width behavior:** bar width scales with app count up to a hard cap of
  **⅓ of the monitor width**; beyond the cap, segments **compress equally**.
- **Compression behavior (configurable; Phase 1 default = "current app keeps its
  name"):** as segments narrow, names truncate then hide (icon-only), except the
  actively-loading segment, which stays wide enough to show its name. Other modes
  (truncate-then-hide-all; always icon-only past cap) become user options in
  Phase 2.
- **Completion behavior:** when "ready," play the theme's completion animation,
  then fade out leaving a small **"✓ Ready (took 47s)"** confirmation that
  auto-dismisses after a few seconds (and is manually dismissable).
- **Animation intent:** lean into the "loading" feel — fill sweep + shimmer on
  the active region, per-theme flourishes.

---

## 7. Theming model — three expressiveness levels

- **Level 1 — Skins:** same segmented-pill structure; swap colors, fonts,
  textures, glow, icon styling. Cheap; user-editable via config.
- **Level 2 — Skins + custom animations:** same structure, but each theme defines
  its own fill / shimmer / "app complete" / "all done" animations.
- **Level 3 — Full templates / plugins:** a theme can fully restructure the
  layout (radial/circular loader, vertical stack, particle effects, no segments).
  Essentially a plugin system.

Phasing maps onto these levels (see §8).

---

## 8. Phase roadmap

| Phase | Theme level | Outcome |
|-------|-------------|---------|
| **1 — Core** ✅ done | One flagship theme (built to L2 shape, hard-coded) | Detector + Monitor + overlay + flagship segmented-pill theme + logon auto-launch + fade-to-confirmation. Plus (post-1) dynamic reordering, relevance/readiness tuning, early-launch speed, and the resident-tray Control Center. Proves the magic; fully usable. |
| **2A — Theme contract** | L1 + a 2nd theme | The load-bearing slice: make the overlay render purely from data (params injected as CSS custom properties, no styling hard-coded in render logic), extract Glass into a manifest-shaped bundle, and add **one second built-in theme** to validate the seam. No settings UI yet. Small/medium; de-risks the contract before more surface depends on it. |
| **2B — Theming engine** | L1 + L2 | The rest of the engine on top of 2A's contract: more built-in themes, theme picker, per-theme customization (colors, toggles, compression mode), real settings UI with live preview. |
| **3 — Ecosystem** | L3 | Full-template/plugin themes + theme import/export/sharing for the community. |

> **Sequencing rule (added during Phase 1 build):** the **theme contract is the
> load-bearing interface** — the overlay, the Control Center, a future Startup
> Manager, and the settings UI all render *through* it. Establish that interface
> **early** (2A), but defer the broad UI surface (2B). Two reasons: (1) stable
> interfaces are cheapest to set before more code depends on the concrete
> implementation, so every feature built afterward is theme-aware from birth
> instead of retrofitted; (2) you can't extract a good abstraction from a single
> example — adding a *second* theme in 2A forces the seam to be real before the
> full manifest/settings machinery is committed. The **Startup Manager** (fleshing
> out the Control Center beyond Windows deep-links) slots in **after 2A** so it is
> born themed rather than re-skinned later. The Control Center already chose
> CSS-variable theming for exactly this forward-compat reason.

Each phase has its own detailed design doc and gets its own implementation plan.

- Phase 1: `2026-06-17-startup-loading-bar-phase-1-design.md`
- Phase 2 (2A + 2B): `2026-06-17-startup-loading-bar-phase-2-design.md`
- Phase 3: `2026-06-17-startup-loading-bar-phase-3-design.md`

---

## 9. Cross-phase open questions / decisions to revisit

- Exact process-watch mechanism: ETW vs WMI process-creation events vs polling
  (tradeoff: latency vs overhead vs complexity). Decided per Phase 1 design.
- Exact "settled" thresholds (CPU %, disk queue/throughput, stability window).
  Will need real-machine tuning.
- Multi-monitor: Phase 1 targets the primary monitor; revisit later.
- Which autostart sources to display vs. ignore (e.g., hide background services,
  show user-facing apps). Defined in Phase 1 design.

## 10. Implementation sequencing notes (added during planning)

Phase 1 is being built as four sub-plans (`docs/superpowers/plans/`):
- **1A — scaffold + Startup Detector** (registry + startup folders).
- **1B — Readiness Monitor.** Also picks up **scheduled-task logon enumeration**
  (pulled out of 1A to keep that plan focused; COM-heavy).
- **1C — overlay + Glass theme.** Also where **icon extraction** lands (icons are
  consumed by the renderer here, not in the detector).
- **1D — logon launch + completion flow.**
