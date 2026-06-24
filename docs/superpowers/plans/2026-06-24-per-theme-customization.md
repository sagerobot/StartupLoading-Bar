# Phase 2B — Per-Theme Customization Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** From the Control Center, edit the active theme's parameters (colors, blur, corner radius, shimmer) with a live overlay updating as you drag, and save the tweaks per-theme so they persist and show at the next boot.

**Architecture:** Builds on the Phase 2A contract — `resolveParams`/`applyTheme` already take a `paramKey → value` override map. We add: a persisted `Config.theme_overrides` map + a command to write it; a pure color util (swatch+alpha ⇄ css); manifest range metadata; an auto-generated Customize panel; a live overlay mode (`index.html?preview=live`) fed by a `control → overlay` event stream.

**Tech Stack:** Tauri v2 (Rust + WebView2), vanilla TypeScript + Vite (multi-page), Vitest, `windows` crate (unaffected here).

## Global Constraints

- **Build on the 2A contract — do not change it:** `applyTheme(id, overrides)` and `resolveParams(manifest, overrides)` already exist and take overrides keyed by param `key`. Reuse them.
- **Reuse the `"overlay"` window label** (already in `capabilities/default.json`). The live preview is a new *mode* of that window (`?preview=live`), not a new window/label. No capability change.
- **Build the overlay window OFF the main thread** (WebView2 `build()` deadlocks on the main thread) — same worker-thread pattern as the existing `preview_overlay`.
- **The boot path (no URL flag) and demo path (`?demo=1`) must stay behaviorally unchanged** except for the one-line change that applies saved overrides (Task 1). The live overlay must NEVER call `finish_overlay`.
- **Overrides are stored verbatim and never mutate a manifest.** Invalid CSS values are harmless (the browser ignores them; the `var()` fallback holds). `parseColor` must never throw.
- **No new dependencies** (Rust or npm).
- `Config` already has `#[serde(default)]` at the struct level, so a new field loads as its `Default` on old config files — preserve that (the manual `impl Default` must initialize the new field).
- Rust tests: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib`. Rust build: `cargo build --manifest-path "src-tauri/Cargo.toml"`.
- TS tests: `npm test` (Vitest). Typecheck + bundle: `npm run build`.
- Release / final check: `npm run tauri build` — **kill any running resident instance first** (`taskkill /F /IM startup-loading-bar.exe`); it locks the release exe. Don't pipe the build through `tail` (masks the exit code).

---

### Task 1: Persist `theme_overrides` + `set_theme_overrides` command + apply at boot/demo

**Files:**
- Modify: `src-tauri/src/config.rs` (new field + Default + tests)
- Modify: `src-tauri/src/commands.rs` (new command)
- Modify: `src-tauri/src/lib.rs` (register command)
- Modify: `src/engine/render.ts` (Config TS type)
- Modify: `src/main.ts` (apply overrides in boot + demo)

**Interfaces:**
- Produces: `Config.theme_overrides: HashMap<String, HashMap<String,String>>`; `#[tauri::command] set_theme_overrides(theme: String, overrides: HashMap<String,String>) -> Result<(),String>`; TS `Config.theme_overrides`.

- [ ] **Step 1: Add the field to `config.rs` with a failing round-trip test**

Add the import at the top of `src-tauri/src/config.rs` (below the existing `use`s):

```rust
use std::collections::HashMap;
```

Add the field to the `Config` struct (after `close_action`):

```rust
    /// Per-theme parameter overrides: themeId -> { paramKey -> value }. Empty by
    /// default; written by the Control Center's Customize panel.
    pub theme_overrides: HashMap<String, HashMap<String, String>>,
```

Initialize it in the manual `impl Default for Config` (after `close_action`):

```rust
            theme_overrides: HashMap::new(),
```

Add these tests to the `tests` module:

```rust
    #[test]
    fn round_trips_theme_overrides() {
        let mut c = Config::default();
        let mut glass = HashMap::new();
        glass.insert("fill-start".to_string(), "#ff2bd6".to_string());
        c.theme_overrides.insert("glass".to_string(), glass);
        let s = toml::to_string(&c).unwrap();
        let back: Config = toml::from_str(&s).unwrap();
        assert_eq!(back, c);
    }

    #[test]
    fn old_config_loads_with_empty_overrides() {
        // A config written before theme_overrides existed must still load.
        let back: Config = toml::from_str("theme = \"glass\"").unwrap();
        assert!(back.theme_overrides.is_empty());
    }
```

