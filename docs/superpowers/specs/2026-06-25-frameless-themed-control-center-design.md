# Frameless Themed Control Center — Design

**Date:** 2026-06-25
**Status:** Designed; ready for implementation plan
**Parent:** `2026-06-17-startup-loading-bar-overview.md` (extends the theming vision to the app chrome), follows `2026-06-25-phase-2b-behavior-and-control-center-design.md`

---

## Goal

Make the Control Center feel like one seamless, themed panel — Vowen-style — by
(1) replacing the native Windows title bar with our own frameless chrome (a
draggable top strip + floating minimize/maximize/close), and (2) having the whole
window **react to the active theme**: picking Synthwave reskins the Control
Center, not just the loading bar.

This extends the project's North Star ("the loading bar is a theming canvas;
stay for the customization") from the bar to the entire app surface. Going
frameless is the keystone: while the OS draws the title bar, the window can never
be fully themed — frameless makes the whole window CSS-driven.

---

## Background (current state)

- The **loading-bar overlay** window is already frameless/transparent
  (`decorations: false` in `tauri.conf.json`) and themed via the theme contract
  (`--bar-*`/`--seg-*`/`--fill-*` params). **Unchanged by this work.**
- The **Control Center** window is built in `src-tauri/src/control.rs`
  `create_dashboard` with the **native** decorations (no `.decorations(false)`),
  so Windows draws its title bar in OS chrome that clashes with the dark content.
- The Control Center is styled by a **separate** `--cc-*` palette in
  `src/control/control.css`, deliberately kept apart from the bar theme contract
  during Phase 2B. Variables in use: `--cc-bg`, `--cc-surface`, `--cc-text`,
  `--cc-muted`, `--cc-accent`, `--cc-border`.
- `ThemeManifest` = `{ id, name, params: ThemeParam[] }` (`src/themes/types.ts`);
  built-ins: `glass`, `minimal`, `synthwave`.
- The Control Center close path: `create_dashboard` registers an
  `on_window_event` `CloseRequested` handler that `prevent_close()`s and calls
  `handle_close_request` (onboarding-on-first-close, else minimize-to-tray/exit
  per `Config.close_action`). This MUST keep working through the new close button.

---

## Scope

**In:** the Control Center window only — frameless chrome + theme-reactive
`--cc-*` palette.

**Out (explicit):**
- Custom window **shapes** / non-rectangular silhouettes (a deliberate later
  "wow" pass; needs transparent-window hit-testing).
- Theming any window other than the Control Center (the overlay already themes).
- Per-theme title-bar **layout** changes (layout is fixed; only colors change).
- Theme **gallery** / Retro pixel theme (still later 2B/3 work).
- Any `Config` schema change (chrome lives in theme manifests, keyed off the
  existing `Config.theme`).

---

## A. Frameless window mechanics

### A1. Window creation (`control.rs`)

`create_dashboard` gains `.decorations(false)`. Keep `.resizable(true)`,
`.inner_size(900.0, 600.0)`, and `.title("Startup Loading Bar")` (the title still
feeds the taskbar / Alt-Tab even though no title bar shows it). The existing
`CloseRequested` handler stays exactly as is.

**Rounded corners (Win11):** a frameless window can lose the OS's rounded
corners. Restore them with a single `DwmSetWindowAttribute(hwnd,
DWMWA_WINDOW_CORNER_PREFERENCE=33, &DWMWCP_ROUND=2, 4)` call on the window's HWND
after build. Implemented as a tiny `extern "system"` binding to `dwmapi.dll`
(`#[link(name = "dwmapi")]`) — **no new crate dependency**. The HWND comes from
`window.hwnd()`. Best-effort: any error is ignored (the window still works,
just square). Gated to Windows (the whole app is Windows-only).

### A2. Draggable top strip

A full-width top region (≈40px tall) carries `data-tauri-drag-region`. Tauri
turns it into the OS move-drag handle and supports double-click-to-maximize on
it natively. The sidebar brand ("Startup Loading Bar") sits within the top-left
of this strip as the app identity — there is **no separate title-bar row**;
the strip is visually continuous with the window (the seamless look).

### A3. Floating window controls

A top-right cluster of three buttons (minimize · maximize/restore · close),
absolutely positioned over the top strip, NOT inside the drag region (so clicks
hit the buttons, not the drag). Wired via `@tauri-apps/api/window`:

- minimize → `getCurrentWindow().minimize()`
- maximize/restore → `getCurrentWindow().toggleMaximize()`
- close → `getCurrentWindow().close()` — this fires `CloseRequested`, which the
  existing Rust handler intercepts (`prevent_close` + `handle_close_request`), so
  the button honors the user's minimize-to-tray / exit Behavior setting. **It
  must not call any Rust "force quit" path.**

The maximize button's glyph reflects state: subscribe to the window's resize/
maximize change (`getCurrentWindow().onResized(...)` + `isMaximized()`) and swap
the icon between "maximize" and "restore".

### A4. Resize grips

`decorations: false` removes native resize borders. Add eight invisible grip
elements around the window edges/corners (N, S, E, W, NE, NW, SE, SW), each ~6px,
fixed-positioned, above content but below the controls, that on `mousedown` call
`getCurrentWindow().startResizeDragging(direction)` with the matching
`ResizeDirection`. This is the standard Tauri-v2 frameless-resize pattern.
**This is the one real technical risk** (cursor regions + correct directions);
it gets its own task and manual verification.

