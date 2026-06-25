# Phase 2B (slice) — Behavior Settings + Control Center Reskin Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make every Phase-2B behavior option real and editable, and reorganize the Control Center into a sidebar-navigated, dark, rounded window.

**Architecture:** Backend-logic-first. Pure helpers (placement rect, compression name-visibility, behavior-settings application) are written test-first in Rust/TS, then wired into the overlay and a new persistence command. The frontend `control.ts` is split into a nav shell + per-section modules, the markup becomes a sidebar layout, and a new Behavior section drives the persistence command. The loading-bar overlay honors the placement/compression/enable config the panel writes.

**Tech Stack:** Tauri v2 (Rust + WebView2), `winreg` (unused here), vanilla TypeScript + Vite, Vitest + `cargo test`. Tauri 2.11.3 `Monitor::work_area()` provides the work-area rect (no Win32 needed).

## Global Constraints

- **No new dependencies** (Rust or npm). Icons are inline SVG.
- **Config back-compat:** `Config` has struct-level `#[serde(default)]`; the manual `impl Default` must initialize new fields, and old config files must still load. Unknown enum strings (`bar_anchor`, `bar_bounds`, `compression_mode`, `post_boot`, `close_action`) must fall back to the default, never break the bar.
- **Overlay windows build OFF the main thread** (WebView2 STA deadlocks on the main thread). This slice does not build windows at runtime, but never move window construction onto the main thread.
- **Reuse the single `"overlay"` window label.** Placement changes `position_and_show_overlay`, not the window identity.
- **The loading-bar theme contract is untouched.** Control-Center chrome (the `--cc-*` palette) is separate from the bar's `--bar-*`/`--seg-*` theme variables.
- **Behavior-preserving refactor:** when `control.ts` is split into modules, the moved appearance/manager/onboarding logic must behave identically — relocation, not rewrite.
- Rust build/tests: `cargo build --manifest-path "src-tauri/Cargo.toml"` / `cargo test --manifest-path "src-tauri/Cargo.toml" --lib`. TS: `npm run build` / `npm test`.
- Release / final check: `npm run tauri build` — **kill any running resident instance first** (`taskkill /F /IM startup-loading-bar.exe`); it locks the exe. Don't pipe the build through `tail`. If `src-tauri/Cargo.toml` shows modified after a build (CRLF artifact), `git checkout -- src-tauri/Cargo.toml`; never stage it.

---

### Task 1: Config placement fields

**Files:**
- Modify: `src-tauri/src/config.rs` (3 fields + Default + tests)

**Interfaces:**
- Produces: `Config.bar_anchor: String` (`"top"`/`"bottom"`, default `"top"`), `Config.bar_offset_px: u32` (default `50`), `Config.bar_bounds: String` (`"work-area"`/`"full-monitor"`, default `"work-area"`).

- [ ] **Step 1: Add the fields to the struct**

In `config.rs`, add to `struct Config` after `hidden_apps`:

```rust
    /// Loading-bar vertical anchor: "top" or "bottom" edge of the placement area.
    pub bar_anchor: String,
    /// Gap in physical px between the anchored edge and the bar.
    pub bar_offset_px: u32,
    /// Placement area: "work-area" (excludes the taskbar) or "full-monitor".
    pub bar_bounds: String,
```

- [ ] **Step 2: Initialize them in `impl Default`**

In `impl Default for Config`, after `hidden_apps: Vec::new(),`:

```rust
            bar_anchor: "top".to_string(),
            bar_offset_px: 50,
            bar_bounds: "work-area".to_string(),
```

- [ ] **Step 3: Add tests**

Add to the `tests` module:

```rust
    #[test]
    fn placement_defaults_are_sensible() {
        let c = Config::default();
        assert_eq!(c.bar_anchor, "top");
        assert_eq!(c.bar_offset_px, 50);
        assert_eq!(c.bar_bounds, "work-area");
    }

    #[test]
    fn round_trips_placement_fields() {
        let c = Config { bar_anchor: "bottom".into(), bar_offset_px: 24, bar_bounds: "full-monitor".into(), ..Config::default() };
        let s = toml::to_string(&c).unwrap();
        let back: Config = toml::from_str(&s).unwrap();
        assert_eq!(back, c);
    }

    #[test]
    fn old_config_loads_with_placement_defaults() {
        let back: Config = toml::from_str("theme = \"glass\"").unwrap();
        assert_eq!(back.bar_anchor, "top");
        assert_eq!(back.bar_offset_px, 50);
        assert_eq!(back.bar_bounds, "work-area");
    }
```

- [ ] **Step 4: Build + test**

Run: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib config`
Expected: PASS (compiles with the new fields; all config tests green).

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/config.rs
git commit -m "feat(config): loading-bar placement fields (anchor/offset/bounds)"
```

---

### Task 2: Placement positioning helper + wiring (TDD)

**Files:**
- Modify: `src-tauri/src/commands.rs` (pure `overlay_rect` + `parse_anchor`/`parse_bounds` + tests; rewrite `position_and_show_overlay`)
- Modify: `src/engine/bar.css` (anchor the bar via CSS vars)
- Modify: `src/main.ts` (apply placement from config in all overlay paths)
- Modify: `src/engine/render.ts` (extend the `Config` interface)

**Interfaces:**
- Consumes: `Config.bar_anchor`/`bar_offset_px`/`bar_bounds` (Task 1), `tauri::window::Monitor::work_area()` → `&PhysicalRect { position: PhysicalPosition<i32>, size: PhysicalSize<u32> }`.
- Produces: `pub fn overlay_rect(monitor_pos: (i32,i32), monitor_size: (u32,u32), work_pos: (i32,i32), work_size: (u32,u32), anchor: Anchor, bounds: Bounds, offset_px: u32) -> (i32,i32,u32,u32)` returning `(x, y, width, height)`; enums `Anchor { Top, Bottom }`, `Bounds { WorkArea, FullMonitor }`. Frontend `applyPlacement(cfg)` sets `--bar-offset` and the `anchor-bottom` body class.

- [ ] **Step 1: Write the failing Rust test**

Add to the `tests` module in `commands.rs` (it already has `use super::*;`):