- [ ] **Step 2: Run the tests to confirm they pass (compile-driven)**

Run: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib config`
Expected: PASS — the struct compiles with the new field and both tests pass. (If it doesn't compile, the Default init or import is missing.)

- [ ] **Step 3: Add the `set_theme_overrides` command to `commands.rs`**

Add below `set_theme`:

```rust
/// Persist per-theme parameter overrides for one theme (replacing that theme's
/// map; an empty map clears its customizations). Values are stored verbatim —
/// the renderer ignores anything that isn't valid CSS.
#[tauri::command]
pub fn set_theme_overrides(
    theme: String,
    overrides: std::collections::HashMap<String, String>,
) -> Result<(), String> {
    let mut cfg = Config::load();
    if overrides.is_empty() {
        cfg.theme_overrides.remove(&theme);
    } else {
        cfg.theme_overrides.insert(theme, overrides);
    }
    cfg.save().map_err(|e| e.to_string())
}
```

- [ ] **Step 4: Register the command in `lib.rs`**

Add `commands::set_theme_overrides,` to the `generate_handler!` list (after `commands::set_theme,`).

- [ ] **Step 5: Add `theme_overrides` to the TS `Config` type**

In `src/engine/render.ts`, add to the `Config` interface:

```typescript
  theme_overrides: Record<string, Record<string, string>>;
```

- [ ] **Step 6: Apply saved overrides in `main.ts` (boot + demo)**

In `src/main.ts`, change the two `applyTheme(cfg.theme);` calls. In the boot path:

```typescript
  applyTheme(cfg.theme, cfg.theme_overrides?.[cfg.theme] ?? {});
```

And in `runDemo`:

```typescript
  applyTheme(cfg.theme, cfg.theme_overrides?.[cfg.theme] ?? {});
```

- [ ] **Step 7: Build and test**

Run: `cargo build --manifest-path "src-tauri/Cargo.toml"` → clean.
Run: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib` → all pass.
Run: `npm run build` → tsc + vite clean. `npm test` → still green.

- [ ] **Step 8: Commit**

```bash
git add src-tauri/src/config.rs src-tauri/src/commands.rs src-tauri/src/lib.rs src/engine/render.ts src/main.ts
git commit -m "feat(theme): persist per-theme overrides + apply them at boot/demo"
```

---

### Task 2: Pure color util (`src/themes/color.ts`) — TDD

**Files:**
- Create: `src/themes/color.ts`
- Create: `src/themes/color.test.ts`

**Interfaces:**
- Produces: `parseColor(css: string): { hex: string; alpha: number }`; `formatColor(hex: string, alpha: number): string`.

- [ ] **Step 1: Write the failing test `src/themes/color.test.ts`**

```typescript
import { describe, it, expect } from "vitest";
import { parseColor, formatColor } from "./color";

describe("parseColor", () => {
  it("parses 6-digit hex (lowercased), opaque", () => {
    expect(parseColor("#1A0B2E")).toEqual({ hex: "#1a0b2e", alpha: 1 });
  });
  it("expands 3-digit hex", () => {
    expect(parseColor("#063")).toEqual({ hex: "#006633", alpha: 1 });
  });
  it("parses rgba with no-leading-zero alpha", () => {
    expect(parseColor("rgba(26,11,46,.82)")).toEqual({ hex: "#1a0b2e", alpha: 0.82 });
  });
  it("parses rgba with spaces", () => {
    expect(parseColor("rgba(255, 43, 214, 0.7)")).toEqual({ hex: "#ff2bd6", alpha: 0.7 });
  });
  it("parses rgb (no alpha) as opaque", () => {
    expect(parseColor("rgb(255,43,214)")).toEqual({ hex: "#ff2bd6", alpha: 1 });
  });
  it("falls back to black/opaque on garbage", () => {
    expect(parseColor("nope")).toEqual({ hex: "#000000", alpha: 1 });
  });
});

describe("formatColor", () => {
  it("returns hex when fully opaque", () => {
    expect(formatColor("#ff2bd6", 1)).toBe("#ff2bd6");
  });
  it("returns rgba when translucent", () => {
    expect(formatColor("#1a0b2e", 0.82)).toBe("rgba(26,11,46,0.82)");
  });
  it("round-trips through parseColor", () => {
    expect(parseColor(formatColor("#1a0b2e", 0.82))).toEqual({ hex: "#1a0b2e", alpha: 0.82 });
  });
});
```

