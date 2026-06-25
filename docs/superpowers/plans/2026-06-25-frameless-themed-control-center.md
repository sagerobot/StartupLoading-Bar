# Frameless Themed Control Center Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the Control Center a seamless frameless window with its own floating min/maximize/close controls, and have the whole window re-skin to the active theme.

**Architecture:** Theming first (extend each theme manifest with a 6-key `chrome` palette and apply it to the existing `--cc-*` CSS variables, live on theme swap), then frameless mechanics (drop native decorations + Win11 rounded corners via a tiny dwmapi FFI; a draggable top strip + floating window controls routed through the existing close handler; 8 resize grips driving Tauri's `startResizeDragging`). Scoped to the Control Center window only — the loading-bar overlay is already frameless/themed and is untouched.

**Tech Stack:** Tauri v2.11.3 (Rust + WebView2), `@tauri-apps/api/window` (`getCurrentWindow`), vanilla TypeScript + Vite, Vitest (happy-dom env for DOM tests) + `cargo test`.

## Global Constraints

- **No new dependencies** (Rust or npm). The DWM call is a `#[link(name = "dwmapi")]` `extern "system"` binding (crate edition is 2021, so `extern "system" { … }` — NOT `unsafe extern`); the HWND comes from `win.hwnd()` and is used via `hwnd.0 as *mut core::ffi::c_void` WITHOUT naming/importing the `windows` crate's `HWND` type.
- **Scope is the Control Center window only.** Do not touch the overlay window, `tauri.conf.json` window config, or the bar theme contract (`--bar-*`/`--seg-*`/`--fill-*`).
- **The close button must route through the existing close path.** `getCurrentWindow().close()` fires `CloseRequested`, which `create_dashboard`'s existing `on_window_event` handler intercepts (`prevent_close` + `handle_close_request` → onboarding / minimize-to-tray / exit per `Config.close_action`). Never add a force-quit path.
- **`chrome` is optional on `ThemeManifest`** (forward-compatible with Phase 3 shared themes); a theme without it falls back to `DEFAULT_CHROME` (which equals today's `control.css` `:root` values, so the default Glass look is unchanged).
- **No `Config` schema change** — chrome lives in theme manifests, keyed off the existing `Config.theme`.
- DWM rounded corners are best-effort and Windows-gated (`#[cfg(windows)]`); failure only means square corners, never a broken window.
- Rust build/tests: `cargo build --manifest-path "src-tauri/Cargo.toml"` / `cargo test --manifest-path "src-tauri/Cargo.toml" --lib`. TS: `npm run build` / `npm test`.
- Release / final check: `npm run tauri build` — **kill any running resident instance first** (`taskkill /F /IM startup-loading-bar.exe`); it locks the exe. Don't pipe the build through `tail`. If `src-tauri/Cargo.toml` shows modified after a build (CRLF artifact), `git checkout -- src-tauri/Cargo.toml`; never stage it.

---

### Task 1: Theme chrome contract + per-theme palettes

**Files:**
- Modify: `src/themes/types.ts` (`ChromePalette` + `chrome?` on `ThemeManifest`)
- Modify: `src/themes/glass.ts`, `src/themes/minimal.ts`, `src/themes/synthwave.ts` (add `chrome`)
- Create: `src/themes/chrome.test.ts` (each built-in has a valid chrome)

**Interfaces:**
- Produces: `interface ChromePalette { bg, surface, border, text, muted, accent: string }`; `ThemeManifest.chrome?: ChromePalette`.

- [ ] **Step 1: Add the types (`types.ts`)**

After the `ThemeParam` interface, add `ChromePalette`, and add `chrome?` to `ThemeManifest`:

```ts
/** Window-chrome colors for the Control Center (the app shell), distinct from
 *  the bar's params. Optional on a theme → falls back to DEFAULT_CHROME. Maps to
 *  the --cc-* CSS variables the Control Center already consumes. */
export interface ChromePalette {
  bg: string;       // window background        → --cc-bg
  surface: string;  // cards / raised panels    → --cc-surface
  border: string;   // hairline borders         → --cc-border
  text: string;     // primary text             → --cc-text
  muted: string;    // secondary text           → --cc-muted
  accent: string;   // active nav / highlights  → --cc-accent
}
```

In `ThemeManifest`, add after `params: ThemeParam[];`:

```ts
  chrome?: ChromePalette; // optional Control-Center palette; absent → DEFAULT_CHROME
```

- [ ] **Step 2: Add `chrome` to Glass (`glass.ts`)**

Glass is the default theme; its chrome equals today's `control.css` `:root` so the default look is unchanged. Add a `chrome` field to the exported manifest object (after `params: [...]`):

```ts
  chrome: {
    bg: "#14181f",
    surface: "#1c222c",
    border: "rgba(255, 255, 255, 0.1)",
    text: "#e6ebf2",
    muted: "#9aa6b6",
    accent: "#18c98b",
  },
```

- [ ] **Step 3: Add `chrome` to Synthwave (`synthwave.ts`)**

Deep neon-purple shell with a magenta accent. Add after `params: [...]`:

```ts
  chrome: {
    bg: "#1a1030",
    surface: "#251745",
    border: "rgba(255, 120, 243, 0.18)",
    text: "#f4ebff",
    muted: "#b0a0d0",
    accent: "#ff4fd8",
  },
```

- [ ] **Step 4: Add `chrome` to Minimal (`minimal.ts`)**

Flat neutral-dark shell, one restrained accent. Add after `params: [...]`:

```ts
  chrome: {
    bg: "#16181b",
    surface: "#202327",
    border: "rgba(255, 255, 255, 0.09)",
    text: "#e8eaed",
    muted: "#9aa0a6",
    accent: "#7fb0ff",
  },
```

- [ ] **Step 5: Add a manifest test (`src/themes/chrome.test.ts`)**

```ts
import { describe, it, expect } from "vitest";
import { glass } from "./glass";
import { minimal } from "./minimal";
import { synthwave } from "./synthwave";
import type { ChromePalette } from "./types";

const KEYS: Array<keyof ChromePalette> = ["bg", "surface", "border", "text", "muted", "accent"];

describe("built-in theme chrome palettes", () => {
  for (const theme of [glass, minimal, synthwave]) {
    it(`${theme.id} declares a complete chrome palette`, () => {
      expect(theme.chrome).toBeDefined();
      for (const k of KEYS) {
        expect(typeof theme.chrome![k]).toBe("string");
        expect(theme.chrome![k].length).toBeGreaterThan(0);
      }
    });
  }
});
```

- [ ] **Step 6: Build + test**

Run: `npm test -- chrome` → PASS (3 themes). `npm run build` → tsc + vite clean.

- [ ] **Step 7: Commit**

```bash
git add src/themes/types.ts src/themes/glass.ts src/themes/minimal.ts src/themes/synthwave.ts src/themes/chrome.test.ts
git commit -m "feat(themes): per-theme Control Center chrome palette contract"
```

---

### Task 2: applyChrome + live application (TDD)

**Files:**
- Create: `src/control/chrome.ts` (`DEFAULT_CHROME`, pure `resolveChrome`, `applyChrome`)
- Create: `src/control/chrome.test.ts`
- Modify: `src/control/sections/appearance.ts` (apply on load + on theme select)

**Interfaces:**
- Consumes: `getTheme` (`src/themes/registry.ts`, already falls back to the default theme for an unknown id), `ChromePalette`/`ThemeManifest` (Task 1).
- Produces: `DEFAULT_CHROME: ChromePalette`; `resolveChrome(theme: ThemeManifest): ChromePalette`; `applyChrome(themeId: string): void` (writes the six `--cc-*` properties on `document.documentElement`).

- [ ] **Step 1: Write the failing test (`src/control/chrome.test.ts`)**

```ts
// @vitest-environment happy-dom
import { describe, it, expect, beforeEach } from "vitest";
import { applyChrome, resolveChrome, DEFAULT_CHROME } from "./chrome";
import { synthwave } from "../themes/synthwave";
import type { ThemeManifest } from "../themes/types";

beforeEach(() => {
  document.documentElement.removeAttribute("style");
});

describe("resolveChrome", () => {
  it("returns the theme's chrome when present", () => {
    expect(resolveChrome(synthwave)).toEqual(synthwave.chrome);
  });
  it("falls back to DEFAULT_CHROME when a theme has no chrome", () => {
    const bare = { id: "bare", name: "Bare", params: [] } as ThemeManifest;
    expect(resolveChrome(bare)).toEqual(DEFAULT_CHROME);
  });
});

describe("applyChrome", () => {
  it("writes the theme's palette to the --cc-* variables", () => {
    applyChrome("synthwave");
    const root = document.documentElement.style;
    expect(root.getPropertyValue("--cc-bg")).toBe(synthwave.chrome!.bg);
    expect(root.getPropertyValue("--cc-accent")).toBe(synthwave.chrome!.accent);
  });
  it("falls back to the default theme's palette for an unknown id", () => {
    applyChrome("does-not-exist");
    // getTheme falls back to Glass (the default theme), whose chrome == DEFAULT_CHROME.
    expect(document.documentElement.style.getPropertyValue("--cc-bg")).toBe(DEFAULT_CHROME.bg);
  });
});
```

- [ ] **Step 2: Run it to verify it fails**

Run: `npm test -- control/chrome`
Expected: FAIL — `./chrome` module / exports not found.

- [ ] **Step 3: Implement `src/control/chrome.ts`**

```ts
import { getTheme } from "../themes/registry";
import type { ChromePalette, ThemeManifest } from "../themes/types";

/** Default Control-Center chrome = the original hardcoded control.css :root.
 *  Used for themes that declare no chrome (forward-compat) and as the safe
 *  baseline. Equal to Glass's chrome, so the default look is unchanged. */
export const DEFAULT_CHROME: ChromePalette = {
  bg: "#14181f",
  surface: "#1c222c",
  border: "rgba(255, 255, 255, 0.1)",
  text: "#e6ebf2",
  muted: "#9aa6b6",
  accent: "#18c98b",
};

const VAR_MAP: Array<[keyof ChromePalette, string]> = [
  ["bg", "--cc-bg"],
  ["surface", "--cc-surface"],
  ["border", "--cc-border"],
  ["text", "--cc-text"],
  ["muted", "--cc-muted"],
  ["accent", "--cc-accent"],
];

/** A theme's chrome palette, or DEFAULT_CHROME when it declares none. Pure. */
export function resolveChrome(theme: ThemeManifest): ChromePalette {
  return theme.chrome ?? DEFAULT_CHROME;
}

/** Apply a theme's Control-Center chrome to the :root --cc-* variables.
 *  Unknown ids resolve to the default theme via getTheme. */
export function applyChrome(themeId: string): void {
  const palette = resolveChrome(getTheme(themeId));
  const root = document.documentElement;
  for (const [key, cssVar] of VAR_MAP) {
    root.style.setProperty(cssVar, palette[key]);
  }
}
```

- [ ] **Step 4: Run it to verify it passes**

Run: `npm test -- control/chrome`
Expected: PASS (4 assertions across resolveChrome + applyChrome).

- [ ] **Step 5: Apply chrome on load + on theme select (`appearance.ts`)**

Add the import at the top of `src/control/sections/appearance.ts`:

```ts
import { applyChrome } from "../chrome";
```

In the `get_config` bootstrap (the `.then((cfg) => { … })` that sets `activeTheme`/`savedOverrides`/`renderThemeButtons()`), call `applyChrome(cfg.theme)` so the window is themed on load:

```ts
      activeTheme = cfg.theme;
      savedOverrides = cfg.theme_overrides ?? {};
      applyChrome(cfg.theme);
      renderThemeButtons();
```

In `selectTheme(id)`, add `applyChrome(id);` right after `activeTheme = id;` so the whole window reskins the instant a theme button is clicked:

```ts
function selectTheme(id: string) {
  activeTheme = id;
  applyChrome(id);
  renderThemeButtons();
  // …existing set_theme + preview logic unchanged…
```

- [ ] **Step 6: Build + test**

Run: `npm test` → green (incl. chrome). `npm run build` → clean.

- [ ] **Step 7: Commit**

```bash
git add src/control/chrome.ts src/control/chrome.test.ts src/control/sections/appearance.ts
git commit -m "feat(control): apply per-theme chrome to the Control Center (live on swap)"
```

---

### Task 3: Frameless window + Win11 rounded corners (Rust)

**Files:**
- Modify: `src-tauri/src/control.rs` (`create_dashboard`: `.decorations(false)` + DWM corner helper + extern binding)

**Interfaces:**
- Consumes: `tauri::WebviewWindow::hwnd()` → `Result<HWND>` (Windows; `HWND.0` is the raw handle).
- Produces: a frameless, resizable `"control"` window with Win11 rounded corners. The existing `CloseRequested` handler is unchanged.

- [ ] **Step 1: Make the window frameless**

In `create_dashboard`, add `.decorations(false)` to the builder chain (after `.resizable(true)`):

```rust
    let win = WebviewWindowBuilder::new(app, "control", WebviewUrl::App("control.html".into()))
        .title("Startup Loading Bar")
        .inner_size(900.0, 600.0)
        .resizable(true)
        .decorations(false)
        .build()?;
```

- [ ] **Step 2: Apply Win11 rounded corners (best-effort)**

Immediately after `.build()?;` (before the `on_window_event` registration), call the helper:

```rust
    #[cfg(windows)]
    apply_rounded_corners(&win);
```

Add the helper + extern binding near the bottom of `control.rs` (outside any other fn, above or below the existing helpers):

```rust
/// Restore Windows 11 rounded corners on the frameless dashboard. Best-effort:
/// any failure just leaves square corners. Uses the raw HWND so we don't depend
/// on the `windows` crate's type by name.
#[cfg(windows)]
fn apply_rounded_corners(win: &tauri::WebviewWindow) {
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWCP_ROUND: u32 = 2;
    if let Ok(hwnd) = win.hwnd() {
        let pref: u32 = DWMWCP_ROUND;
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd.0 as *mut core::ffi::c_void,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &pref as *const u32 as *const core::ffi::c_void,
                std::mem::size_of::<u32>() as u32,
            );
        }
    }
}

#[cfg(windows)]
#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: *mut core::ffi::c_void,
        attr: u32,
        value: *const core::ffi::c_void,
        size: u32,
    ) -> i32;
}
```

- [ ] **Step 3: Build + test**

Run: `cargo build --manifest-path "src-tauri/Cargo.toml"` → clean (no warnings; `apply_rounded_corners` is used).
Run: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib` → all pass (existing control.rs tests unaffected).

Note: visual verification (no native title bar, rounded corners) happens in Task 5's end-to-end pass; this task is the wiring + clean build. The window will have NO title bar and NO resize/move affordance until Tasks 4–5 add them — that is expected mid-plan.

- [ ] **Step 4: Commit**

```bash
git add src-tauri/src/control.rs
git commit -m "feat(control): frameless dashboard window + Win11 rounded corners"
```

---

### Task 4: Frameless title strip — drag + floating window controls

**Files:**
- Modify: `control.html` (drag strip + window-control buttons; brand re-homed to the strip)
- Create: `src/control/titlebar.ts` (wire the controls + maximize-state glyph)
- Modify: `src/control/control.ts` (mount the titlebar)
- Modify: `src/control/control.css` (title strip, brand, controls styling + top padding)

**Interfaces:**
- Consumes: `@tauri-apps/api/window` `getCurrentWindow()` → `.minimize()`, `.toggleMaximize()`, `.close()`, `.isMaximized()`, `.onResized(cb)`. The window's existing Rust `CloseRequested` handler.
- Produces: `mountTitlebar(): void`.

- [ ] **Step 1: Add the title strip + controls to `control.html`**

Inside `<main id="app">`, add as the FIRST child (before `#sidebar`) the drag strip and window controls. Also REMOVE the `<div class="brand">…</div>` line from inside `#sidebar` (it moves into the strip):

```html
    <main id="app">
      <div id="titlebar" data-tauri-drag-region>
        <span class="brand">Startup Loading Bar</span>
        <div id="winctrls">
          <button id="win-min" class="winbtn" title="Minimize" aria-label="Minimize">
            <svg viewBox="0 0 12 12" width="11" height="11"><line x1="2" y1="6" x2="10" y2="6"/></svg>
          </button>
          <button id="win-max" class="winbtn" title="Maximize" aria-label="Maximize">
            <svg class="ic-max" viewBox="0 0 12 12" width="11" height="11"><rect x="2.5" y="2.5" width="7" height="7"/></svg>
            <svg class="ic-restore" viewBox="0 0 12 12" width="11" height="11"><rect x="2.5" y="3.5" width="6" height="6"/><path d="M4.5 3.5 V2 H10 V7.5 H8.5"/></svg>
          </button>
          <button id="win-close" class="winbtn winbtn-close" title="Close" aria-label="Close">
            <svg viewBox="0 0 12 12" width="11" height="11"><line x1="3" y1="3" x2="9" y2="9"/><line x1="9" y1="3" x2="3" y2="9"/></svg>
          </button>
        </div>
      </div>
      <nav id="sidebar">
        <ul id="nav-list"></ul>
        <div class="nav-foot"><button id="nav-about" class="nav-item">About</button></div>
      </nav>
      …existing #content and #onboarding unchanged…
```

(The SVG `stroke`/`fill` come from CSS in Step 4.)

- [ ] **Step 2: Wire the controls (`src/control/titlebar.ts`)**

```ts
import { getCurrentWindow } from "@tauri-apps/api/window";

/** Wire the floating window controls and keep the maximize glyph in sync.
 *  Close goes through the window's CloseRequested handler (tray/onboarding),
 *  so it is NOT a force-quit. */
export function mountTitlebar(): void {
  const win = getCurrentWindow();
  const min = document.getElementById("win-min");
  const max = document.getElementById("win-max");
  const close = document.getElementById("win-close");
  if (!min || !max || !close) return;

  min.addEventListener("click", () => { void win.minimize(); });
  max.addEventListener("click", () => { void win.toggleMaximize(); });
  close.addEventListener("click", () => { void win.close(); });

  const syncMaxState = async () => {
    try {
      const m = await win.isMaximized();
      max.classList.toggle("is-max", m);
      max.title = m ? "Restore" : "Maximize";
    } catch (e) {
      console.error("[titlebar] isMaximized failed:", e);
    }
  };
  void syncMaxState();
  void win.onResized(() => { void syncMaxState(); });
}
```

- [ ] **Step 3: Mount it from the entry (`control.ts`)**

Add the import and call it (after `mountShell([...])`/`mountOnboarding()`):

```ts
import { mountTitlebar } from "./titlebar";
```

```ts
mountTitlebar();
```

- [ ] **Step 4: Style the strip + controls (`control.css`)**

The strip is transparent and full-width; content sits below it via top padding. Add:

```css
#app { padding-top: 40px; position: relative; }
#titlebar {
  position: fixed; top: 0; left: 0; right: 0; height: 40px; z-index: 90;
  display: flex; align-items: center; -webkit-user-select: none; user-select: none;
}
#titlebar .brand { padding-left: 16px; font-size: 13px; font-weight: 700; color: var(--cc-text); pointer-events: none; }
#winctrls { position: absolute; top: 0; right: 0; height: 40px; display: flex; z-index: 95; }
.winbtn {
  width: 46px; height: 40px; display: inline-flex; align-items: center; justify-content: center;
  background: transparent; border: none; border-radius: 0; padding: 0; cursor: pointer;
  color: var(--cc-muted); transition: background 0.12s, color 0.12s;
}
.winbtn:hover { background: rgba(255,255,255,0.08); color: var(--cc-text); }
.winbtn-close:hover { background: #e11d48; color: #fff; }
.winbtn svg { stroke: currentColor; stroke-width: 1.2; fill: none; }
.winbtn .ic-restore { display: none; }
#win-max.is-max .ic-max { display: none; }
#win-max.is-max .ic-restore { display: inline; }
```

Because `#app` now has `padding-top: 40px`, the sidebar and content already start below the strip. Remove the now-unused `.brand` rule that targeted the old sidebar brand IF it conflicts (the new `#titlebar .brand` rule above governs the moved brand); keep `#sidebar`'s own `padding`/layout otherwise intact.

- [ ] **Step 5: Build + test**

Run: `npm run build` → tsc + vite clean (emits control.html). `npm test` → green (existing shell/chrome tests unaffected).

- [ ] **Step 6: Commit**

```bash
git add control.html src/control/titlebar.ts src/control/control.ts src/control/control.css
git commit -m "feat(control): frameless title strip with drag + floating window controls"
```

---

### Task 5: Resize grips + end-to-end

**Files:**
- Modify: `src/control/titlebar.ts` (add `mountResizeGrips`)
- Modify: `src/control/control.ts` (call `mountResizeGrips`)
- Modify: `src/control/control.css` (grip regions + cursors)

**Interfaces:**
- Consumes: `getCurrentWindow().startResizeDragging(direction)` where `direction` is one of `'North' | 'South' | 'East' | 'West' | 'NorthEast' | 'NorthWest' | 'SouthEast' | 'SouthWest'`.
- Produces: `mountResizeGrips(): void`.

- [ ] **Step 1: Add the resize grips (`titlebar.ts`)**

Append to `src/control/titlebar.ts`:

```ts
/** Eight invisible edge/corner grips that drive native resize on the frameless
 *  window (decorations:false removes the OS resize borders). */
export function mountResizeGrips(): void {
  const win = getCurrentWindow();
  const grips: Array<[string, "North" | "South" | "East" | "West" | "NorthEast" | "NorthWest" | "SouthEast" | "SouthWest"]> = [
    ["n", "North"], ["s", "South"], ["e", "East"], ["w", "West"],
    ["ne", "NorthEast"], ["nw", "NorthWest"], ["se", "SouthEast"], ["sw", "SouthWest"],
  ];
  const layer = document.createElement("div");
  layer.id = "resize-grips";
  for (const [cls, dir] of grips) {
    const g = document.createElement("div");
    g.className = `grip grip-${cls}`;
    g.addEventListener("mousedown", (e) => {
      e.preventDefault();
      void win.startResizeDragging(dir);
    });
    layer.appendChild(g);
  }
  document.body.appendChild(layer);
}
```

- [ ] **Step 2: Mount it (`control.ts`)**

Update the import and add the call after `mountTitlebar();`:

```ts
import { mountTitlebar, mountResizeGrips } from "./titlebar";
```

```ts
mountTitlebar();
mountResizeGrips();
```

- [ ] **Step 3: Style the grips (`control.css`)**

Thin edges + corners with resize cursors. Corners sit above edges; edges avoid the window-control cluster by stopping short on the top edge is unnecessary (the controls have higher z-index). Add:

```css
#resize-grips { position: fixed; inset: 0; pointer-events: none; z-index: 100; }
#resize-grips .grip { position: fixed; pointer-events: auto; }
.grip-n { top: 0; left: 6px; right: 6px; height: 4px; cursor: ns-resize; }
.grip-s { bottom: 0; left: 6px; right: 6px; height: 4px; cursor: ns-resize; }
.grip-e { top: 6px; bottom: 6px; right: 0; width: 4px; cursor: ew-resize; }
.grip-w { top: 6px; bottom: 6px; left: 0; width: 4px; cursor: ew-resize; }
.grip-ne { top: 0; right: 0; width: 8px; height: 8px; cursor: nesw-resize; }
.grip-nw { top: 0; left: 0; width: 8px; height: 8px; cursor: nwse-resize; }
.grip-se { bottom: 0; right: 0; width: 8px; height: 8px; cursor: nwse-resize; }
.grip-sw { bottom: 0; left: 0; width: 8px; height: 8px; cursor: nesw-resize; }
```

Note: the top edge/corner grips share the 40px strip with `#winctrls` (z-index 95) and the drag region (z-index 90). The corner grips are 8px and the `#winctrls` cluster starts 46px×3 from the right, so the NE grip (8px) does not overlap the buttons; the N edge grip is only 4px tall along the very top and the drag region begins below it.

- [ ] **Step 4: Build + test**

Run: `npm run build` → clean. `npm test` → green. `cargo test --manifest-path "src-tauri/Cargo.toml" --lib` → green.

- [ ] **Step 5: Release build**

Kill any resident instance first: `taskkill /F /IM startup-loading-bar.exe` (ignore "not found"). Then `npm run tauri build` → exit 0; exe produced. If `src-tauri/Cargo.toml` shows modified afterward, `git checkout -- src-tauri/Cargo.toml`.

- [ ] **Step 6: Manual end-to-end** (`& "src-tauri/target/release/startup-loading-bar.exe" --control`)

- Window is **frameless**: no native title bar; Win11 **rounded corners** present.
- **Drag** the top strip moves the window; **double-click** the strip maximizes/restores.
- **Minimize** / **Maximize** (glyph toggles to restore when maximized) / **Close** all work; **Close still minimizes to tray or exits per the Behavior setting** (not a hard quit); a first close before onboarding still pops the onboarding dialog.
- **Resize** works from all four edges and four corners with the correct cursors; the NE corner/top-edge grips don't fight the window-control buttons.
- **Theme swap** in Appearance reskins the **entire** window live — background, cards, nav, the top strip + brand, and the window-control buttons — and Glass / Synthwave / Minimal each look intentional and readable.

- [ ] **Step 7: Commit**

```bash
git add src/control/titlebar.ts src/control/control.ts src/control/control.css
git commit -m "feat(control): frameless resize grips + end-to-end"
```

---

## Self-Review

**Spec coverage (against `2026-06-25-frameless-themed-control-center-design.md`):**
- §A1 frameless window + `.decorations(false)` + DWM rounded corners (dwmapi FFI, no new crate, hwnd.0 cast) → Task 3.
- §A2 draggable top strip (`data-tauri-drag-region`, brand as identity, no separate title bar row) → Task 4.
- §A3 floating min/maximize-restore/close, maximize glyph reflects state, close routes through CloseRequested → Task 4.
- §A4 eight resize grips → `startResizeDragging` → Task 5.
- §B1 `ChromePalette` + optional `chrome` on `ThemeManifest` → Task 1.
- §B2 per-theme palettes (Glass≈default, Synthwave neon, Minimal flat) → Task 1.
- §B3 `applyChrome` writes `--cc-*` from the resolved palette; `DEFAULT_CHROME` fallback; pure `resolveChrome` → Task 2.
- §B4 live application on load + on theme select → Task 2.
- §C isolation (chrome.ts / titlebar.ts / manifests / one appearance call / control.rs helper) → Tasks 1–5.
- §D testing: applyChrome/resolveChrome unit + fallback (Task 2), manifest chrome present (Task 1), manual e2e covering frameless/drag/controls/close-to-tray/resize/live-reskin (Task 5).
- Out of scope (custom shapes, other windows, per-theme layout, gallery/Retro, config change) → correctly absent.

**Placeholder scan:** none — every step has concrete code/markup/commands. Exact chrome hex values are provided (refined visually in Task 5's manual pass, but real and complete in the plan).

**Type consistency:** `ChromePalette` (6 keys: bg/surface/border/text/muted/accent) is defined in Task 1 and consumed identically by `DEFAULT_CHROME`, `resolveChrome`, `applyChrome`, and the tests in Task 2, and by the per-theme `chrome` blocks in Task 1 and the manifest test. `applyChrome(themeId: string)`/`resolveChrome(theme: ThemeManifest)` signatures match between Task 2's definition and Task 2's `appearance.ts` call sites. `mountTitlebar()`/`mountResizeGrips()` (Tasks 4/5) match their `control.ts` imports/calls. The `ResizeDirection` string-literals used in Task 5 match the Tauri union (`'North'|'South'|'East'|'West'|'NorthEast'|'NorthWest'|'SouthEast'|'SouthWest'`). The DWM extern signature `DwmSetWindowAttribute(*mut c_void, u32, *const c_void, u32) -> i32` is self-consistent within Task 3. The `--cc-*` variable names written by `applyChrome` (Task 2) match those consumed by `control.css` (existing) and the new titlebar/control styles (Task 4).
