# Animated Themeable Fill — Design

**Date:** 2026-06-25
**Status:** Designed; ready for implementation plan
**Parent:** `2026-06-17-startup-loading-bar-phase-2-design.md` (theming engine), follows the inline-theme-preview work.

---

## Goal

Replace the loading bar's per-segment instant fill + independent infinite shimmer
with **one continuous fill that sweeps across the whole bar**, driven by a smooth
controller decoupled from real-time launch events. The fill's bright **leading
edge** is themeable and rendered through a pluggable seam (so richer per-theme
effects can drop in later). The sweep's character (snappy / balanced / smooth) is
a user-selectable setting. Applies to both the real overlay bar and the inline
preview (shared renderer).

This fixes the jitter (a per-segment shimmer that restarts every time the active
segment advances — structurally discontinuous) and makes the bar "always smooth,
bounded" regardless of how bursty real app launches are.

---

## Background (current model)

- `src/engine/render.ts` `BarRenderer`: segments are absolutely-positioned nodes
  that `translateX` into a left-packed "done" cluster (launch order) via a `.25s`
  CSS transition. `markLaunched(id)` adds the app to `launched`/`launchedOrder`
  and calls `paint()`, which sets each node's state class (`done`/`current`/
  `pending`) and position.
- `src/engine/bar.css`: `.seg.done` instantly gets `background: linear-gradient(
  180deg, var(--fill-start), var(--fill-end))`; `.seg.current::after` is an
  infinite `shimmer` animation; completion = `#bar.alldone` `donepulse` then the
  `#chip`.
- Theme params (`src/themes/types.ts` + the manifests): include `fill-start`,
  `fill-end`, `done-text`, `current-text`, `glow`, and `shimmer-opacity`.
- The inline preview (`src/control/preview.ts`) and the boot overlay both use
  `BarRenderer`, so any renderer change affects both.

**Why per-segment can't be smooth:** the shimmer lives on whichever segment is
"current" and restarts from zero each time `current` advances, so the bright band
discontinuously hands off between segments. No timing tweak fixes a discrete
hand-off — the fill must be continuous and bar-wide.

---

## A. New rendering model (the core change)

Introduce a single **fill layer** inside `#bar`, behind the segments:

- A `.bar-fill` element: `position: absolute; left: 0; top: 0; height: 100%`,
  `width` set imperatively to the animated fill position (px), painted with the
  theme fill gradient (`--fill-start`→`--fill-end`). `#bar` keeps `overflow:
  hidden` so the fill is clipped to the bar's rounded shape.
- The segments lose their own `.done` background and the `.seg.current::after`
  shimmer — they become transparent **content slots** (icon + name) layered above
  the fill (`z-index` over `.bar-fill`). Each segment's **text color** still flips
  `done-text`/`seg-text` by its discrete launched state (close enough to the fill
  edge; avoids per-frame text recolor).
- Segments still `translateX` so launched apps cluster left under the fill; the
  fill width tracks `launchedCount` so the colored region and the launched
  cluster stay aligned.
- The fill's right edge is the **leading edge** (§C).

**Fill position:** target width = `fillFraction * barInnerWidth`, where
`fillFraction = launchedCount / max(total, 1)`. The controller (§B) animates the
displayed width toward that target.

> This reworks the well-tested boot renderer, so it is the main risk area: it gets
> its own task, careful isolation, and explicit manual verification on the real
> overlay (not just the preview).

## B. The fill controller

A `requestAnimationFrame` loop in `BarRenderer`:

- State: `displayedFraction` (rendered) eases toward `targetFraction`
  (`launchedCount/total`). `markLaunched` only updates the target + ensures the
  loop is running; it no longer drives the visual directly.
- **Bounded & decoupled:** the per-frame step is clamped between a **min speed**
  (so a single completion advances promptly — never laggy) and a **max speed**
  (so a burst catches up smoothly within a cap — never an instant jump, never a
  long drag). Eased (e.g. exponential approach clamped to the min/max band).
- **Idle stop:** when `displayedFraction == targetFraction`, the loop stops
  (no rAF churn while parked) — important for the lightweight/boot promise.
- **Reduced motion:** `prefers-reduced-motion` → set displayed = target
  immediately (no rAF easing).
- **Pure core:** a pure `stepFill(displayed, target, feel, dtMs) -> nextDisplayed`
  function holds the easing + min/max-bound math, unit-tested in isolation. The
  rAF loop is a thin wrapper that calls it and writes the width.

## C. Leading edge — themeable + pluggable seam

- The leading edge is rendered by an **isolated element/class** (e.g. a child of
  `.bar-fill`, or a `.bar-fill-edge`), NOT baked into segments — so a future
  effect can swap the edge renderer without touching the segment/fill logic.
