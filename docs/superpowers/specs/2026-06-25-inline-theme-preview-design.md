# Inline Theme Preview — Design

**Date:** 2026-06-25
**Status:** Designed; ready for implementation plan
**Parent:** `2026-06-17-startup-loading-bar-phase-2-design.md` (theming engine), follows the Control Center reskin work.

---

## Goal

Replace the slow "spawn the full overlay on every theme swap" behavior with a
small **inline preview bar embedded in the Appearance tab** that reuses the real
bar renderer — so browsing/customizing themes is instant and never opens a
separate window. The preview animates the full themed cycle (loading → ✓ Ready
chip) and can hold either end-state statically for inspection. The "Show the real
loading bar" button stays for seeing the actual overlay.

Reusing the real renderer (not a mock) means future segment-shape / visual params
flow into the preview automatically.

---

## Background (current behavior)

The Appearance section (`src/control/sections/appearance.ts`) has **two**
overlay-spawning previews today:

1. **Theme swap** — `selectTheme(id)` calls `applyChrome` + `set_theme`, then (when
   not customizing) `invoke("preview_overlay")` which spawns the overlay in
   `?demo=1` mode and plays the whole animation. Slow and disruptive on every
   click.
2. **Customize** — `openCustomize` calls `invoke("open_live_preview")` (spawns the
   overlay in `?preview=live` mode, `runLive` in `main.ts`) and streams draft
   edits to it via the `preview-params` event; `closeCustomize` calls
   `close_live_preview`.

Relevant existing pieces to reuse:
- `BarRenderer` (`src/engine/render.ts`): `setApps`, `setCompressionMode`,
  `markLaunched`, `applyIcons`, `showReady(elapsedSecs, lingerSecs, onDismiss)`.
  `showReady` currently appends the `#chip` to `document.body` (line ~99).
- `applyTheme(id, overrides = {})` (`src/themes/params.ts`) — writes the theme's
  params to `:root` CSS custom properties (`--bar-*`/`--seg-*`/`--fill-*`/etc.).
- `bar.css` (`src/engine/bar.css`) — `#bar` (absolute, top `var(--bar-offset)`,
  centered), `.seg` states, `#chip` (absolute, themed via the fill gradient/glow).
- `demo/preview.ts` `CANNED_APPS` + `runPreview(renderer, apps, cfg, onDone)` —
  the overlay demo's fill-then-showReady sequence.

---

## A. The inline preview component

A new **`src/control/preview.ts`** owns an embedded preview bar inside the
Appearance panel.

- **Reuse the real renderer.** It instantiates `BarRenderer` against an in-page
  `#bar` element placed in a preview container, and applies the active theme via
  `applyTheme(themeId, overrides)` (which already targets `:root`, so the inline
  bar reads the same params the overlay would).
- **Scope the positioning.** `bar.css` positions `#bar` as a viewport overlay
  (absolute, top `var(--bar-offset)`). A scoped CSS override
  (`.theme-preview #bar { position: static; left: auto; transform: none; … }`)
  makes the preview bar sit in-flow, centered within its container. `bar.css` is
  imported into the Control Center bundle so the preview is styled identically to
  the overlay.
- **Chip lands in the preview container, not `document.body`.** Generalize
  `BarRenderer.showReady` to append the `#chip` to the **bar's parent element**
  (`this.bar.parentElement ?? document.body`) instead of hardcoded
  `document.body`, and make the preview container `position: relative` so the
  absolutely-positioned chip anchors inside it. For the overlay the bar's parent
  *is* the body, so its behavior is unchanged — this is a safe generalization
  that keeps a single renderer for both surfaces.

The preview uses a small representative app set (the existing `CANNED_APPS` or a
trimmed ~5-segment set) — generic labels; it's about the visual style, not data.

### Public surface (consumed by `appearance.ts`)

- `mountPreview(container: HTMLElement): PreviewHandle`
- `PreviewHandle.applyTheme(themeId: string, overrides: Record<string,string>): void`
  — re-skin the inline bar (used on load, theme swap, and customize draft change).
- `PreviewHandle` internally owns play/pause/autoplay/state — see §B.

---

## B. Preview UI & interaction

Rendered under the theme buttons in the Appearance panel: the preview bar + a
control cluster **▶/⏸ Play-Pause · ☑ Autoplay · [ Bar | Ready ]**.

- **Representative static frame ("Bar"):** ~5 segments with mixed states — a
  couple **done** (filled), one **current** (shimmer), the rest **pending** — so
  the rounded end caps, fill colors, shimmer, and segment text are all visible at
  once without animating.