- [ ] **Step 2: Run the test to verify it fails**

Run: `npx vitest run src/themes/color.test.ts`
Expected: FAIL — cannot resolve `./color`.

- [ ] **Step 3: Implement `src/themes/color.ts`**

```typescript
/** Parse a CSS color (`#rgb`, `#rrggbb`, or `rgb(a)(...)`) into a lowercase
 *  `#rrggbb` hex + alpha in [0,1]. Unparseable input → black, fully opaque.
 *  Never throws. */
export function parseColor(css: string): { hex: string; alpha: number } {
  const s = css.trim().toLowerCase();
  const fallback = { hex: "#000000", alpha: 1 };
  if (s.startsWith("#")) {
    const h = s.slice(1);
    if (/^[0-9a-f]{3}$/.test(h)) {
      return { hex: "#" + h.split("").map((c) => c + c).join(""), alpha: 1 };
    }
    if (/^[0-9a-f]{6}$/.test(h)) return { hex: "#" + h, alpha: 1 };
    return fallback;
  }
  const m = s.match(/^rgba?\(([^)]+)\)$/);
  if (m) {
    const parts = m[1].split(",").map((p) => p.trim());
    if (parts.length >= 3) {
      const r = clampByte(parseFloat(parts[0]));
      const g = clampByte(parseFloat(parts[1]));
      const b = clampByte(parseFloat(parts[2]));
      const a = parts.length >= 4 ? clampUnit(parseFloat(parts[3])) : 1;
      if (![r, g, b, a].some((n) => Number.isNaN(n))) {
        return { hex: rgbToHex(r, g, b), alpha: a };
      }
    }
  }
  return fallback;
}

/** Format a `#rrggbb` hex + alpha back to CSS: `#rrggbb` when opaque, else
 *  `rgba(r,g,b,a)` (alpha rounded to 2 decimals). */
export function formatColor(hex: string, alpha: number): string {
  if (alpha >= 1) return hex.toLowerCase();
  const { r, g, b } = hexToRgb(hex);
  const a = Math.round(clampUnit(alpha) * 100) / 100;
  return `rgba(${r},${g},${b},${a})`;
}

function clampByte(n: number): number {
  return Number.isNaN(n) ? NaN : Math.max(0, Math.min(255, Math.round(n)));
}
function clampUnit(n: number): number {
  return Number.isNaN(n) ? NaN : Math.max(0, Math.min(1, n));
}
function rgbToHex(r: number, g: number, b: number): string {
  return "#" + [r, g, b].map((x) => x.toString(16).padStart(2, "0")).join("");
}
function hexToRgb(hex: string): { r: number; g: number; b: number } {
  const h = hex.replace("#", "");
  return {
    r: parseInt(h.slice(0, 2), 16),
    g: parseInt(h.slice(2, 4), 16),
    b: parseInt(h.slice(4, 6), 16),
  };
}
```

- [ ] **Step 4: Run the test to verify it passes**

Run: `npx vitest run src/themes/color.test.ts`
Expected: PASS (9 tests).

- [ ] **Step 5: Full suite + build**

Run: `npm test` → all green. `npm run build` → clean.

- [ ] **Step 6: Commit**

```bash
git add src/themes/color.ts src/themes/color.test.ts
git commit -m "feat(theme): color util (parse/format hex+alpha ⇄ css)"
```

---

### Task 3: Customize panel — range metadata + auto-generated controls + Save/Reset

The panel renders controls from the active theme's manifest, initialized from saved overrides, and persists via `set_theme_overrides`. No live channel yet — to *see* a saved change, use the existing **Preview loading bar** button (Task 1 made the demo apply overrides).

**Files:**
- Modify: `src/themes/types.ts` (range metadata fields)
- Modify: `src/themes/glass.ts`, `src/themes/minimal.ts`, `src/themes/synthwave.ts` (add ranges)
- Modify: `control.html` (Customize section)
- Modify: `src/control/control.ts` (panel logic)
- Modify: `src/control/control.css` (panel styles)

**Interfaces:**
- Consumes: `THEME_LIST`/`getTheme` (registry), `parseColor`/`formatColor` (Task 2), `set_theme_overrides`/`get_config` (Task 1).
- Produces: the Customize panel (renders controls, persists overrides). Live-preview wiring is Task 5.

- [ ] **Step 1: Add range metadata to `ThemeParam` (`src/themes/types.ts`)**

Add optional fields to the `ThemeParam` interface (after `default`):

```typescript
  min?: number; // length/number controls
  max?: number;
  step?: number;
  unit?: string; // appended to a length value, e.g. "px"
