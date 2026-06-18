# Phase 2 — Theming Engine (Multiple Themes + Customization + Settings UI)

**Date:** 2026-06-17
**Status:** Designed, not started (build after Phase 1)
**Parent:** `2026-06-17-startup-loading-bar-overview.md`

---

## Goal

Turn the single flagship theme into a real **theming engine**: several built-in
themes the user can switch between, **per-theme customization** (colors and other
sensible tweaks), the behavior options surfaced as settings, and a proper
**settings UI**. This is where "themes are the main feature" becomes true.

Theme expressiveness target: **Level 1 (skins) + Level 2 (per-theme
animations).** Full restructuring / plugins is Phase 3.

---

## In scope

- A formal **theme contract** (manifest + render bundle) — see §3.
- **Multiple built-in themes** (e.g., Glass, Synthwave, Minimal, Retro pixel).
- **Per-theme customization** driven by each theme's declared params (colors,
  toggles, intensity sliders, etc.).
- **Settings UI** (in-app window): pick theme, live-preview, edit that theme's
  params, set global behavior options.
- **Behavior options** exposed: compression mode (the three variants), placement
  offset, confirmation linger, enable/disable, run-at-login toggle.
- Live preview that plays a simulated loading cycle so users see changes without
  rebooting.

## Out of scope (Phase 3)

- Plugin / full-template themes that restructure layout (radial, particles, etc.).
- Importing/exporting/sharing themes.

---

## 3. Theme contract

Each theme is a self-contained bundle (the structure introduced in Phase 1, now
formalized and consumed dynamically):

- **`manifest`** declares:
  - identity (id, name, author, version)
  - **customizable params** with type + default + UI hint, e.g.
    - `color` (color picker): accent, fill-start, fill-end, text, background
    - `enum` (dropdown): e.g. shimmer style
    - `bool` (toggle): glow on/off
    - `range` (slider): animation speed, glow intensity
  - declared animation hooks it implements (fill, app-complete, all-done).
- **render bundle:** the HTML/CSS/JS that draws the bar from Monitor state +
  resolved param values.

Param values are applied as CSS custom properties / config injected into the
theme, so the same theme renders differently per user config.

> **Forward-compat note:** keep the manifest schema versioned and liberal so
> Phase 3's richer (full-template) themes are a superset, not a breaking change.

---

## 4. Settings & customization UX

- A settings window (separate from the overlay) with:
  - **Theme gallery** — thumbnails/live mini-previews; click to select.
  - **Customize panel** — auto-generated controls from the selected theme's
    manifest params (color pickers, toggles, sliders, dropdowns).
  - **Behavior section** — global options (compression mode, placement offset,
    confirmation linger, run-at-login, enable/disable).
  - **Live preview** — a looping simulated startup so changes are visible
    immediately.
- Config schema (from Phase 1) extends to store: selected theme + a per-theme
  param map (`{ themeId: { param: value } }`) + global behavior options.

---

## 5. Built-in themes (initial set)

Seed with the four explored during brainstorming, each with a meaningful param
set:

- **Glass** (flagship, premium) — accent/fill colors, glow intensity, shimmer
  on/off.
- **Synthwave** (neon) — neon hue pair, scanline density, glow intensity.
- **Minimal** (flat) — light/dark, single accent, corner radius.
- **Retro pixel** — palette, pixel scale, chunky vs smooth fill.

---

## 6. Architecture changes from Phase 1

- Frontend gains a **theme loader** that selects + loads a bundle at runtime and
  injects resolved params (Phase 1 hard-codes Glass).
- New **Settings window** (second Tauri window) and the IPC to read/write config
  and trigger live preview.
- Config layer extended for the per-theme param map; migration from the Phase 1
  config file.
- Detector/Monitor (the Rust core) are **unchanged** — this phase is almost
  entirely frontend + config + UI. Good isolation.

---

## 7. Testing strategy

- **Theme contract:** validate each built-in manifest against the schema;
  unit-test param resolution → CSS variable injection.
- **Theme loader:** load each theme, feed a scripted event sequence, assert it
  renders without error and respects param overrides.
- **Settings UI:** test config read/write round-trips; control changes update
  config; live preview reflects changes.
- **Regression:** the Phase 1 event/render tests run against every built-in theme,
  not just Glass.
- **Manual:** switch themes, tweak each param, confirm live preview + real login
  reflect choices.

---

## 8. Phase 2 done =

The user opens a settings window, browses a gallery of distinct themes, picks one,
recolors and tweaks it with live preview, sets behavior options, and that styled
bar shows on next login. Themes feel like *the* feature.