```rust
    #[test]
    fn overlay_rect_top_work_area_pins_to_work_top() {
        // Monitor 1920x1080 at origin; taskbar 40px tall at the bottom → work area 1920x1040.
        let (x, y, w, h) = overlay_rect((0, 0), (1920, 1080), (0, 0), (1920, 1040), Anchor::Top, Bounds::WorkArea, 50);
        assert_eq!((x, y, w), (0, 0, 1920)); // pinned to work-area top
        assert_eq!(h, 50 + 140);             // offset + BAND
    }

    #[test]
    fn overlay_rect_bottom_work_area_clears_taskbar() {
        // Bottom anchor in the work area: window's bottom aligns to the work-area
        // bottom (1040), NOT the monitor bottom (1080) — so it sits above the taskbar.
        let (_x, y, _w, h) = overlay_rect((0, 0), (1920, 1080), (0, 0), (1920, 1040), Anchor::Bottom, Bounds::WorkArea, 16);
        assert_eq!(h, 16 + 140);
        assert_eq!(y, 1040 - (16 + 140) as i32); // bottom edge == 1040 (work-area bottom)
    }

    #[test]
    fn overlay_rect_bottom_full_monitor_uses_screen_edge() {
        let (_x, y, _w, h) = overlay_rect((0, 0), (1920, 1080), (0, 0), (1920, 1040), Anchor::Bottom, Bounds::FullMonitor, 16);
        assert_eq!(y, 1080 - h as i32); // bottom edge == 1080 (monitor bottom)
    }

    #[test]
    fn parse_anchor_and_bounds_fall_back_to_defaults() {
        assert_eq!(parse_anchor("bottom"), Anchor::Bottom);
        assert_eq!(parse_anchor("nonsense"), Anchor::Top);
        assert_eq!(parse_bounds("full-monitor"), Bounds::FullMonitor);
        assert_eq!(parse_bounds("nonsense"), Bounds::WorkArea);
    }
```

- [ ] **Step 2: Run the test to verify it fails**

Run: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib overlay_rect`
Expected: FAIL — `overlay_rect`/`Anchor`/`Bounds`/`parse_anchor`/`parse_bounds` not defined.

- [ ] **Step 3: Implement the pure helper**

In `commands.rs`, above `position_and_show_overlay`:

```rust
/// Vertical edge the bar anchors to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Anchor { Top, Bottom }
/// Whether placement uses the taskbar-excluding work area or the full monitor.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Bounds { WorkArea, FullMonitor }

pub fn parse_anchor(s: &str) -> Anchor {
    if s == "bottom" { Anchor::Bottom } else { Anchor::Top }
}
pub fn parse_bounds(s: &str) -> Bounds {
    if s == "full-monitor" { Bounds::FullMonitor } else { Bounds::WorkArea }
}

/// Physical-pixel rect (x, y, width, height) for the overlay window. The window
/// spans the full width of the chosen area and is exactly tall enough for the
/// bar plus completion chip; the bar itself is offset from the anchored edge in
/// CSS. Bottom anchor pins the window's bottom to the area's bottom edge, so
/// "work-area + bottom" sits above the taskbar automatically.
pub fn overlay_rect(
    monitor_pos: (i32, i32),
    monitor_size: (u32, u32),
    work_pos: (i32, i32),
    work_size: (u32, u32),
    anchor: Anchor,
    bounds: Bounds,
    offset_px: u32,
) -> (i32, i32, u32, u32) {
    const BAND: u32 = 140; // room for the 68px bar + completion chip/glow
    let (rx, ry, rw, rh) = match bounds {
        Bounds::WorkArea => (work_pos.0, work_pos.1, work_size.0, work_size.1),
        Bounds::FullMonitor => (monitor_pos.0, monitor_pos.1, monitor_size.0, monitor_size.1),
    };
    let height = offset_px + BAND;
    let y = match anchor {
        Anchor::Top => ry,
        Anchor::Bottom => ry + rh as i32 - height as i32,
    };
    (rx, y, rw, height)
}
```

- [ ] **Step 4: Run the test to verify it passes**

Run: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib overlay_rect`
Expected: PASS (4 tests).

- [ ] **Step 5: Rewrite `position_and_show_overlay` to use config + work area**

Replace the body of `position_and_show_overlay` (keep the signature) with:

```rust
pub fn position_and_show_overlay(win: &tauri::WebviewWindow) {
    let _ = win.set_ignore_cursor_events(true); // click-through
    let cfg = crate::config::Config::load();
    if let Ok(Some(monitor)) = win.current_monitor() {
        let ms = monitor.size();
        let mp = monitor.position();
        let wa = monitor.work_area();
        let (x, y, w, h) = overlay_rect(
            (mp.x, mp.y),
            (ms.width, ms.height),
            (wa.position.x, wa.position.y),
            (wa.size.width, wa.size.height),
            parse_anchor(&cfg.bar_anchor),
            parse_bounds(&cfg.bar_bounds),
            cfg.bar_offset_px,
        );
        let _ = win.set_size(tauri::PhysicalSize { width: w, height: h });
        let _ = win.set_position(tauri::PhysicalPosition { x, y });
    }
    let _ = win.show();
}
```

- [ ] **Step 6: Anchor the bar via CSS vars (`bar.css`)**

In `src/engine/bar.css`, change the `#bar` rule's positioning. Replace `top: 50px;` in the `#bar { … }` block with `top: var(--bar-offset, 50px);` and add an anchor-bottom override + chip override after the `#bar { … }` block:

```css
body.anchor-bottom #bar { top: auto; bottom: var(--bar-offset, 50px); }
```

And in the `#chip` rule, replace `top: 50px;` with `top: var(--bar-offset, 50px);` then add:

```css
body.anchor-bottom #chip { top: auto; bottom: var(--bar-offset, 50px); }
```

- [ ] **Step 7: Extend the TS `Config` interface (`render.ts`)**

In `src/engine/render.ts`, add to the `Config` interface (after `compression_mode`):

```ts
  bar_anchor: string;
  bar_offset_px: number;
  bar_bounds: string;
  post_boot: string;
  close_action: string;
```

- [ ] **Step 8: Apply placement in all overlay paths (`main.ts`)**

In `src/main.ts`, add this helper near the top (after the imports):

```ts
/** Apply the bar's in-window vertical placement (anchor + offset) from config.
 *  The Rust side positions the WINDOW to the right monitor edge; this positions
 *  the BAR within that window. */
function applyPlacement(cfg: Config) {
  document.documentElement.style.setProperty("--bar-offset", `${cfg.bar_offset_px}px`);
  document.body.classList.toggle("anchor-bottom", cfg.bar_anchor === "bottom");
}
```

Then call `applyPlacement(cfg);` immediately after each `applyTheme(...)` call — there are three: in `main()` (boot path), in `runLive()`, and in `runDemo()`.

- [ ] **Step 9: Build + test**

Run: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib` → all pass.
Run: `npm run build` → tsc + vite clean. `npm test` → green.

- [ ] **Step 10: Commit**

```bash
git add src-tauri/src/commands.rs src/engine/bar.css src/main.ts src/engine/render.ts
git commit -m "feat(overlay): honor placement (anchor/offset/work-area) via overlay_rect"
```

---

### Task 3: Compression modes honored in the renderer (TDD)

**Files:**
- Create: `src/engine/compression.ts` (pure `showName`)
- Create: `src/engine/compression.test.ts`
- Modify: `src/engine/render.ts` (store the name node + compression mode; apply in `paint`)
- Modify: `src/main.ts` (pass `cfg.compression_mode` in all three paths)

**Interfaces:**
- Produces: `showName(mode: CompressionMode, segmentWidth: number, isCurrent: boolean): boolean`; `type CompressionMode = "current-keeps-name" | "truncate-then-hide-all" | "always-icon-only"`. `BarRenderer.setCompressionMode(mode: string): void`.
- Consumes: `Config.compression_mode` (already in the TS `Config` interface and Rust config).

- [ ] **Step 1: Write the failing test (`compression.test.ts`)**

```ts
import { describe, it, expect } from "vitest";
import { showName } from "./compression";