---

## B. Theme-reactive chrome

### B1. Manifest extension (`src/themes/types.ts`)

Add an optional `chrome` to `ThemeManifest`:

```ts
export interface ChromePalette {
  bg: string;       // window background        → --cc-bg
  surface: string;  // cards / raised panels     → --cc-surface
  border: string;   // hairline borders          → --cc-border
  text: string;     // primary text              → --cc-text
  muted: string;    // secondary text            → --cc-muted
  accent: string;   // active nav / highlights   → --cc-accent
}

export interface ThemeManifest {
  id: string;
  name: string;
  params: ThemeParam[];
  chrome?: ChromePalette; // optional → falls back to built-in defaults
}
```

Optional keeps old/shared themes (Phase 3) loading without a chrome block.

### B2. Per-theme palettes (hand-authored)

Each built-in theme gains a `chrome` block, authored for **settings-UI contrast
and readability** (not just brand vibes — text on bg must stay legible):

- **Glass** — cool frosted-dark, ≈ the current `--cc-*` defaults (so Glass, the
  default theme, looks essentially unchanged).
- **Synthwave** — neon purple-dark bg/surface, magenta/cyan accent, light text.
- **Minimal** — flat neutral dark (or light-leaning neutral), single restrained
  accent.

Exact hex values are finalized in implementation and eyeballed during the manual
pass; the contract is the six-key palette above.

### B3. `applyChrome` (`src/control/chrome.ts`)

```ts
export function applyChrome(themeId: string): void
```

Looks up the theme via the registry (`getTheme`, which already falls back to the
default theme for an unknown id), reads its `chrome` (or a built-in default
constant when absent), and writes the six values to the corresponding `--cc-*`
custom properties on `document.documentElement`. Pure side effect on `:root`;
unit-testable by asserting the resulting inline custom properties.

The built-in default constant equals today's hardcoded `control.css` `:root`
values, so behavior is identical before any theme defines `chrome` and for themes
that omit it.

### B4. Live application

- On Control Center load: `applyChrome(cfg.theme)` (using the `theme` already
  fetched from `get_config`).
- On theme change: call `applyChrome(id)` inside the Appearance section's
  `selectTheme(id)`, alongside the existing `set_theme` + preview — so the whole
  window reskins the instant a theme button is clicked.

`control.css` keeps its `:root` defaults (as the fallback) and otherwise needs no
change — it already consumes `--cc-*`. The title bar + floating controls + resize
grips are styled with the same `--cc-*` variables so they theme along with
everything else.

---

## C. Components & isolation

- **`control.rs` `create_dashboard`** — frameless flag + optional DWM rounded
  corners. The close/onboarding/tray behavior is unchanged.
- **DWM corner helper (`control.rs`)** — one tiny `unsafe` FFI; best-effort;
  isolated.
- **`src/control/chrome.ts`** — `applyChrome(themeId)`; one job; pure side effect
  on `:root`; testable.
- **`src/control/titlebar.ts`** — builds the floating controls + resize grips and
  wires the window API; isolated from section logic; mounted by the entry.
- **theme manifests** — declarative `chrome` block; no logic.
- **Appearance section** — one added `applyChrome(id)` call in `selectTheme`.

---

## D. Testing strategy

- **TS unit**
  - `applyChrome` sets the six `--cc-*` properties from a theme's `chrome`.
  - `applyChrome` falls back to the built-in defaults for a theme with no
    `chrome` and for an unknown theme id.
  - Each built-in manifest (`glass`/`minimal`/`synthwave`) exposes a valid
    six-key `chrome` palette.
  - Existing theme/registry/shell tests stay green.
- **Manual (release build, `--control`)**
  - Window is frameless: no native title bar; the top strip drags the window;
    double-click maximizes; Win11 rounded corners present.
  - Floating minimize / maximize-restore (glyph toggles) / close work; **close
    still minimizes to tray or exits per the Behavior setting** (not a hard
    quit); first-close-before-onboarding still triggers the onboarding dialog.
  - Resize works from all four edges and four corners with correct cursors.
  - Swapping theme in Appearance reskins the **entire** window live — background,
    cards, nav, the top strip, and the window-control buttons — and Glass /
    Synthwave / Minimal each look intentional and readable.

---

## E. Risks & mitigations

- **Frameless resize (primary risk):** the 8-grip + `startResizeDragging`
  approach is well-trodden but easy to get subtly wrong (directions, cursor
  regions, overlap with the drag strip/controls). Mitigation: its own task +
  explicit manual edge/corner verification.
- **Close-button regression:** routing the custom ✕ through `.close()` →
  `CloseRequested` preserves tray/onboarding behavior; the manual pass explicitly
  re-checks first-close onboarding and minimize-to-tray.
- **DWM FFI:** best-effort and Windows-only; failure only means square corners,
  never a broken window.
- **Contrast regressions per theme:** chrome palettes authored and eyeballed for
  readability; Glass mirrors today's values so the default is safe.

---

## Done =

The user opens the Control Center to a seamless, frameless dark window with our
own floating window buttons, drags and resizes it like a native window, closes it
to the tray as before — and switching themes in Appearance reskins the whole
window (title strip, buttons, cards, nav) to match, so Synthwave makes the entire
app glow neon, not just the bar.