```

- [ ] **Step 2: Add ranges to the length/number params in all three manifests**

In each of `glass.ts`, `minimal.ts`, `synthwave.ts`, replace the three param lines so they carry ranges (keep each theme's existing `default`):

`bar-radius` line →

```typescript
    { key: "bar-radius",      label: "Corner radius",  type: "length", cssVar: "--bar-radius",      default: "<existing>", min: 0, max: 24, step: 1, unit: "px" },
```

`bar-blur` line →

```typescript
    { key: "bar-blur",        label: "Backdrop blur",  type: "length", cssVar: "--bar-blur",        default: "<existing>", min: 0, max: 20, step: 1, unit: "px" },
```

`shimmer-opacity` line →

```typescript
    { key: "shimmer-opacity", label: "Shimmer",        type: "number", cssVar: "--shimmer-opacity", default: "<existing>", min: 0, max: 1, step: 1 },
```

Replace `<existing>` with that theme's current default (glass `16px`/`10px`/`1`, minimal `8px`/`0px`/`0`, synthwave `10px`/`8px`/`1`). Do not change the defaults.

- [ ] **Step 3: Add the Customize section to `control.html`**

Inside the Appearance `<section class="card">`, after the `<div class="actions"><button id="preview-bar">…</button></div>`, add:

```html
        <div class="actions">
          <button id="customize-toggle">Customize</button>
        </div>
        <div id="customize" class="customize" hidden>
          <div id="customize-controls"></div>
          <div class="actions">
            <button id="cust-save">Save</button>
            <button id="cust-reset">Reset to defaults</button>
            <button id="cust-close">Close</button>
          </div>
        </div>
```

- [ ] **Step 4: Add the panel logic to `src/control/control.ts`**

Add imports at the top (after the existing `THEME_LIST` import):

```typescript
import { getTheme } from "../themes/registry";
import type { ThemeParam } from "../themes/types";
import { parseColor, formatColor } from "../themes/color";
```

Add this block at the end of the file (it relies on the existing `activeTheme` variable from the theme-buttons code; if `activeTheme` is declared with `let` there, reuse it — do not redeclare):

```typescript
// ---- Customize panel ----------------------------------------------------
// Saved per-theme overrides, loaded from config; `draft` holds the in-progress
// edits for the active theme (a copy of saved + live edits).
let savedOverrides: Record<string, Record<string, string>> = {};
let draft: Record<string, string> = {};

const panel = document.getElementById("customize")!;
const controlsEl = document.getElementById("customize-controls")!;

/** Current value of a param: a draft edit, else the theme default. */
function paramValue(p: ThemeParam): string {
  return draft[p.key] ?? p.default;
}

/** (Re)build the controls for the active theme from its manifest + draft. */
function buildControls() {
  controlsEl.innerHTML = "";
  for (const p of getTheme(activeTheme).params) {
    const row = document.createElement("div");
    row.className = "cust-row";
    const label = document.createElement("label");
    label.textContent = p.label;
    row.appendChild(label);
    row.appendChild(controlFor(p));
    controlsEl.appendChild(row);
  }
}

function controlFor(p: ThemeParam): HTMLElement {
  const wrap = document.createElement("div");
  wrap.className = "cust-control";
  const value = paramValue(p);

  if (p.type === "color") {
    const { hex, alpha } = parseColor(value);
    const swatch = document.createElement("input");
    swatch.type = "color";
    swatch.value = hex;
    const a = document.createElement("input");
    a.type = "range";
    a.min = "0"; a.max = "1"; a.step = "0.01"; a.value = String(alpha);
    const onEdit = () => {
      draft[p.key] = formatColor(swatch.value, parseFloat(a.value));
      onParamChange();
    };
    swatch.addEventListener("input", onEdit);
    a.addEventListener("input", onEdit);
    wrap.append(swatch, a);
  } else if (p.type === "length") {
    const range = document.createElement("input");
    range.type = "range";
    range.min = String(p.min ?? 0); range.max = String(p.max ?? 100);
    range.step = String(p.step ?? 1);
    range.value = String(parseFloat(value));
    const out = document.createElement("span");
    out.className = "cust-out";
    out.textContent = `${range.value}${p.unit ?? ""}`;
    range.addEventListener("input", () => {
      draft[p.key] = `${range.value}${p.unit ?? ""}`;
      out.textContent = `${range.value}${p.unit ?? ""}`;
      onParamChange();
    });
    wrap.append(range, out);
  } else {
    // number with a 0..1 range → toggle
    const cb = document.createElement("input");
    cb.type = "checkbox";
    cb.checked = value !== "0";
    cb.addEventListener("change", () => {
      draft[p.key] = cb.checked ? "1" : "0";
      onParamChange();
    });
    wrap.appendChild(cb);
  }
  return wrap;
}