describe("showName", () => {
  it("current-keeps-name: hides non-current names when narrow, keeps the current one", () => {
    expect(showName("current-keeps-name", 40, false)).toBe(false); // narrow, not current
    expect(showName("current-keeps-name", 40, true)).toBe(true);   // narrow, current keeps name
    expect(showName("current-keeps-name", 120, false)).toBe(true); // wide enough
  });

  it("truncate-then-hide-all: hides every name when narrow, including the current", () => {
    expect(showName("truncate-then-hide-all", 40, true)).toBe(false);
    expect(showName("truncate-then-hide-all", 120, false)).toBe(true);
  });

  it("always-icon-only: names only when not compressed", () => {
    expect(showName("always-icon-only", 120, true)).toBe(true);  // not compressed
    expect(showName("always-icon-only", 80, true)).toBe(false);  // compressed → icon only
  });

  it("unknown mode falls back to current-keeps-name behavior", () => {
    expect(showName("bogus" as any, 40, true)).toBe(true);
    expect(showName("bogus" as any, 40, false)).toBe(false);
  });
});
```

- [ ] **Step 2: Run it to verify it fails**

Run: `npm test -- compression`
Expected: FAIL — `./compression` module / `showName` not found.

- [ ] **Step 3: Implement `compression.ts`**

```ts
export type CompressionMode =
  | "current-keeps-name"
  | "truncate-then-hide-all"
  | "always-icon-only";

/** Below this segment width, names hide in the truncate-then-hide modes. */
const HIDE_BELOW = 56;
/** Segment width at/below which the bar is "compressed" (matches bar.css). */
const COMPRESSED_BELOW = 90;

/** Whether a segment renders its name (vs. icon-only) given the compression
 *  mode, the segment's px width, and whether it is the currently-loading one.
 *  Truncation of a shown-but-narrow name is handled by CSS. Pure. */
export function showName(
  mode: CompressionMode,
  segmentWidth: number,
  isCurrent: boolean,
): boolean {
  switch (mode) {
    case "always-icon-only":
      return segmentWidth >= COMPRESSED_BELOW;
    case "truncate-then-hide-all":
      return segmentWidth >= HIDE_BELOW;
    case "current-keeps-name":
    default:
      return isCurrent || segmentWidth >= HIDE_BELOW;
  }
}
```

- [ ] **Step 4: Run it to verify it passes**

Run: `npm test -- compression`
Expected: PASS (4 assertions/groups).

- [ ] **Step 5: Wire the mode into the renderer (`render.ts`)**

Add the import at the top of `render.ts`:

```ts
import { showName, type CompressionMode } from "./compression";
```

Change the `SegNode` interface to keep the name node:

```ts
interface SegNode { el: HTMLElement; img: HTMLImageElement; nm: HTMLElement; }
```

Add a field + setter to `BarRenderer` (place the field with the other private fields, the setter near `setApps`):

```ts
  private compressionMode: CompressionMode = "current-keeps-name";

  setCompressionMode(mode: string) { this.compressionMode = mode as CompressionMode; }
```

In `buildNodes`, capture the name node when it's created — change the existing `nm` block so the node is stored:

```ts
      const nm = document.createElement("span");
      nm.className = "nm";
      nm.textContent = app.name;
      el.appendChild(nm);
      this.bar.appendChild(el);
      this.nodes.set(app.id, { el, img, nm });
```

In `paint`, after setting `node.el.style.width` / `transform`, apply name visibility:

```ts
      const isCurrent = state === "current";
      node.nm.style.display = showName(this.compressionMode, this.segW, isCurrent) ? "" : "none";
```

- [ ] **Step 6: Pass the mode from config (`main.ts`)**

In `src/main.ts`, call `renderer.setCompressionMode(cfg.compression_mode);` right before each `renderer.setApps(apps)` / `paintRepresentative(...)` call — in `main()` (boot), `runDemo()`, and `runLive()`. (In `runLive`, call it before `paintRepresentative(renderer, apps)`.)

- [ ] **Step 7: Build + test**

Run: `npm test` → green (incl. compression). `npm run build` → clean.

- [ ] **Step 8: Commit**

```bash
git add src/engine/compression.ts src/engine/compression.test.ts src/engine/render.ts src/main.ts
git commit -m "feat(overlay): honor compression_mode (name visibility) in the renderer"
```

---

### Task 4: Enable gate at boot

**Files:**
- Modify: `src-tauri/src/lib.rs` (gate overlay show + monitor on `Config.enabled`)

**Interfaces:**
- Consumes: `Config.enabled` (existing), `position_and_show_overlay` (Task 2), `crate::launch::sync`.

- [ ] **Step 1: Gate the overlay show in `setup`**

In `lib.rs`, the boot branch currently shows the overlay unconditionally:

```rust
            if let Some(win) = app.get_webview_window("overlay") {
                crate::commands::position_and_show_overlay(&win);
            }
```

Wrap it in an enable check (read config once here):

```rust
            let bar_enabled = crate::config::Config::load().enabled;
            if bar_enabled {
                if let Some(win) = app.get_webview_window("overlay") {
                    crate::commands::position_and_show_overlay(&win);
                }
            }
```

- [ ] **Step 2: Gate the readiness monitor in the worker thread**

In the `std::thread::spawn(move || { … })` closure that loads config and runs the monitor, keep `launch::sync` (run-at-login must still work so the resident tray can auto-start) but skip the monitor when disabled. After `crate::launch::sync(cfg.run_at_login);`, add an early return:

```rust
                crate::launch::sync(cfg.run_at_login);

                if !cfg.enabled {
                    // Loading bar disabled: stay resident for the tray, but don't
                    // enumerate apps, run the monitor, or record boot history.
                    return;
                }
```

(The `cfg` in that closure is already loaded via `crate::config::Config::load()`.)

- [ ] **Step 3: Build**

Run: `cargo build --manifest-path "src-tauri/Cargo.toml"` → clean (no warnings about unused).

- [ ] **Step 4: Manual sanity (deferred to Task 8 end-to-end, noted here)**

This is boot-path wiring; it is verified end-to-end in Task 8's manual pass (toggle the bar off → next launch shows no overlay; on → overlay returns). No unit test (the decision is a single `cfg.enabled` read; the gated effects are window/thread side effects).

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/lib.rs
git commit -m "feat(overlay): gate the loading bar + monitor on Config.enabled"
```

