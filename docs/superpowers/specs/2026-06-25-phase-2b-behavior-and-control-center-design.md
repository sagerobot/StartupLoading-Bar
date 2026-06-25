# Phase 2B (slice) — Behavior Settings + Control Center Reskin

**Date:** 2026-06-25
**Status:** Designed; ready for implementation plan
**Parent:** `2026-06-17-startup-loading-bar-phase-2-design.md` (§2B), `2026-06-17-startup-loading-bar-overview.md`

---

## Goal

Close out the *functional* gaps in Phase 2B's behavior options and give the
Control Center a real, scalable shell. Today several behavior fields are stored
in `Config` but **dead** (never honored), and the Control Center is a growing
stack of flat cards. This slice makes every behavior option real and editable,
and reorganizes the window into a **sidebar-navigation** layout with a dark,
rounded aesthetic.

**Out of this slice (deferred to a later 2B round):** the theme **gallery**
(thumbnails/mini-previews — today's per-theme buttons stay) and the **Retro
pixel** theme. Phase 3 (sharing/plugins) is untouched.

---

## Current state (what's wired vs. dead)

From reading the code at design time:

- `run_at_login` — ✅ honored (`launch::sync`); no UI control yet.
- `confirmation_linger_secs` — ✅ honored (passed to `showReady`); no UI control.
- `post_boot` / `close_action` — ✅ honored; set **once** at onboarding, with no
  way to change them afterward.
- `enabled` — ⚠️ stored, **never gates the overlay**: the bar always shows.
- `compression_mode` — ⚠️ stored and present in the renderer's `Config`
  interface, but the renderer **ignores it** (compression is purely width-based:
  a `.compressed` class toggled at `segmentWidth < 90`).
- **Placement offset** — ❌ not in `Config` at all; the overlay spans the full
  monitor width pinned to the **top** edge, and the bar's ~50px drop is hardcoded
  in CSS.

---

## A. Architecture

### Frontend module split

`src/control/control.ts` has accreted theme selection, the customize panel, and
the Startup Manager, and Behavior would be a fourth concern. Refactor into a thin
**nav shell** plus **one module per section**:

- `src/control/shell.ts` — builds the sidebar, owns active-section state, shows/
  hides panels on nav click. No framework; plain DOM.
- `src/control/sections/appearance.ts` — theme buttons, preview, customize panel
  (moved verbatim from today's `control.ts`).
- `src/control/sections/startup-links.ts` — the Windows deep-link buttons.
- `src/control/sections/startup-manager.ts` — the Startup Manager list (moved
  verbatim).
- `src/control/sections/behavior.ts` — the new Behavior panel (§C).

`control.ts` becomes a small entry point that wires the shell + sections and
keeps the existing onboarding bootstrap. Shared helpers (the `invoke` import,
small DOM utilities) live in a `control/util.ts` if needed. **No behavior change
to moved code** — this is a structural refactor; the manager/appearance logic is
relocated, not rewritten.

### Section switching

The shell renders all section panels into the content pane and toggles a single
`.active` panel (others `hidden`). Active nav item gets an `.active` class.
Section identity is a simple string union (`"appearance" | "startup" |
"manager" | "behavior"`); the default section on open is **Appearance**.

---

## B. Control Center look & layout

Adopt a **sidebar-navigation** layout (the Vowen reference the user shared):

```
┌──────────────────────────────────────────────────┐
│ ◧ Startup Loading Bar                        — ✕  │
│┌───────────────┬────────────────────────────────┐│
││ ⌂ Appearance  │  Appearance                     ││
││ ▣ Startup     │  Theme: ◉ Glass ○ Minimal …     ││
││ ☰ Manager     │  [ Preview ]  [ Customize ]     ││
││ ⚙ Behavior    │                                 ││
││               │  (selected section's panel)     ││
││ ───────────   │                                 ││
││ ⓘ About       │                                 ││
│└───────────────┴────────────────────────────────┘│
└──────────────────────────────────────────────────┘
```

- **Left sidebar:** icon + label nav items — Appearance, Startup, Startup
  Manager, Behavior — with the active item highlighted. A bottom-pinned **ⓘ
  About** item (app name + version + a one-line description) sits apart from the
  nav, mirroring Vowen's pinned Settings/Help.
- **Content pane:** scrolls independently; shows the active section.
- **Dark rounded aesthetic:** introduce a small CSS-variable palette and reuse it
  everywhere:
  - `--cc-bg` (window), `--cc-panel` (content pane), `--cc-card`, `--cc-border`,
    `--cc-text`, `--cc-muted`, `--cc-accent`, `--cc-accent-weak` (active/hover).
  - Rounded cards (~12px), soft 1px borders, subtle hover states on nav items
    and buttons. The existing `--cc-*` variables already in `control.css` are
    extended/renamed into this set (kept back-compatible where the manager/
    appearance markup references them).
- **Icons:** inline SVG (lucide-style paths), no icon font / no npm dependency.
  A tiny `icon(name)` helper returns an `<svg>` for the handful of names used
  (home/appearance, startup, list, settings, info).

The overlay/loading-bar theming is **unaffected** — this is Control-Center
chrome only, separate from the theme contract that styles the bar.

---

## C. Behavior section (functional half)

One panel, all behavior in one place. Controls top-to-bottom:

1. **Loading bar enabled** (master toggle). When off, the overlay does not show
   at startup and the readiness monitor does not run; the resident tray + Control
   Center still work. See the enable-gate in §D.
2. **Run at login** (toggle) — drives `run_at_login` (already honored).
3. **After the loading bar** (radio: *Show this dashboard* / *Stay in the tray*)
   — `post_boot`, now editable post-onboarding.
4. **When you click ✕** (radio: *Minimize to tray* / *Close the app*) —
   `close_action`, now editable post-onboarding.
5. **Confirmation linger** (slider or number, seconds) — `confirmation_linger_secs`.
6. **Compression mode** (dropdown) — see below; honored by the renderer (§D).
7. **Placement** (anchor + offset + bounds) — see below; honored by positioning
   (§D).

### Compression mode (3 variants)

Governs how segment **names** behave once the bar is crowded (segments narrow as
app count rises toward the ⅓-monitor-width cap). The mode never changes the
bar/segment *widths* (that stays driven by `computeLayout`); it changes which
segments render their **name** vs. icon-only.

- **`current-keeps-name`** (default) — as segments narrow, names truncate then
  hide (icon-only), **except** the actively-loading ("current") segment, which
  always shows its name. (Today's intended Phase-1 behavior, now actually
  enforced.)
- **`truncate-then-hide-all`** — names truncate then hide for **all** segments
  including the current one.
- **`always-icon-only`** — past the width cap, **all** segments are icon-only
  (no names) regardless of available width.

Implementation: a pure function `nameVisibility(mode, { segmentWidth, isCurrent })
→ "full" | "truncate" | "hidden"` (or equivalent) that the renderer consults per
segment when painting. Truncation is CSS ellipsis; "hidden" sets the name
element `display:none`. The `.compressed` width threshold logic stays; the mode
layers name-visibility on top.

### Placement (anchor + offset + bounds)

- **Anchor:** *Top* (default) / *Bottom*.
- **Offset:** a slider — the gap (px) between the anchored edge and the bar
  (replaces today's hardcoded ~50px; default 50).
- **Bounds:** *Work area* (default) / *Full monitor*, with an **ⓘ** hover:
  *"Work area keeps the bar clear of the taskbar; full monitor uses the entire
  screen edge (useful if your taskbar auto-hides)."*
  - **Work area** = the monitor minus the taskbar/appbars (Windows' work area),
    so **Bottom** automatically sits above the taskbar at any taskbar size/DPI/
    position, and a top taskbar is respected too.
  - **Full monitor** = the raw monitor rectangle (reclaims the taskbar strip when
    it auto-hides).

Implementation: a pure helper computes the overlay window rect and the bar's
within-window alignment from `{ monitor, work_area, anchor, offset_px, bounds }`.
The window still spans the full chosen-bounds **width**; the difference is which
**edge** (top/bottom of work-area or monitor) it pins to, and the bar aligns to
that edge with the offset. The renderer/CSS receives the anchor + offset (e.g.
as CSS custom properties) so the bar sits the right distance from the right edge.

> **Work-area source:** prefer Tauri v2's monitor work-area accessor if exposed;
> otherwise a contained Win32 call (`GetMonitorInfo` / `SPI_GETWORKAREA`). This
> is the one external unknown; the plan resolves it first and the positioning
> helper takes work-area as an input either way (so it's unit-testable without
> Windows).

---

## D. Config + backend changes

### Config (`config.rs`)

Add three fields (struct-level `#[serde(default)]` already present; init in
`impl Default`; old configs must still load):

- `bar_anchor: String` — `"top"` (default) | `"bottom"`.
- `bar_offset_px: u32` — default `50`.
- `bar_bounds: String` — `"work-area"` (default) | `"full-monitor"`.

Existing fields unchanged in shape; `enabled` and `compression_mode` become
**honored** (below). Validation is lenient: unknown enum strings fall back to the
default (matching the theme-id fallback pattern), so a hand-edited config never
breaks the bar.

### Enable gate (boot path)

In the overlay boot path (`lib.rs` setup), read `Config` synchronously **before**
showing the overlay. If `enabled == false`: skip `position_and_show_overlay` and
skip spawning the readiness-monitor thread. The singleton/tray-show waiter thread
still runs, so the app remains resident and the Control Center is reachable. The
extra read is one small TOML file — negligible against the existing
`enumerate_candidates` + scheduled-task COM scan that already run off-thread.

### Positioning (`commands.rs`)

`position_and_show_overlay` gains a pure helper, e.g.:

```
fn overlay_rect(monitor_pos, monitor_size, work_area_pos, work_area_size,
                anchor: Anchor, offset_px, bounds: Bounds)
    -> (PhysicalPosition, PhysicalSize)
```

and the bar's edge alignment + offset are passed to the frontend (CSS custom
properties on the overlay root, e.g. `--bar-anchor`, `--bar-offset`). Unit-tested
with fixed inputs (no real monitor needed).

### Compression (renderer)

`BarRenderer` already receives `compression_mode` in its `Config` interface but
ignores it. Thread it into `paint()` via the pure `nameVisibility` helper (§C).

### Persistence command

One new command rather than ~7 setters:

```
#[tauri::command]
fn set_behavior_settings(settings: BehaviorSettings) -> Result<(), String>
```

`BehaviorSettings` carries the behavior + placement subset (`enabled`,
`run_at_login`, `confirmation_linger_secs`, `compression_mode`, `post_boot`,
`close_action`, `bar_anchor`, `bar_offset_px`, `bar_bounds`). It loads `Config`,
overwrites those fields, and saves — leaving theme/overrides/manager fields
untouched. The Behavior panel reads current values from `get_config` and writes
the whole subset on change (or via an explicit Save — decided in the plan; live
preview for placement/compression updates the preview overlay immediately).

---

## E. Components & isolation

- **`shell.ts`** — owns nav + section visibility. Input: section modules' mount
  points. No knowledge of section internals.
- **section modules** — each exposes a `mount(container)` (and, where relevant,
  a `refresh()`); independently understandable and testable.
- **`nameVisibility` (TS)** — pure; compression decision. Tested in isolation.
- **`overlay_rect` (Rust)** — pure; window placement math. Tested in isolation.
- **`set_behavior_settings` (Rust)** — single persistence seam; touches only the
  behavior subset.
- **enable gate** — one decision at boot; isolated from the monitor/tray logic.

---

## F. Testing strategy

- **Rust**
  - Config round-trips with the three new fields; a pre-existing config (no new
    fields) still loads to defaults.
  - `overlay_rect`: top vs bottom anchor, work-area vs full-monitor bounds, and
    offset all produce the expected pinned edge + position; bottom+work-area
    clears a simulated taskbar (work-area shorter than monitor).
  - Enum fallback: unknown `bar_anchor`/`bar_bounds`/`compression_mode` resolve to
    defaults.
  - Enable-gate decision (pure): `enabled=false` ⇒ "don't show / don't monitor".
- **TS**
  - `nameVisibility` for all three modes across narrow/wide widths and
    current/non-current segments.
  - Shell section switching: clicking a nav item activates exactly one panel.
  - Behavior form: `get_config` → controls reflect values; changing a control
    sends the right `set_behavior_settings` payload (round-trip).
  - Regression: existing engine/order/layout/params tests stay green.
- **Manual (release build, `--control`)**
  - Sidebar nav switches sections; dark rounded look renders; icons show.
  - Toggle **Loading bar enabled** off → next boot shows no bar (tray still up);
    on → bar returns.
  - Change **placement** to Bottom + Work area → preview/login bar sits above the
    taskbar; Full monitor → uses the screen edge.
  - Each **compression mode** changes name visibility on a crowded bar (use the
    live preview / a machine with many startup apps).
  - **post_boot / close_action** edited here take effect (dashboard vs tray;
    minimize vs exit).

---

## G. Out of scope (explicit)

- Theme **gallery** with thumbnails/mini-previews (buttons stay this round).
- **Retro pixel** theme.
- Horizontal placement nudge / free-drag positioning (anchor + vertical offset
  only).
- Per-monitor placement / multi-monitor selection (still primary monitor).
- Any Phase 3 work (plugins, sharing, sandbox).

---

## Done =

The user opens the Control Center, sees a sidebar-navigated, dark, rounded
window, switches to **Behavior**, and: turns the loading bar on/off (and it's
honored next boot), sets it to anchor at the bottom above the taskbar, picks a
compression mode that visibly changes how names collapse on a crowded bar, and
adjusts run-at-login / linger / post-boot / close-action — all persisted, with
placement and compression reflected in the live preview.