/** Hook the panel calls after each edit; Task 5 makes this stream to the live
 *  overlay. For now it only marks the draft dirty (no-op). */
function onParamChange() {
  /* live streaming added in Task 5 */
}

function openCustomize() {
  draft = { ...(savedOverrides[activeTheme] ?? {}) };
  buildControls();
  panel.hidden = false;
}

function closeCustomize() {
  panel.hidden = true;
}

document.getElementById("customize-toggle")!.addEventListener("click", () => {
  if (panel.hidden) openCustomize();
  else closeCustomize();
});

document.getElementById("cust-save")!.addEventListener("click", () => {
  invoke("set_theme_overrides", { theme: activeTheme, overrides: draft })
    .then(() => { savedOverrides[activeTheme] = { ...draft }; })
    .catch((e) => console.error("[control] set_theme_overrides failed:", e));
});

document.getElementById("cust-reset")!.addEventListener("click", () => {
  draft = {};
  buildControls();
  invoke("set_theme_overrides", { theme: activeTheme, overrides: {} })
    .then(() => { delete savedOverrides[activeTheme]; })
    .catch((e) => console.error("[control] reset overrides failed:", e));
  onParamChange();
});

document.getElementById("cust-close")!.addEventListener("click", closeCustomize);
```

- [ ] **Step 5: Load `savedOverrides` from config on startup**

The theme-buttons code already calls `get_config` to highlight the active theme. Extend that call to also capture overrides. Change the existing init block:

```typescript
invoke<Config>("get_config")
  .then((cfg) => {
    activeTheme = cfg.theme;
    savedOverrides = cfg.theme_overrides ?? {};
    renderThemeButtons();
  })
  .catch(() => renderThemeButtons());
```

(Add `import { Config } from "../engine/render";` if not already imported. If the existing call used an inline `{ theme: string }` type, replace it with `Config`.)

- [ ] **Step 6: Style the panel in `src/control/control.css`**

Append:

```css
.customize { margin-top: 12px; border-top: 1px solid var(--cc-border); padding-top: 12px; }
.cust-row { display: flex; align-items: center; gap: 10px; padding: 5px 0; }
.cust-row > label { flex: 0 0 130px; color: var(--cc-muted); font-size: 13px; }
.cust-control { display: inline-flex; align-items: center; gap: 8px; }
.cust-control input[type="color"] { width: 34px; height: 24px; padding: 0; border: 1px solid var(--cc-border); border-radius: 6px; background: none; cursor: pointer; }
.cust-control input[type="range"] { width: 130px; }
.cust-out { color: var(--cc-text); font-size: 12px; min-width: 38px; }
```

- [ ] **Step 7: Build + manual check**

Run: `npm run build` → clean. `npm test` → green.
Manual (optional now, full check in Task 5): launching `--control`, click **Customize** → controls render for the active theme; change a color; click **Save**; click **Preview loading bar** → the demo bar shows the saved color. **Reset** restores defaults.

- [ ] **Step 8: Commit**

```bash
git add src/themes/types.ts src/themes/glass.ts src/themes/minimal.ts src/themes/synthwave.ts control.html src/control/control.ts src/control/control.css
git commit -m "feat(control): Customize panel — auto-generated controls that save per-theme"
```

---

### Task 4: Live preview overlay mode

**Files:**
- Modify: `src-tauri/src/commands.rs` (shared builder refactor + `open_live_preview`/`close_live_preview`)
- Modify: `src-tauri/src/lib.rs` (register commands)
- Create: `src/demo/live.ts` (representative paint)
- Modify: `src/demo/preview.ts` (export the canned set)
- Modify: `src/main.ts` (`?preview=live` branch + `runLive`)
- Modify: `src/engine/bar.css` (steady `preview-glow`)

**Interfaces:**
- Produces: `#[tauri::command] open_live_preview(app)`, `close_live_preview(app)`; `paintRepresentative(renderer, apps)`; `CANNED_APPS` export; a `?preview=live` overlay mode listening for `preview-params`.