---

### Task 5: `set_behavior_settings` command (pure apply + thin command)

**Files:**
- Modify: `src-tauri/src/commands.rs` (`BehaviorSettings`, pure `apply_behavior_settings`, command, tests)
- Modify: `src-tauri/src/lib.rs` (register the command)

**Interfaces:**
- Produces: `#[tauri::command] set_behavior_settings(settings: BehaviorSettings) -> Result<(), String>`; pure `apply_behavior_settings(cfg: Config, s: BehaviorSettings) -> Config`. `BehaviorSettings` fields: `enabled: bool`, `run_at_login: bool`, `confirmation_linger_secs: u64`, `compression_mode: String`, `post_boot: String`, `close_action: String`, `bar_anchor: String`, `bar_offset_px: u32`, `bar_bounds: String`.
- Consumes: `Config` (Task 1 fields), the enum-normalization rules from the Global Constraints.

- [ ] **Step 1: Write the failing test**

Add to the `tests` module in `commands.rs`:

```rust
    #[test]
    fn apply_behavior_settings_sets_fields_and_normalizes_enums() {
        let cfg = Config::default();
        let s = BehaviorSettings {
            enabled: false,
            run_at_login: false,
            confirmation_linger_secs: 9,
            compression_mode: "always-icon-only".into(),
            post_boot: "tray".into(),
            close_action: "exit".into(),
            bar_anchor: "bottom".into(),
            bar_offset_px: 24,
            bar_bounds: "full-monitor".into(),
        };
        let out = apply_behavior_settings(cfg, s);
        assert_eq!(out.enabled, false);
        assert_eq!(out.confirmation_linger_secs, 9);
        assert_eq!(out.compression_mode, "always-icon-only");
        assert_eq!(out.post_boot, "tray");
        assert_eq!(out.close_action, "exit");
        assert_eq!(out.bar_anchor, "bottom");
        assert_eq!(out.bar_offset_px, 24);
        assert_eq!(out.bar_bounds, "full-monitor");
    }

    #[test]
    fn apply_behavior_settings_rejects_unknown_enum_values() {
        let s = BehaviorSettings {
            enabled: true,
            run_at_login: true,
            confirmation_linger_secs: 5,
            compression_mode: "bogus".into(),
            post_boot: "bogus".into(),
            close_action: "bogus".into(),
            bar_anchor: "bogus".into(),
            bar_offset_px: 50,
            bar_bounds: "bogus".into(),
        };
        let out = apply_behavior_settings(Config::default(), s);
        // Unknown enum strings fall back to defaults; the bar can never be wedged.
        assert_eq!(out.compression_mode, "current-keeps-name");
        assert_eq!(out.post_boot, "show");
        assert_eq!(out.close_action, "minimize");
        assert_eq!(out.bar_anchor, "top");
        assert_eq!(out.bar_bounds, "work-area");
    }

    #[test]
    fn apply_behavior_settings_preserves_unrelated_fields() {
        let mut cfg = Config::default();
        cfg.theme = "synthwave".into();
        cfg.hidden_apps.push("c:\\a\\x.exe".into());
        let s = BehaviorSettings {
            enabled: true, run_at_login: true, confirmation_linger_secs: 5,
            compression_mode: "current-keeps-name".into(), post_boot: "show".into(),
            close_action: "minimize".into(), bar_anchor: "top".into(),
            bar_offset_px: 50, bar_bounds: "work-area".into(),
        };
        let out = apply_behavior_settings(cfg, s);
        assert_eq!(out.theme, "synthwave");
        assert_eq!(out.hidden_apps, vec!["c:\\a\\x.exe".to_string()]);
    }
```

- [ ] **Step 2: Run it to verify it fails**

Run: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib apply_behavior_settings`
Expected: FAIL — `BehaviorSettings`/`apply_behavior_settings` not defined.

- [ ] **Step 3: Implement the struct + pure apply + command**

In `commands.rs`, above the `#[cfg(test)]` module. (`Config` is already imported.)