- Default (and only) effect this round: a bright vertical edge + soft glow that
  **gently pulses while parked** (the "still working" indeterminate cue) and
  **glides** as the fill width advances.
- **New theme params** (added to `ThemeParam[]` in every manifest, so they appear
  in the Customize panel + persist per-theme):
  - `--fill-edge` (color): the leading edge's bright color.
  - `--fill-edge-intensity` (range/number): brightness/spread of the edge glow.
- **Removed theme param:** `--shimmer-opacity` (the shimmer is gone). Old
  `theme_overrides` that reference it are harmlessly ignored (the renderer no
  longer reads it).

## D. Sweep-feel selector

- **Config:** new field `fill_feel: String` — `"snappy" | "balanced" | "smooth"`,
  default `"balanced"` (struct-level `#[serde(default)]` + `impl Default` init;
  old configs still load). Each preset maps to a set of controller bounds
  (min/max speed + easing) in the frontend.
- **Backend command:** `set_fill_feel(feel: String) -> Result<(), String>`
  (mirrors `set_theme`; normalizes unknown → `"balanced"`), registered in
  `lib.rs`.
- **Appearance UI:** a 3-way segmented selector (like the preview's Bar/Ready
  toggle) in the Appearance tab; on change it persists via `set_fill_feel`,
  updates the preview's controller live, and is initialized from `get_config`.
- The TS `Config` interface gains `fill_feel: string`.

## E. Both bars

The change lives in the shared `BarRenderer` + `bar.css` + theme params, so the
real overlay and the inline preview both render the new fill. The preview's player
(play/pause/autoplay) drives `markLaunched` as before; the feel selector lets the
user audition snappy/balanced/smooth against the live preview.

## F. Lightweight (non-negotiable for boot)

- The rAF loop runs **only while animating** and stops when parked, so an idle or
  finished bar costs nothing.
- The edge is **pure CSS** (gradient + box-shadow/filter glow) — **no WebGL, no
  particle systems** on the real bar. Boot-time cost stays negligible, honoring
  the project's lightweight constraint (the bar runs during the logon storm).

## G. Components & isolation

- **`stepFill` (render.ts, pure)** — easing + bounds; the testable heart.
- **`BarRenderer` fill controller** — owns `displayedFraction`/`targetFraction`,
  the rAF loop, the `.bar-fill` width, and idle-stop. `markLaunched`/`setApps`/
  `showReady` updated to drive the target instead of per-segment fill.
- **`.bar-fill` + leading-edge element (bar.css)** — the visual; the edge is its
  own isolated piece (the pluggable seam).
- **theme manifests** — `--fill-edge`/`--fill-edge-intensity` added, `--shimmer-
  opacity` removed.
- **config.rs / commands.rs / lib.rs** — `fill_feel` field + `set_fill_feel`.
- **appearance.ts** — the feel selector wiring; feeds the preview controller.

## H. Out of scope → captured for later

- **Theme FX (Phase-3 on-ramp):** per-theme bespoke leading-edge effects —
  electric zaps, lava/molten slag, purple arcane energy, dark shadows — via
  particle systems / SVG / canvas, behind a **theme effect API** that swaps the
  edge renderer (the §C seam is the hook). Requires a **boot-vs-preview
  performance split** (rich in the Control Center preview, tasteful/cheap on the
  real boot bar) and graceful fallback. Most effects can be **procedural** (zero
  art) — generated SVG/canvas; at most a single small texture later. This is the
  natural on-ramp to Phase 3's full-template/plugin themes and is recorded in the
  roadmap.
- **Per-theme default feel** (the feel is a single global user setting this round;
  a theme could suggest a default feel later).
- No change to the boot detection/monitor, placement, compression, or the chip.

## I. Risks & mitigations

- **Renderer rework (primary risk):** swapping per-segment fill for a continuous
  layer touches the live boot path. Mitigation: isolate the fill layer + controller
  in their own task, keep the segment reorder/transform logic intact, unit-test
  `stepFill`, and manually verify the **real overlay** (a genuine login), not just
  the preview.
- **Fill/segment desync:** the fill width (controller-eased) and a segment's
  `.25s` slide are independent; both are smooth so minor desync is acceptable —
  tuned visually.
- **Feel tuning:** the three presets' exact constants are dialed in the manual
  pass against the live preview.

---

## Done =

The loading bar fills with one continuous sweep — a glowing leading edge that
pulses while waiting and glides forward as apps come online, smooth and bounded no
matter how bursty the launches are. Each theme colors the edge its own way (a new
Customize control), the user picks snappy / balanced / smooth in Appearance and
sees it live in the preview, the real boot bar stays lightweight (pure-CSS, rAF
only while moving), and the architecture leaves a clean seam for the wild
per-theme effects to land later.
