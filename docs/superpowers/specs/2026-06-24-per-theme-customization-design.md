# Phase 2B — Per-Theme Customization (Design)

**Date:** 2026-06-24
**Status:** Designed, not started
**Author:** sagerobot + Claude
**Parent:** `2026-06-17-startup-loading-bar-phase-2-design.md` (this is the customization slice of Phase 2B)

---

## Goal

From the Control Center, edit the **active theme's** parameters — all of them
(colors, backdrop blur, corner radius, shimmer) — and watch a **live overlay**
update in real time as you drag. Save the tweaks **per theme** so they persist and
show at the next real boot.

This is the "themes are the headline feature" payoff. It builds directly on the
Phase 2A contract: `resolveParams(manifest, overrides)` and
`applyTheme(id, overrides)` already accept a `paramKey → value` override map; the
manifest params already carry `key`/`label`/`type`/`cssVar`/`default`. The work is
the override **source** (a UI) plus persistence and a live-preview channel.

## The core need

"Let me recolor and tweak a theme and see it on the real bar as I go, then keep my
changes."

---

## Non-goals (this slice)

- Sharing / import / export of customizations (Phase 3).
- L2 per-theme animations or structural effects (e.g. synthwave scanlines).
- Preset palettes / randomize.
- Editing the built-in defaults themselves (we store *overrides*, never mutate a
  manifest).

---

## Architecture

Five units with clear boundaries. The renderer, the theme contract, and the
overlay window are reused unchanged in spirit; the new pieces are the param
metadata, the color util, the customize panel, the live overlay mode, and the
persistence.

### 1. Manifest range metadata (`src/themes/types.ts` + manifests)

Extend `ThemeParam` with optional UI-range fields used by `length`/`number`
controls (colors ignore them):

```ts
export interface ThemeParam {
  key: string;
  label: string;
  type: "color" | "length" | "number";
  cssVar: string;
  default: string;
  min?: number;   // length/number controls
  max?: number;
  step?: number;
  unit?: string;  // e.g. "px", appended to the stored value for length params
}
```

Add ranges to the three non-color params, identical across all manifests
(glass/minimal/synthwave) since they're the same params:
- `bar-radius` (length): `min 0, max 24, step 1, unit "px"`
- `bar-blur` (length): `min 0, max 20, step 1, unit "px"`
- `shimmer-opacity` (number): `min 0, max 1, step 1` (rendered as a toggle)

### 2. Color util (`src/themes/color.ts`, pure + unit-tested)

Native `<input type="color">` is hex-only (no alpha), but several defaults are
`rgba()` (bar background, border, glow) whose translucency matters. So a color
control is a **swatch + alpha slider**, backed by:

- `parseColor(css: string): { hex: string; alpha: number }` — accepts `#rgb`,
  `#rrggbb`, and `rgba(r,g,b,a)`; returns `#rrggbb` + alpha in `[0,1]`.
- `formatColor(hex: string, alpha: number): string` — returns `#rrggbb` when
  alpha is 1, else `rgba(r,g,b,a)`.

These are pure and the unit-test target (round-trips, shorthand expansion, alpha
edge cases). Unknown/garbled input falls back to a safe default (`#000000`,
alpha 1) rather than throwing.

### 3. Customize panel (`control.html` + `src/control/control.ts` + `control.css`)

Below the theme buttons, a **"Customize *<ActiveTheme>*"** section, revealed by a
Customize button. It auto-generates one control per `getTheme(activeTheme).params`:

- `color` → swatch (`<input type="color">`) + alpha slider; emits
  `formatColor(hex, alpha)`.
- `length` → range slider (`min/max/step`) with a live unit label (`8px`); emits
  `value + unit`.
- `number` with `max === 1` (shimmer) → checkbox; emits `"1"` / `"0"`.