```rust
/// The behavior + placement subset the Control Center's Behavior panel writes.
/// Deserialized from the frontend; every enum field is normalized on apply.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct BehaviorSettings {
    pub enabled: bool,
    pub run_at_login: bool,
    pub confirmation_linger_secs: u64,
    pub compression_mode: String,
    pub post_boot: String,
    pub close_action: String,
    pub bar_anchor: String,
    pub bar_offset_px: u32,
    pub bar_bounds: String,
}

fn norm(value: &str, allowed: &[&str], default: &str) -> String {
    if allowed.contains(&value) { value.to_string() } else { default.to_string() }
}

/// Overwrite only the behavior/placement fields of `cfg` from `s`, normalizing
/// every enum string to a known value (unknown → default). Pure; theme,
/// overrides, name/hidden, and onboarded are untouched.
pub fn apply_behavior_settings(mut cfg: Config, s: BehaviorSettings) -> Config {
    cfg.enabled = s.enabled;
    cfg.run_at_login = s.run_at_login;
    cfg.confirmation_linger_secs = s.confirmation_linger_secs;
    cfg.compression_mode = norm(
        &s.compression_mode,
        &["current-keeps-name", "truncate-then-hide-all", "always-icon-only"],
        "current-keeps-name",
    );
    cfg.post_boot = norm(&s.post_boot, &["show", "tray"], "show");
    cfg.close_action = norm(&s.close_action, &["minimize", "exit"], "minimize");
    cfg.bar_anchor = norm(&s.bar_anchor, &["top", "bottom"], "top");
    cfg.bar_offset_px = s.bar_offset_px;
    cfg.bar_bounds = norm(&s.bar_bounds, &["work-area", "full-monitor"], "work-area");
    cfg
}

/// Persist the behavior + placement settings (load → apply → save). Leaves
/// theme/customization/manager fields intact.
#[tauri::command]
pub fn set_behavior_settings(settings: BehaviorSettings) -> Result<(), String> {
    let cfg = apply_behavior_settings(Config::load(), settings);
    cfg.save().map_err(|e| e.to_string())
}
```

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib apply_behavior_settings`
Expected: PASS (3 tests).

- [ ] **Step 5: Register the command (`lib.rs`)**

Add `commands::set_behavior_settings,` to the `generate_handler!` macro (e.g. after `commands::set_theme_overrides,`).

- [ ] **Step 6: Build + test**

Run: `cargo build --manifest-path "src-tauri/Cargo.toml"` → clean. `cargo test --manifest-path "src-tauri/Cargo.toml" --lib` → all pass.

- [ ] **Step 7: Commit**

```bash
git add src-tauri/src/commands.rs src-tauri/src/lib.rs
git commit -m "feat(config): set_behavior_settings command (normalized behavior subset)"
```

---

### Task 6: Control Center — sidebar shell + module refactor (behavior-preserving)

**Files:**
- Modify: `control.html` (sidebar nav + content panels skeleton)
- Create: `src/control/icons.ts` (inline-SVG icon helper)
- Create: `src/control/shell.ts` (nav + section switching)
- Create: `src/control/sections/appearance.ts` (moved verbatim from `control.ts`)
- Create: `src/control/sections/startup-links.ts` (moved verbatim)
- Create: `src/control/sections/startup-manager.ts` (moved verbatim)
- Create: `src/control/sections/onboarding.ts` (moved verbatim)
- Create: `src/control/shell.test.ts`
- Modify: `src/control/control.ts` (becomes a thin entry that mounts shell + sections)

**Interfaces:**
- Produces: `icon(name: "appearance" | "startup" | "manager" | "behavior" | "info"): SVGElement`; `mountShell(sections: SectionDef[]): void` where `SectionDef = { id: string; label: string; icon: SVGElement; mount: (panel: HTMLElement) => void }`; each section module exports `mount(panel: HTMLElement): void`.
- Consumes: existing commands (`open_system_target`, `preview_overlay`, `set_theme`, `set_theme_overrides`, `get_config`, `list_startup_entries`, `set_startup_name`, `set_startup_hidden`, `set_startup_enabled`, `open_live_preview`, `close_live_preview`, `complete_onboarding`) and `preview-params`/`show-onboarding` events — all unchanged.

> **Refactor rule:** move the existing logic from `control.ts` into the section modules with NO behavior change. The only new code is the shell (nav + panel show/hide) and the icon helper. Each section's DOM ids stay the same so its logic and CSS keep working; the section just renders into its assigned panel container instead of the flat page.

- [ ] **Step 1: Restructure `control.html` into a sidebar + panels**

Replace the `<main id="app">…</main>` block's section cards (Startup, Startup Manager, Appearance) with a sidebar + content shell. Keep the onboarding overlay block as-is at the end of `<main>`. New structure:

```html
    <main id="app">
      <nav id="sidebar">
        <div class="brand">Startup Loading Bar</div>
        <ul id="nav-list"></ul>
        <div class="nav-foot"><button id="nav-about" class="nav-item">About</button></div>
      </nav>
      <div id="content">
        <section class="panel" data-panel="appearance"></section>
        <section class="panel" data-panel="startup"></section>
        <section class="panel" data-panel="manager"></section>
        <section class="panel" data-panel="behavior"></section>
        <section class="panel" data-panel="about" hidden>
          <h2>About</h2>
          <p class="muted">Startup Loading Bar — a lightweight overlay that shows when your PC has finished starting up.</p>
        </section>
      </div>
      <div id="onboarding" class="ob-overlay" aria-hidden="true"> … keep existing onboarding markup unchanged … </div>
    </main>
```

(The `behavior` panel stays empty until Task 8; the nav list + icons are built in JS so a new section is one array entry.)

- [ ] **Step 2: Add the icon helper (`src/control/icons.ts`)**

Inline SVG, no dependency. Simple geometric glyphs (recognizable, valid markup):

```ts
const SVG_NS = "http://www.w3.org/2000/svg";

function svg(paths: string): SVGElement {
  const el = document.createElementNS(SVG_NS, "svg");
  el.setAttribute("viewBox", "0 0 24 24");
  el.setAttribute("width", "18");
  el.setAttribute("height", "18");
  el.setAttribute("fill", "none");
  el.setAttribute("stroke", "currentColor");
  el.setAttribute("stroke-width", "2");
  el.setAttribute("stroke-linecap", "round");
  el.setAttribute("stroke-linejoin", "round");
  el.innerHTML = paths;
  return el;
}

const ICONS: Record<string, string> = {
  // palette-ish: a circle + dots
  appearance: '<circle cx="12" cy="12" r="9"/><circle cx="9" cy="9" r="1.2"/><circle cx="15" cy="9" r="1.2"/><circle cx="9.5" cy="15" r="1.2"/>',
  // list / startup entries
  startup: '<line x1="8" y1="6" x2="20" y2="6"/><line x1="8" y1="12" x2="20" y2="12"/><line x1="8" y1="18" x2="20" y2="18"/><circle cx="4" cy="6" r="1"/><circle cx="4" cy="12" r="1"/><circle cx="4" cy="18" r="1"/>',
  // manager / toggle
  manager: '<rect x="3" y="7" width="18" height="10" rx="5"/><circle cx="8" cy="12" r="3"/>',
  // behavior / sliders
  behavior: '<line x1="4" y1="8" x2="20" y2="8"/><circle cx="9" cy="8" r="2"/><line x1="4" y1="16" x2="20" y2="16"/><circle cx="15" cy="16" r="2"/>',
  // info
  info: '<circle cx="12" cy="12" r="9"/><line x1="12" y1="11" x2="12" y2="16"/><circle cx="12" cy="8" r="0.8"/>',
};

export function icon(name: keyof typeof ICONS | string): SVGElement {
  return svg(ICONS[name] ?? ICONS.info);
}
```

- [ ] **Step 3: Add the shell (`src/control/shell.ts`)**

```ts
import { icon } from "./icons";

export interface SectionDef {
  id: string;
  label: string;
  iconName: string;
  mount: (panel: HTMLElement) => void;
}

/** Build the sidebar nav and show one panel at a time. The first section is
 *  active on load. Each section is mounted once into its panel. */
export function mountShell(sections: SectionDef[]) {
  const navList = document.getElementById("nav-list")!;
  const panels = new Map<string, HTMLElement>();
  for (const p of document.querySelectorAll<HTMLElement>("#content .panel")) {
    panels.set(p.dataset.panel!, p);
  }

  function activate(id: string) {
    for (const [pid, panel] of panels) panel.hidden = pid !== id;
    navList.querySelectorAll<HTMLElement>(".nav-item").forEach((b) =>
      b.classList.toggle("active", b.dataset.section === id)
    );
    document.getElementById("nav-about")!.classList.toggle("active", id === "about");
  }

  for (const s of sections) {
    const li = document.createElement("li");
    const btn = document.createElement("button");
    btn.className = "nav-item";
    btn.dataset.section = s.id;
    btn.append(icon(s.iconName), Object.assign(document.createElement("span"), { textContent: s.label }));
    btn.addEventListener("click", () => activate(s.id));
    li.appendChild(btn);
    navList.appendChild(li);

    const panel = panels.get(s.id);
    if (panel) s.mount(panel);
  }

  document.getElementById("nav-about")!.addEventListener("click", () => activate("about"));

  if (sections.length) activate(sections[0].id);
}
```

- [ ] **Step 4: Move each section into its module (verbatim logic)**

Create the four section modules, each exporting `mount(panel)`. Move the corresponding code out of `control.ts` unchanged, wrapping it so it builds its own DOM into `panel` (instead of relying on static HTML). The DOM ids each section already uses (e.g. `theme-buttons`, `preview-bar`, `customize*`, `sm-list`, `sm-allow-protected`, the `button[data-target]` startup buttons) must be reproduced inside the panel so the moved logic and existing CSS keep working.

`src/control/sections/startup-links.ts`:

```ts
import { invoke } from "@tauri-apps/api/core";

