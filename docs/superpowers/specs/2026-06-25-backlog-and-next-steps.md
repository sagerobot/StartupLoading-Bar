# Backlog & Next Steps (as of 2026-06-25)

One place to see what's shipped and what's planned-but-not-built, so a fresh
session can pick up cleanly. Roadmap source of truth:
`2026-06-17-startup-loading-bar-overview.md`.

---

## Shipped (on `main`)

Phase 1 (core: detector, monitor, overlay, logon launch, completion) + post-1
(dynamic reordering, relevance/readiness, early-launch speed, resident-tray
Control Center) + Phase 2A (theme contract) + the 2026-06-24/25 run:
demo/preview, per-theme customization, Synthwave, **Startup Manager v1**
(rename/hide + Windows enable/disable with anti-cheat guard), **Phase 2B**
(behavior settings + sidebar Control Center reskin), **frameless themed Control
Center**, **inline theme preview**, and **animated themeable fill** (continuous
glowing-edge sweep + snappy/balanced/smooth feel).

---

## Planned, NOT yet built

### 1. Startup Manager v2 — friendly redesign + per-app time/impact  ← ONLY captured here
Builds on the shipped Startup Manager v1 (rename/hide/enable already work). This
was designed verbally in chat but never written down until now.

**Intent:** make the manager friendly for "normies." Primary use is **both, leaning
A** — A = "clean up what starts with Windows" (the enable/disable toggle is the
star), B = "tidy the loading bar" (rename/hide, secondary).

**Friendly UX changes:**
- **App icons + real names** — reuse the existing icon extraction; resolve a
  human name (exe product name / cleaned display name) instead of raw registry
  value names like `io.wowupcf.jliddev`.
- **Hide the jargon** — the source labels (`Run (HKCU)`, etc.) mean nothing to a
  normal person; replace with plain language or drop them.
- **Rename as a deliberate action** — a pencil/edit affordance, not an always-on
  text box per row (today every row is an editable input — busy, invites
  accidental edits).
- **Tuck the anti-cheat override behind "Advanced"** — "Allow toggling protected
  (anti-cheat) entries" is triple-jargon; reword + hide behind a reveal.
- **Disambiguate the two actions** — the checkbox = *disable starting with
  Windows*; "Hide" = *hide from the loading bar*. Make that distinction clear.

**Per-app startup TIME — easy, high value:** the Readiness Monitor already watches
process creation; timestamp when each app's process appears (relative to boot),
persist it (BootHistory), and show it per row. Accurate, low-risk.

**Per-app resource IMPACT — doable but APPROXIMATE:** there's no free number. Sample
each tracked process's CPU time + disk I/O during the startup window (Win32
`GetProcessTimes` + IO counters) and show a *relative* "impact" bar — i.e. a
simplified version of Task Manager's "Startup impact: Low/Med/High." Real backend
work; the numbers are ballpark, not exact. Be honest about that in the UI.

**Sequencing:** measurement-first (backend timing, then impact sampling), then the
friendly UI that displays it. Brainstorm → spec → plan → subagent-driven build,
like the rest.

### 2. Theme FX (Phase-3 on-ramp)
Per-theme bespoke leading-edge/fill effects — electric zaps, lava/molten slag,
purple arcane energy, dark shadows, particles — behind a theme effect API.
**Fully captured** in `2026-06-17-startup-loading-bar-phase-3-design.md` §10
(incl. the boot-vs-preview performance split and the procedural/minimal-art note).
The pluggable `.bar-fill-edge` seam already exists to receive it.

### 3. Finish Phase 2B's deferred bits
From `2026-06-25-phase-2b-behavior-and-control-center-design.md` (out-of-scope) +
the overview §8: a real **theme gallery** (thumbnails/mini-previews — today it's
plain theme buttons) and the **Retro pixel** theme (4th built-in).

### 4. Cross-cutting / quality (overview §9)
- **Multi-monitor** support (currently primary monitor only).
- Real-machine tuning of the **"settled" thresholds** (CPU/disk).
- Refining which autostart sources to **show vs. hide**.

### 5. Phase 3 — Ecosystem (the big one)
Full-template/plugin themes (L3), the theme API/SDK, sandboxing, and theme
import/export/sharing. Designed in `2026-06-17-startup-loading-bar-phase-3-design.md`.

---

## Suggested next pickup
**Startup Manager v2** (item 1) — it's the most-discussed un-built thing and the
backend timing piece is cheap/high-value. Theme FX (item 2) is the exciting one
but bigger. Either is a clean brainstorm → spec → plan start.