- [ ] **Step 1: Refactor the overlay builder + add the live commands in `commands.rs`**

Add a private builder helper (the 9 window properties are currently duplicated inside `preview_overlay`):

```rust
/// Build the overlay window (label "overlay") at `url` with the standard
/// transparent/click-through-ready properties. Caller positions+shows it.
fn build_overlay_window(app: &tauri::AppHandle, url: &str) -> tauri::Result<tauri::WebviewWindow> {
    use tauri::{WebviewUrl, WebviewWindowBuilder};
    WebviewWindowBuilder::new(app, "overlay", WebviewUrl::App(url.into()))
        .transparent(true)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .shadow(false)
        .resizable(false)
        .focused(false)
        .visible(false)
        .inner_size(600.0, 120.0)
        .build()
}
```

Change `preview_overlay`'s build branch to use it (replace the inline `WebviewWindowBuilder::new(...)...build()` with `build_overlay_window(&app, "index.html?demo=1")`), keeping its reload-if-exists branch and `position_and_show_overlay(&win)` on success.

Then add the two commands:

```rust
/// Open (or switch) the overlay into LIVE customization-preview mode. Builds it
/// off the main thread with ?preview=live; if an overlay already exists (e.g. a
/// leftover demo preview, same label / different URL), navigates it to the live
/// URL so it's guaranteed to be in live mode.
#[tauri::command]
pub fn open_live_preview(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        use tauri::Manager;
        if let Some(win) = app.get_webview_window("overlay") {
            let _ = win.show();
            let _ = win.eval("window.location.href = 'index.html?preview=live'");
            return;
        }
        match build_overlay_window(&app, "index.html?preview=live") {
            Ok(win) => position_and_show_overlay(&win),
            Err(e) => eprintln!("[control] open_live_preview build failed: {e}"),
        }
    });
}

/// Close the live-preview overlay if present.
#[tauri::command]
pub fn close_live_preview(app: tauri::AppHandle) {
    use tauri::Manager;
    if let Some(win) = app.get_webview_window("overlay") {
        let _ = win.close();
    }
}
```

- [ ] **Step 2: Register the commands in `lib.rs`**

Add to `generate_handler!` (after `commands::preview_overlay`):

```rust
            commands::open_live_preview,
            commands::close_live_preview,
```

- [ ] **Step 3: Export the canned app set from `src/demo/preview.ts`**

Change the `const CANNED` declaration to an export and rename for clarity:

```typescript
/** Shown when the machine has no detected startup apps (and reused by the live
 *  customization preview to guarantee enough segments). Generic names, no icons. */
export const CANNED_APPS: AppView[] = [
  { id: "demo-browser", name: "Browser", provisional: false },
  { id: "demo-chat", name: "Chat", provisional: false },
  { id: "demo-music", name: "Music", provisional: false },
  { id: "demo-cloud", name: "Cloud", provisional: false },
];
```

Update `demoApps` to return `CANNED_APPS`:

```typescript
export function demoApps(real: AppView[]): AppView[] {
  return real.length > 0 ? real : CANNED_APPS;
}
```

(The existing `preview.test.ts` still passes — it only checks the returned set is non-empty with non-empty id/name and not provisional.)

- [ ] **Step 4: Create `src/demo/live.ts`**

```typescript
import type { BarRenderer, AppView } from "../engine/render";

/** Paint a representative static bar that shows every visual state at once: all
 *  segments but the last two marked done (fill + done-text), the second-last
 *  left as the renderer's "current" (current-text + shimmer), the last pending
 *  (seg-text + bar bg/border/blur/radius). Adds a steady completion glow so the
 *  --glow param is visible without running a cycle. Assumes apps.length >= 3. */
export function paintRepresentative(renderer: BarRenderer, apps: AppView[]): void {
  renderer.setApps(apps);
  for (let i = 0; i < apps.length - 2; i++) {
    renderer.markLaunched(apps[i].id);
  }
  document.getElementById("bar")?.classList.add("preview-glow");
}
```

- [ ] **Step 5: Add the `?preview=live` branch + `runLive` to `src/main.ts`**

Add imports:

```typescript
import { paintRepresentative } from "./demo/live";
import { CANNED_APPS } from "./demo/preview";
```

Add the branch at the top of `main()`, right after the existing `?demo=1` branch:

```typescript
  // Live customization preview: the Customize panel opened this overlay with
  // ?preview=live. Paint a representative static bar and apply theme params
  // streamed from the panel. Never self-closes (the panel closes it).
  if (new URLSearchParams(location.search).get("preview") === "live") {
    await runLive(renderer);
    return;
  }
```