export function mount(panel: HTMLElement) {
  panel.innerHTML = `
    <h2>Startup</h2>
    <p class="muted">Manage what runs at startup. These open Windows' own settings.</p>
    <div class="actions">
      <button data-target="startup-apps">Startup Apps</button>
      <button data-target="startup-folder">Startup Folder</button>
      <button data-target="power">Power &amp; Sleep</button>
      <button data-target="power-classic">Classic Power Options</button>
    </div>`;
  panel.querySelectorAll<HTMLButtonElement>("button[data-target]").forEach((btn) => {
    btn.addEventListener("click", () => {
      invoke("open_system_target", { key: btn.dataset.target! }).catch((e) =>
        console.error("[control] open_system_target failed:", e)
      );
    });
  });
}
```

`src/control/sections/appearance.ts` — move the Appearance + Customize logic from `control.ts` (lines for `preview-bar`, `theme-buttons`/`selectTheme`/`renderThemeButtons`, the `get_config` theme bootstrap, and the entire Customize panel block) into a `mount(panel)` that first sets `panel.innerHTML` to the Appearance markup (the `<h2>Appearance</h2>`, theme row, preview button, customize button, and the `#customize` block exactly as in today's `control.html`), then runs the existing wiring unchanged.

`src/control/sections/startup-manager.ts` — move the entire `// ---- Startup Manager ----` block from `control.ts` into a `mount(panel)` that first sets `panel.innerHTML` to the manager markup (the `<h2>Startup Manager</h2>`, the `sm-allow-protected` label, and `<div id="sm-list" class="sm-list">`), then runs the existing wiring unchanged.

`src/control/sections/onboarding.ts` — move the onboarding wiring (the `show-onboarding` listener and the `ob-confirm` click handler) into `export function mountOnboarding()`. The onboarding overlay markup stays in `control.html`.

- [ ] **Step 5: Reduce `control.ts` to a thin entry point**

```ts
import "./control.css";
import { mountShell } from "./shell";
import { mountOnboarding } from "./sections/onboarding";
import * as appearance from "./sections/appearance";
import * as startupLinks from "./sections/startup-links";
import * as startupManager from "./sections/startup-manager";

mountShell([
  { id: "appearance", label: "Appearance", iconName: "appearance", mount: appearance.mount },
  { id: "startup", label: "Startup", iconName: "startup", mount: startupLinks.mount },
  { id: "manager", label: "Startup Manager", iconName: "manager", mount: startupManager.mount },
  // behavior section added in Task 8
]);

mountOnboarding();
```

- [ ] **Step 6: Add a shell section-switch test (`src/control/shell.test.ts`)**

```ts
import { describe, it, expect, beforeEach } from "vitest";
import { mountShell } from "./shell";

beforeEach(() => {
  document.body.innerHTML = `
    <nav id="sidebar"><ul id="nav-list"></ul>
      <div class="nav-foot"><button id="nav-about" class="nav-item"></button></div></nav>
    <div id="content">
      <section class="panel" data-panel="a"></section>
      <section class="panel" data-panel="b"></section>
    </div>`;
});

describe("mountShell", () => {
  it("activates the first section and switches on nav click", () => {
    mountShell([
      { id: "a", label: "A", iconName: "info", mount: (p) => (p.textContent = "A-body") },
      { id: "b", label: "B", iconName: "info", mount: (p) => (p.textContent = "B-body") },
    ]);
    const panelA = document.querySelector<HTMLElement>('[data-panel="a"]')!;
    const panelB = document.querySelector<HTMLElement>('[data-panel="b"]')!;
    expect(panelA.hidden).toBe(false);
    expect(panelB.hidden).toBe(true);

    const btnB = [...document.querySelectorAll<HTMLElement>(".nav-item")].find((b) => b.dataset.section === "b")!;
    btnB.click();
    expect(panelA.hidden).toBe(true);
    expect(panelB.hidden).toBe(false);
    expect(btnB.classList.contains("active")).toBe(true);
  });
});
```

- [ ] **Step 7: Build + test**

Run: `npm test` → green (incl. the shell test). `npm run build` → tsc + vite clean (multi-page build still emits `control.html`).

- [ ] **Step 8: Manual check**

`npm run tauri build` is NOT required here; instead verify in dev that the four nav items render, switching shows one panel at a time, and Appearance/Startup/Manager still work exactly as before (theme swap, preview, customize, rename/hide/enable). (Functional verification; the look is polished in Task 7.)

- [ ] **Step 9: Commit**

```bash
git add control.html src/control/icons.ts src/control/shell.ts src/control/shell.test.ts src/control/sections src/control/control.ts
git commit -m "refactor(control): sidebar shell + per-section modules (behavior-preserving)"
```

---

### Task 7: Dark rounded reskin (sidebar styling)

**Files:**
- Modify: `src/control/control.css` (sidebar layout + dark rounded aesthetic + nav active/hover states)

**Interfaces:**
- Consumes: the markup ids/classes from Task 6 (`#sidebar`, `#nav-list`, `.nav-item`, `#content`, `.panel`, `.brand`, `.nav-foot`). The existing `.card`/`.muted`/`.actions`/button/`.cust-*`/`.sm-*`/`.ob-*` rules stay (sections reuse them); this task adds the shell layout and refines the palette.

- [ ] **Step 1: Add the sidebar layout + chrome to `control.css`**

Keep the existing `:root` palette and component rules. Replace the old `#app { max-width: 760px; … }` rule and add the shell styling:

```css
#app { display: flex; min-height: 100vh; }

#sidebar {
  flex: 0 0 220px;
  background: var(--cc-bg);
  border-right: 1px solid var(--cc-border);
  display: flex; flex-direction: column;
  padding: 16px 12px;
}
.brand { font-size: 14px; font-weight: 700; padding: 6px 10px 16px; color: var(--cc-text); }
#nav-list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 4px; flex: 1 1 auto; }
.nav-foot { border-top: 1px solid var(--cc-border); padding-top: 8px; margin-top: 8px; }

.nav-item {
  display: flex; align-items: center; gap: 10px; width: 100%;
  background: transparent; border: 1px solid transparent; border-radius: 10px;
  padding: 9px 12px; color: var(--cc-muted); font: 600 13px "Segoe UI", system-ui, sans-serif;
  cursor: pointer; transition: background 0.15s, color 0.15s;
}
.nav-item:hover { background: var(--cc-surface); color: var(--cc-text); border-color: transparent; }
.nav-item.active { background: var(--cc-surface); color: var(--cc-text); border-color: var(--cc-border); }
.nav-item svg { flex: 0 0 auto; }

#content { flex: 1 1 auto; padding: 28px 32px; overflow-y: auto; max-width: 820px; }
.panel { display: block; }
.panel[hidden] { display: none; }
.panel h2 { font-size: 18px; margin: 0 0 4px; }
```