Controls initialize from the **saved overrides** for that theme (falling back to
each param's default). Buttons: **Save**, **Reset to defaults**, **Close**.

Opening Customize opens the live overlay; Close closes it. Switching the active
theme (theme buttons) rebuilds the panel and live overlay for the new theme.

### 4. Live preview overlay mode (`src/main.ts` + `src/demo/preview.ts` sibling)

A new overlay mode `index.html?preview=live` — a third branch in `main()`
alongside boot and `?demo=1`:

- Paints a **representative static bar**: most segments `done` (fill + done-text +
  a steady completion glow), one `current` (current-text + shimmer), one `pending`
  (seg-text + bar bg/border/blur/radius) — so every param is visible at once. Uses
  the real startup apps (or the canned set), like demo mode.
- A steady glow is shown (a `preview-glow` class applying `box-shadow` from
  `--glow`) so the glow param is visible without waiting for completion.
- `listen`s for a `preview-params` event and re-runs
  `applyTheme(theme, overrides)` on each. Stays open until closed (does **not**
  self-close; never calls `finish_overlay`).

The live driver lives in a small module (e.g. `src/demo/live.ts`) so `main.ts`
stays thin.

### 5. Live channel + persistence (Rust commands)

- `open_live_preview()` — builds the overlay window off the main thread (reusing
  the `position_and_show_overlay` helper) with `?preview=live`. If an `"overlay"`
  window already exists (e.g. a leftover demo preview, which uses the same label
  but a different URL), navigate it to the live URL (`win.eval` setting
  `location.href` to `index.html?preview=live`) rather than a plain reload, so the
  window is guaranteed to be in live mode; otherwise build it fresh.
- `close_live_preview()` — closes the `"overlay"` window if present.
- `set_theme_overrides(theme: String, overrides: HashMap<String,String>)` —
  persists into `Config.theme_overrides[theme]` (replacing that theme's map; an
  empty map clears it). Returns `Result<(), String>`.
- Live streaming uses app events, not a command: `control.ts` debounces and
  `emit("preview-params", { theme, overrides })` (`@tauri-apps/api/event`); the
  live overlay `listen`s. (The `"overlay"` capability already has `core:default`,
  which covers event listen/emit.)

`Config` gains:

```rust
#[serde(default)]
pub theme_overrides: std::collections::HashMap<String, std::collections::HashMap<String, String>>,
```

`#[serde(default)]` on the struct already makes a missing field load as an empty
map, so old configs are forward-compatible.

### Data flow

```
Select theme (buttons) ─▶ activeTheme; rebuild Customize panel from manifest+saved overrides
Click Customize ─▶ invoke(open_live_preview) ─▶ overlay (?preview=live) paints representative bar
Drag a control ─▶ update draft ─▶ (debounced) emit("preview-params",{theme,overrides})
                                          └▶ live overlay applyTheme(theme, overrides)  [instant]
Click Save  ─▶ invoke(set_theme_overrides, {theme, overrides})  ─▶ persisted
Click Reset ─▶ draft = {} ─▶ emit defaults + (on Save) clear that theme's overrides
Click Close ─▶ invoke(close_live_preview)
Boot / demo / theme-select preview ─▶ applyTheme(cfg.theme, cfg.theme_overrides[cfg.theme] ?? {})
```

So saved customizations show at real boot, in the demo preview, and in the live
overlay.

---

## Error handling

- Malformed saved override values are harmless: `resolveParams` passes them
  straight to `setProperty`, and an invalid CSS value is ignored by the browser
  (the `var()` fallback / prior value holds). `parseColor` never throws.
- `open_live_preview` build/position failures are logged and swallowed
  (best-effort, like the other overlay paths).
- A missing/old config loads with an empty `theme_overrides` (serde default).
- `emit`/`listen`/`invoke` failures are caught and logged; they must not wedge the
  panel.
- Reset clears only the active theme's overrides; other themes are untouched.

---

## Testing strategy

- **Unit (TS):** `color.ts` `parseColor`/`formatColor` round-trips and edges
  (`#063` shorthand, `rgba(...)` with/without spaces, alpha `0`/`1`/fractional,
  garbage → safe default). `resolveParams` override merging is already covered.
- **Unit (Rust):** `Config` round-trips with a populated `theme_overrides`; an old
  config (no `theme_overrides`) loads with an empty map.
- **Integration / manual:** open Customize → drag a color + alpha, a slider, the
  shimmer toggle → the live bar tracks each change → Save → re-select the theme and
  reboot show the saved look → Reset restores defaults. Switching themes mid-edit
  rebuilds the panel + live bar. The boot path (no flag) and demo (`?demo=1`)
  remain unchanged.

---

## Done =

The user picks a theme, clicks Customize, recolors it and tweaks blur/radius/shimmer
while a live bar at the top of the screen updates instantly, hits Save, and that
exact look appears on the real loading bar at the next startup — themes finally feel
like *the* feature.