- **Play / Pause:** Play runs the **full themed cycle** in a loop:
  fill each segment (via `markLaunched`, staggered) → "all-done" glow pulse →
  fade → **✓ Ready chip** (themed) → brief hold → reset → loop. Pause freezes on
  the current frame. This reuses `BarRenderer` + a `runPreview`-style sequence
  whose completion step calls the generalized `showReady` with an `onDismiss`
  that loops (instead of the overlay's `finish_overlay` handoff) and a short
  preview linger.
- **Autoplay (checkbox):** when on, the loop runs continuously as you browse;
  when off, the preview holds the static frame until Play. The setting is
  remembered in `localStorage` (e.g. `slb-preview-autoplay`).
- **Bar / Ready toggle:** a segmented control for **static inspection**. With the
  animation paused (or autoplay off), it flips the held frame between the
  **loading-bar** representative frame and the **✓ Ready chip** frame, so either
  themed end-state can be studied on its own. While playing, it reflects/locks to
  the animation.

---

## C. Theme swap & customize both feed the inline preview

- **Theme swap:** `selectTheme(id)` keeps `applyChrome(id)` (window reskins) +
  `set_theme` (persist), and now calls `preview.applyTheme(id, savedOverrides[id]
  ?? {})` instead of `invoke("preview_overlay")`. No overlay spawns.
- **Customize:** the customize panel's draft-change handler calls
  `preview.applyTheme(activeTheme, draft)` (replacing the debounced
  `emit("preview-params", …)`). `openCustomize`/`closeCustomize` no longer invoke
  the live-overlay commands; opening/closing just shows/hides the controls panel
  (the inline preview is always present in the Appearance tab).

---

## D. Removed / kept

**Removed (retired with this change):**
- The `preview_overlay` auto-demo on theme swap.
- The live-overlay mechanism end to end: the `open_live_preview` /
  `close_live_preview` Tauri commands (and their registration in `lib.rs`), the
  `?preview=live` branch in `main.ts` (`runLive`), and the `preview-params` event
  + its emit in `appearance.ts`. `src/demo/live.ts` (`paintRepresentative`) is
  removed if it becomes unused.

**Kept (unchanged):**
- The **"Show the real loading bar"** button → `invoke("preview_overlay")` (the
  full `?demo=1` overlay), for seeing the real thing.
- The boot path, the `?demo=1` overlay mode, and `runDemo` in `main.ts`.

---

## E. Components & isolation

- **`src/control/preview.ts`** — owns the inline preview: build, `applyTheme`,
  play/pause/autoplay/state, the Bar/Ready toggle. Reuses `BarRenderer`. One
  clear responsibility; the play/pause/state logic is unit-testable, the visual
  reuses the renderer.
- **`appearance.ts`** — calls `preview.applyTheme(...)` on load, theme select,
  and customize draft change. Loses the overlay-spawn calls and the
  `preview-params` emit.
- **`BarRenderer` (`render.ts`)** — one small, behavior-preserving generalization
  (chip → bar's parent). Still the single renderer for overlay + preview.
- **`main.ts` / `lib.rs`** — net simpler: `runLive` branch and the
  `open_live_preview`/`close_live_preview` commands deleted.

---

## F. Testing strategy

- **TS unit**
  - Preview state machine: play ↔ pause transitions; autoplay initialized from
    `localStorage` and persisted on toggle; Bar/Ready toggle selects the held
    static frame.
  - `preview.applyTheme(theme, overrides)` results in the theme's params being
    applied (the inline bar reflects the active theme/overrides).
  - `appearance` wiring: theme select calls `preview.applyTheme` and does NOT call
    `preview_overlay`; customize draft change calls `preview.applyTheme` and does
    NOT emit `preview-params`.
  - `BarRenderer.showReady` appends the chip to the bar's parent (regression: with
    parent = body it still works for the overlay).
  - Existing engine/overlay tests stay green.
- **Manual (release build, `--control`)**
  - Switching themes reskins the window **and** the inline bar instantly, with NO
    overlay window appearing.
  - Play/Pause animates/freezes the full cycle; the **✓ Ready chip** appears in
    the cycle and is themed; Autoplay on/off persists across reopen.
  - Bar/Ready toggle holds each static state for inspection.
  - Customize: dragging colors/sliders updates the inline bar live; no overlay
    spawns; Save/Reset still persist overrides.
  - "Show the real loading bar" still opens the actual overlay demo.
  - The real boot overlay is unaffected (sanity: a normal launch still shows the
    bar).

---

## G. Out of scope

- Segment **shape** / advanced visual params (this design only makes them easy to
  add to the preview later).
- The **Startup Manager v2** arc (friendly redesign + per-app time/impact) — its
  own project.
- Any change to the real overlay/boot behavior, placement, or compression.
- Previewing multiple themes side-by-side / a gallery (still later).

---

## Done =

In the Appearance tab, switching themes instantly reskins the window and an
embedded preview bar with no overlay ever popping up; the preview can play the
whole themed cycle including the ✓ Ready chip, or hold the bar or the chip still
for a close look; customizing colors updates that same inline bar live; and the
old live-overlay machinery is gone, leaving the explicit "Show the real loading
bar" button as the only thing that opens the actual overlay.