- [ ] **Step 2: Refine the rounded/dark surfaces**

Soften the shared surfaces so the panels read as one app (adjust these existing rules):

```css
.card { background: var(--cc-surface); border: 1px solid var(--cc-border); border-radius: 12px; padding: 16px 18px; margin-bottom: 14px; }
button { border-radius: 9px; }
.sm-row, .sm-name { border-radius: 9px; }
```

(If a section no longer wraps its content in `.card`, the panel `h2` + `.muted` + `.actions` still style correctly; cards remain available for grouped sub-blocks.)

- [ ] **Step 3: Build + visual check (dev)**

Run: `npm run build` → clean. In dev, confirm: sidebar on the left with icons + labels, the active item highlighted, content pane on the right, dark rounded surfaces, About at the bottom. Nothing functional changed.

- [ ] **Step 4: Commit**

```bash
git add src/control/control.css
git commit -m "feat(control): dark rounded sidebar-nav aesthetic"
```

---

### Task 8: Behavior panel + end-to-end

**Files:**
- Create: `src/control/sections/behavior.ts`
- Modify: `src/control/control.ts` (add the Behavior section to the shell array)
- Modify: `src/control/control.css` (behavior form rows — small additions)

**Interfaces:**
- Consumes: `get_config` (returns `Config` incl. Task-1 fields), `set_behavior_settings` (Task 5), `preview_overlay` (to reflect placement/compression). The `Config` TS interface (Task 2) carries `enabled`, `run_at_login`, `confirmation_linger_secs`, `compression_mode`, `post_boot`, `close_action`, `bar_anchor`, `bar_offset_px`, `bar_bounds`.
- Produces: `mount(panel: HTMLElement): void` for the `behavior` section.

> The panel reads current config once, renders controls, and on ANY change sends the FULL `BehaviorSettings` payload (all nine fields from the current control states) to `set_behavior_settings`. Placement/compression changes are reflected by clicking **Preview** (the existing demo overlay reads fresh config). Live streaming preview is intentionally NOT built this round (see spec §D).

- [ ] **Step 1: Implement the Behavior section (`behavior.ts`)**

```ts
import { invoke } from "@tauri-apps/api/core";
import type { Config } from "../../engine/render";

export function mount(panel: HTMLElement) {
  panel.innerHTML = `
    <h2>Behavior</h2>
    <p class="muted">How the loading bar and app behave. Changes save immediately; click Preview to see placement and compression.</p>
    <div class="card">
      <label class="bh-row"><input type="checkbox" id="bh-enabled" /> <span>Show the loading bar at startup</span></label>
      <label class="bh-row"><input type="checkbox" id="bh-run-at-login" /> <span>Run at login</span></label>
    </div>
    <div class="card">
      <div class="bh-field"><span class="bh-label">After the loading bar</span>
        <label><input type="radio" name="bh-post-boot" value="show" /> Show dashboard</label>
        <label><input type="radio" name="bh-post-boot" value="tray" /> Stay in tray</label>
      </div>
      <div class="bh-field"><span class="bh-label">When you click ✕</span>
        <label><input type="radio" name="bh-close" value="minimize" /> Minimize to tray</label>
        <label><input type="radio" name="bh-close" value="exit" /> Close the app</label>
      </div>
      <div class="bh-field"><span class="bh-label">Confirmation linger</span>
        <input type="range" id="bh-linger" min="1" max="15" step="1" />
        <span class="bh-out" id="bh-linger-out"></span>
      </div>
    </div>
    <div class="card">
      <div class="bh-field"><span class="bh-label">Compression</span>
        <select id="bh-compression">
          <option value="current-keeps-name">Current keeps its name</option>
          <option value="truncate-then-hide-all">Truncate then hide all</option>
          <option value="always-icon-only">Always icon-only past the cap</option>
        </select>
      </div>
      <div class="bh-field"><span class="bh-label">Placement</span>
        <select id="bh-anchor"><option value="top">Top</option><option value="bottom">Bottom</option></select>
        <input type="range" id="bh-offset" min="0" max="150" step="1" />
        <span class="bh-out" id="bh-offset-out"></span>
      </div>
      <div class="bh-field"><span class="bh-label">Bounds
          <span class="bh-info" title="Work area keeps the bar clear of the taskbar; full monitor uses the entire screen edge (useful if your taskbar auto-hides).">&#9432;</span>
        </span>
        <select id="bh-bounds"><option value="work-area">Work area</option><option value="full-monitor">Full monitor</option></select>
      </div>
      <div class="actions"><button id="bh-preview">Preview loading bar</button></div>
    </div>`;

  const $ = <T extends HTMLElement>(id: string) => panel.querySelector<T>(`#${id}`)!;
  const enabled = $("bh-enabled") as HTMLInputElement;
  const runAtLogin = $("bh-run-at-login") as HTMLInputElement;
  const linger = $("bh-linger") as HTMLInputElement;
  const lingerOut = $("bh-linger-out");
  const compression = $("bh-compression") as HTMLSelectElement;
  const anchor = $("bh-anchor") as HTMLSelectElement;
  const offset = $("bh-offset") as HTMLInputElement;
  const offsetOut = $("bh-offset-out");
  const bounds = $("bh-bounds") as HTMLSelectElement;

  function current() {
    return {
      enabled: enabled.checked,
      run_at_login: runAtLogin.checked,
      confirmation_linger_secs: parseInt(linger.value, 10),
      compression_mode: compression.value,
      post_boot: (panel.querySelector('input[name="bh-post-boot"]:checked') as HTMLInputElement).value,
      close_action: (panel.querySelector('input[name="bh-close"]:checked') as HTMLInputElement).value,
      bar_anchor: anchor.value,
      bar_offset_px: parseInt(offset.value, 10),
      bar_bounds: bounds.value,
    };
  }

  function save() {
    lingerOut.textContent = `${linger.value}s`;
    offsetOut.textContent = `${offset.value}px`;
    invoke("set_behavior_settings", { settings: current() }).catch((e) =>
      console.error("[control] set_behavior_settings failed:", e)
    );
  }

  // Populate from saved config, then wire change handlers.
  invoke<Config>("get_config").then((cfg) => {
    enabled.checked = cfg.enabled;
    runAtLogin.checked = cfg.run_at_login;
    linger.value = String(cfg.confirmation_linger_secs);
    lingerOut.textContent = `${cfg.confirmation_linger_secs}s`;
    compression.value = cfg.compression_mode;
    anchor.value = cfg.bar_anchor;
    offset.value = String(cfg.bar_offset_px);
    offsetOut.textContent = `${cfg.bar_offset_px}px`;
    bounds.value = cfg.bar_bounds;
    (panel.querySelector(`input[name="bh-post-boot"][value="${cfg.post_boot}"]`) as HTMLInputElement | null)?.setAttribute("checked", "");
    (panel.querySelector(`input[name="bh-close"][value="${cfg.close_action}"]`) as HTMLInputElement | null)?.setAttribute("checked", "");
    for (const el of panel.querySelectorAll("input, select")) {
      el.addEventListener("change", save);
      if (el instanceof HTMLInputElement && el.type === "range") el.addEventListener("input", save);
    }
  }).catch((e) => console.error("[control] get_config failed:", e));

  $("bh-preview").addEventListener("click", () => {
    invoke("preview_overlay").catch((e) => console.error("[control] preview_overlay failed:", e));
  });
}
```

- [ ] **Step 2: Register the Behavior section in `control.ts`**

Add the import and the section entry:

```ts
import * as behavior from "./sections/behavior";
```

and in the `mountShell([...])` array, after the manager entry:

```ts
  { id: "behavior", label: "Behavior", iconName: "behavior", mount: behavior.mount },