Add `runLive` (next to `runDemo`):

```typescript
/** Live preview mode: paint a representative bar in the saved theme, then apply
 *  param overrides streamed from the Customize panel via `preview-params`. */
async function runLive(renderer: BarRenderer) {
  const [real, cfg] = await Promise.all([
    invoke<AppView[]>("get_startup_apps").catch(() => [] as AppView[]),
    invoke<Config>("get_config"),
  ]);
  const apps = real.length >= 3 ? real : CANNED_APPS;
  applyTheme(cfg.theme, cfg.theme_overrides?.[cfg.theme] ?? {});
  paintRepresentative(renderer, apps);

  invoke<Record<string, string>>("get_icons", { ids: apps.map((a) => a.id) })
    .then((icons) => renderer.applyIcons(icons))
    .catch((e) => console.error("[live] icon load failed:", e));

  listen<{ theme: string; overrides: Record<string, string> }>("preview-params", (e) => {
    applyTheme(e.payload.theme, e.payload.overrides);
  }).catch((e) => console.error("[live] listen failed:", e));
}
```

- [ ] **Step 6: Add the steady glow class to `src/engine/bar.css`**

Append:

```css
/* Live customization preview: a steady completion glow so the --glow param is
   visible without running the completion sequence. */
#bar.preview-glow {
  box-shadow: 0 10px 30px rgba(0,0,0,.5), inset 0 1px 0 rgba(255,255,255,.08), 0 0 26px 4px var(--glow, rgba(78,240,176,.7));
}
```

- [ ] **Step 7: Build + tests**

Run: `cargo build --manifest-path "src-tauri/Cargo.toml"` → clean. `cargo test --manifest-path "src-tauri/Cargo.toml" --lib` → pass.
Run: `npm run build` → clean. `npm test` → green (preview.test.ts still passes with the renamed export).

- [ ] **Step 8: Commit**

```bash
git add src-tauri/src/commands.rs src-tauri/src/lib.rs src/demo/live.ts src/demo/preview.ts src/main.ts src/engine/bar.css
git commit -m "feat(theme): live preview overlay mode (?preview=live) + open/close commands"
```

---

### Task 5: Wire the panel to the live preview + end-to-end

**Files:**
- Modify: `src/control/control.ts` (open/close live preview, debounced emit, theme-switch routing)

**Interfaces:**
- Consumes: `open_live_preview`/`close_live_preview` (Task 4), the `preview-params` event the live overlay listens for (Task 4), the panel from Task 3.

- [ ] **Step 1: Import `emit`**

In `src/control/control.ts`, extend the event import:

```typescript
import { listen, emit } from "@tauri-apps/api/event";
```

- [ ] **Step 2: Stream draft params to the live overlay (debounced)**

Replace the placeholder `onParamChange` from Task 3 with a debounced emit:

```typescript
let emitTimer: number | undefined;
/** Push the current draft to the live overlay (debounced ~60ms). */
function onParamChange() {
  window.clearTimeout(emitTimer);
  emitTimer = window.setTimeout(() => {
    emit("preview-params", { theme: activeTheme, overrides: draft }).catch((e) =>
      console.error("[control] preview-params emit failed:", e)
    );
  }, 60);
}
```

- [ ] **Step 3: Open/close the live overlay with the panel**

Update `openCustomize`/`closeCustomize` (from Task 3) to drive the overlay and push the initial state:

```typescript
function openCustomize() {
  draft = { ...(savedOverrides[activeTheme] ?? {}) };
  buildControls();
  panel.hidden = false;
  invoke("open_live_preview").catch((e) =>
    console.error("[control] open_live_preview failed:", e)
  );
  onParamChange(); // push the current (saved) values once the overlay is up
}

function closeCustomize() {
  panel.hidden = true;
  invoke("close_live_preview").catch((e) =>
    console.error("[control] close_live_preview failed:", e)
  );
}
```

- [ ] **Step 4: Route theme switching to the live overlay while customizing**

The theme buttons currently persist the theme and launch a *demo* preview. While the Customize panel is open, switching theme should instead retarget the live overlay and rebuild the controls. Update `selectTheme`:

```typescript
function selectTheme(id: string) {
  activeTheme = id;
  renderThemeButtons();
  invoke("set_theme", { theme: id }).catch((e) =>
    console.error("[control] set_theme failed:", e)
  );
  if (!panel.hidden) {
    // Customizing: retarget the live overlay to the new theme.
    draft = { ...(savedOverrides[id] ?? {}) };
    buildControls();
    onParamChange();
  } else {
    // Not customizing: the original behavior — a one-shot demo preview.
    invoke("preview_overlay").catch((e) =>
      console.error("[control] preview_overlay failed:", e)
    );
  }
}
```

(This replaces the previous `selectTheme` body, which always did `set_theme` then `preview_overlay`.)

- [ ] **Step 5: Build**

Run: `npm run build` → tsc + vite clean. `npm test` → green.

- [ ] **Step 6: Release build**

Kill any running resident instance first, then:

Run: `npm run tauri build`
Expected: exit 0; `src-tauri/target/release/startup-loading-bar.exe` produced. `cargo test --manifest-path "src-tauri/Cargo.toml" --lib` and `npm test` green.

- [ ] **Step 7: Manual end-to-end verification**

Launch `& "src-tauri/target/release/startup-loading-bar.exe" --control` and confirm:
- **Customize** opens the panel AND a live bar appears top-of-screen.
- Dragging a **color** swatch or its **alpha** slider recolors the live bar instantly; the **blur**/**radius** sliders and the **shimmer** toggle update it live; the steady glow reflects the glow color.
- **Save** persists; clicking **Preview loading bar** (or rebooting) shows the saved look. **Reset to defaults** restores the stock theme and clears the saved overrides.
- Switching theme (Glass/Minimal/Synthwave) while the panel is open retargets the live bar and rebuilds the controls (no demo cycle); switching with the panel closed still plays the one-shot demo preview.
- **Close** dismisses the live bar; the Control Center stays open; the app doesn't exit.
- Reboot once: the real boot overlay shows the saved customizations and otherwise behaves as before.

- [ ] **Step 8: Commit**

```bash
git add src/control/control.ts
git commit -m "feat(control): stream Customize edits to the live preview overlay"
```

---

## Self-Review

**Spec coverage (against `2026-06-24-per-theme-customization-design.md`):**
- Manifest range metadata (min/max/step/unit) → Task 3 (types + manifests).
- Color util (swatch+alpha ⇄ css), pure + tested → Task 2.
- Customize panel auto-generated from manifest (color+alpha / length slider / shimmer toggle), Save/Reset → Task 3.
- Live overlay mode `?preview=live` (representative static bar + steady glow + `preview-params` listener) → Task 4.
- Live channel: `open_live_preview`/`close_live_preview` commands + debounced `emit` from the panel + theme-switch routing → Tasks 4 (commands/overlay) + 5 (wiring).
- Persistence: `Config.theme_overrides` + `set_theme_overrides`, applied at boot/demo/live → Task 1 (+ Task 4 applies it in `runLive`).
- Testing: color round-trips (Task 2), config round-trip + old-config (Task 1), end-to-end manual (Task 5). Matches the spec's testing section.
- Out-of-scope (sharing/import-export, L2 animations, presets) → not present. Correct.

**Placeholder scan:** none — every code step is complete. Task 3 Step 2's `<existing>` is an explicit instruction to copy each theme's current default (the three defaults are enumerated), not a placeholder left in code.

**Type consistency:** `parseColor`/`formatColor` signatures identical across `color.ts` (Task 2), its test (Task 2), and the panel (Task 3). `ThemeParam`'s new optional `min/max/step/unit` used in Task 3 match the Task 3 Step 1 definition. `set_theme_overrides(theme, overrides)` matches between `commands.rs` (Task 1), the handler registration (Task 1), and the `invoke("set_theme_overrides", { theme, overrides })` call sites (Task 3). `open_live_preview`/`close_live_preview` match between `commands.rs` (Task 4), registration (Task 4), and the `invoke` calls (Task 5). The `preview-params` event shape `{ theme: string; overrides: Record<string,string> }` is identical between the emitter (`control.ts` Task 5) and the listener (`main.ts` `runLive`, Task 4). `Config.theme_overrides` is consistent across Rust (Task 1), the TS type (Task 1), and every reader (`main.ts` boot/demo/live, `control.ts`). `paintRepresentative`/`CANNED_APPS` match between `live.ts`/`preview.ts` (Task 4) and `runLive` (Task 4). The panel reuses the existing `activeTheme`/`renderThemeButtons`/`selectTheme`/`invoke` symbols from the theme-buttons code (Tasks 3/5 explicitly reuse, not redeclare).