```

- [ ] **Step 3: Add behavior form styles (`control.css`)**

```css
.bh-row { display: flex; align-items: center; gap: 8px; padding: 6px 0; font-size: 14px; }
.bh-field { display: flex; align-items: center; flex-wrap: wrap; gap: 10px; padding: 8px 0; }
.bh-label { flex: 0 0 150px; color: var(--cc-muted); font-size: 13px; }
.bh-field label { display: inline-flex; align-items: center; gap: 6px; font-size: 13px; }
.bh-field select { background: #232b37; color: var(--cc-text); border: 1px solid var(--cc-border); border-radius: 8px; padding: 7px 10px; font: 600 13px "Segoe UI", system-ui, sans-serif; }
.bh-out { color: var(--cc-text); font-size: 12px; min-width: 40px; }
.bh-info { cursor: help; color: var(--cc-muted); }
```

- [ ] **Step 4: Build + test**

Run: `npm test` → green. `npm run build` → tsc + vite clean. `cargo test --manifest-path "src-tauri/Cargo.toml" --lib` → green.

- [ ] **Step 5: Release build**

Kill any resident instance first: `taskkill /F /IM startup-loading-bar.exe` (ignore "not found"). Then `npm run tauri build` → exit 0; exe produced. If `src-tauri/Cargo.toml` shows modified afterward, `git checkout -- src-tauri/Cargo.toml`.

- [ ] **Step 6: Manual end-to-end** (`& "src-tauri/target/release/startup-loading-bar.exe" --control`)

- Sidebar nav switches Appearance / Startup / Startup Manager / Behavior; dark rounded look; icons render; About at the bottom.
- **Behavior → Show the loading bar at startup** off → relaunch the app (or reboot): no overlay appears, tray still works; on → overlay returns.
- **Placement:** set **Bottom** + **Work area**, click **Preview** → the demo bar sits just above the taskbar; switch **Full monitor** → it uses the screen's bottom edge; adjust the **offset** slider → the gap changes on the next Preview.
- **Compression:** with a crowded bar (many startup apps, or the canned demo set), each mode visibly changes name visibility (current-keeps-name keeps the active label; truncate-then-hide-all drops all names when narrow; always-icon-only hides names once compressed).
- **Linger / run-at-login / post-boot / close-action** persist (reopen the Control Center → controls reflect saved values; the ✕ behavior and post-boot behavior match the chosen options).

- [ ] **Step 7: Commit**

```bash
git add src/control/sections/behavior.ts src/control/control.ts src/control/control.css
git commit -m "feat(control): Behavior panel (enable/placement/compression/linger + post-boot/close)"
```

---

## Self-Review

**Spec coverage (against `2026-06-25-phase-2b-behavior-and-control-center-design.md`):**
- Module split (shell + per-section) → Task 6. Sidebar nav layout → Tasks 6 (structure) + 7 (style). Dark rounded aesthetic + inline-SVG icons → Tasks 6 (icons) + 7 (CSS). Bottom-pinned About → Task 6/7.
- Behavior panel with all 7 controls → Task 8. Master enable gate → Task 4 (boot) + Task 8 (control). run-at-login / linger / post_boot / close_action surfaced → Task 8. Compression modes (3 variants, renderer) → Task 3. Placement (anchor + offset + work-area/full-monitor + ⓘ hover) → Task 2 (positioning) + Task 8 (controls/hover).
- Config additions (`bar_anchor`/`bar_offset_px`/`bar_bounds`), `enabled`/`compression_mode` now honored, lenient enum fallback → Tasks 1, 2, 3, 4, 5. `overlay_rect` pure helper → Task 2. `nameVisibility`/`showName` pure helper → Task 3. `set_behavior_settings` single command (pure `apply_behavior_settings`) → Task 5. Live preview via the existing Preview button (no live streaming) → Task 8 (matches spec §D's deferral).
- Testing: config round-trips (T1), `overlay_rect` cases incl. taskbar-clearance (T2), `showName` all modes + fallback (T3), `apply_behavior_settings` incl. enum fallback + field isolation (T5), shell section-switch (T6), manual end-to-end (T8).
- Out of scope (theme gallery, Retro pixel, horizontal nudge, multi-monitor, Phase 3) → correctly absent.

**Placeholder scan:** none — every step has concrete code/markup/commands. The only "filled in later" is the empty `behavior` panel in Task 6, which Task 8 populates (explicitly noted).

**Type consistency:** `overlay_rect(monitor_pos,(u32,u32),work_pos,(u32,u32),Anchor,Bounds,u32)->(i32,i32,u32,u32)`, `parse_anchor`/`parse_bounds`, `Anchor`/`Bounds` are defined and used only within Task 2. `BehaviorSettings`'s nine fields (Task 5) match `apply_behavior_settings`, the `set_behavior_settings` command arg, and the `current()` payload built in Task 8's `behavior.ts` one-to-one (`enabled`, `run_at_login`, `confirmation_linger_secs`, `compression_mode`, `post_boot`, `close_action`, `bar_anchor`, `bar_offset_px`, `bar_bounds`). The TS `Config` interface (Task 2) gains exactly the fields read by `applyPlacement` (Task 2), `setCompressionMode` source (Task 3), and `behavior.ts` (Task 8). `showName`/`CompressionMode` (Task 3) are consumed only by `render.ts`. `mountShell`/`SectionDef`/`icon`/section `mount(panel)` signatures (Task 6) match `control.ts`'s usage (Tasks 6 + 8) and `mountOnboarding` (Task 6). Command names match `generate_handler!` registrations: `set_behavior_settings` (Tasks 5/8); all reused commands already registered.
