# Phase 1C — Overlay Window + Glass Theme Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Show the detector's apps as a live, animated, segmented "Glass" pill in a transparent, always-on-top, click-through overlay positioned top-center, updating in real time from monitor events — including app icons.

**Architecture:** The Rust side starts the monitor on a background thread and forwards each `MonitorEvent` to the webview via Tauri's event system, plus a `get_startup_apps` command (with base64 PNG icons via the `systemicons` crate). The frontend is a single Glass theme module: pure, unit-tested width/compression logic (TypeScript + Vitest) feeding a renderer that draws the segmented pill and animates from event state.

**Tech Stack:** Tauri v2 (window config + events + commands), `systemicons` (exe→PNG), `base64`, frontend TypeScript + Vitest, CSS animations. Builds on 1A (detector) + 1B (monitor).

**Depends on:** Phase 1A, Phase 1B.

---

## File Structure

- `src-tauri/tauri.conf.json` — overlay window config (transparent, no decorations, etc.)
- `src-tauri/Cargo.toml` — add `systemicons`, `base64`
- `src-tauri/src/icons.rs` — exe path → base64 PNG data URL
- `src-tauri/src/commands.rs` — `get_startup_apps` command (apps + icons)
- `src-tauri/src/lib.rs` — start monitor thread, forward events, register command, window setup
- `src/main.ts` — frontend entry: subscribe to events, drive renderer
- `src/glass/layout.ts` — pure: width + compression computation
- `src/glass/render.ts` — DOM rendering of the segmented pill from state
- `src/glass/glass.css` — Glass theme styles + animations
- `src/glass/layout.test.ts` — Vitest unit tests for layout
- `index.html` — mount point (replace scaffold body)

---

## Task 1: Configure the overlay window

**Files:**
- Modify: `src-tauri/tauri.conf.json`

- [ ] **Step 1: Set the window properties**

In `tauri.conf.json`, under `app.windows[0]`, replace the window object with:

```json
{
  "label": "overlay",
  "url": "index.html",
  "transparent": true,
  "decorations": false,
  "alwaysOnTop": true,
  "skipTaskbar": true,
  "shadow": false,
  "resizable": false,
  "focus": false,
  "width": 600,
  "height": 120,
  "visible": false
}
```

Also ensure transparency is permitted — under `app`, confirm/add:

```json
"macOSPrivateApi": false
```

(Transparency on Windows needs no extra flag, but `"transparent": true` is required above. The window starts `"visible": false` and is shown from Rust after positioning in Task 6.)

- [ ] **Step 2: Verify the app still launches**

Run: `npm run tauri dev`
Expected: app compiles and a window appears (currently the scaffold content). Close it.

- [ ] **Step 3: Commit**

```bash
git add src-tauri/tauri.conf.json
git commit -m "feat(overlay): transparent always-on-top window config"
```

---

## Task 2: Icon extraction (Rust)

**Files:**
- Modify: `src-tauri/Cargo.toml`, `src-tauri/src/lib.rs`
- Create: `src-tauri/src/icons.rs`

- [ ] **Step 1: Add deps**

```toml
systemicons = "0.7"
base64 = "0.22"
```

- [ ] **Step 2: Implement icon extraction**

`src-tauri/src/icons.rs`:

```rust
use base64::Engine;

/// Return a `data:image/png;base64,...` URL for the exe's icon, or None.
pub fn icon_data_url(exe_path: &str, size: i32) -> Option<String> {
    let png = systemicons::get_icon(exe_path, size).ok()?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
    Some(format!("data:image/png;base64,{b64}"))
}
```

> **`systemicons` API verification:** `get_icon(path: &str, size: i32) -> Result<Vec<u8>>` returning PNG bytes targets `0.7`. If the signature differs, run `cargo doc -p systemicons --open` and adjust; the goal is "exe path → PNG bytes."

- [ ] **Step 3: Declare the module**

In `lib.rs` add: `pub mod icons;`

- [ ] **Step 4: Build**

Run: `cargo build -p startup-loading-bar 2>&1 | tail -15`
Expected: clean build.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/Cargo.toml src-tauri/src/icons.rs src-tauri/src/lib.rs
git commit -m "feat(overlay): exe icon extraction to base64 PNG"
```

---

## Task 3: `get_startup_apps` command

**Files:**
- Create: `src-tauri/src/commands.rs`
- Modify: `src-tauri/src/lib.rs`

- [ ] **Step 1: Implement the command**

`src-tauri/src/commands.rs`:

```rust
use serde::Serialize;

use crate::detector::enumerate_startup_apps;
use crate::icons::icon_data_url;

#[derive(Serialize)]
pub struct AppView {
    pub id: String,
    pub name: String,
    pub icon: Option<String>, // data URL
}

/// Frontend-facing snapshot of expected apps with icons.
#[tauri::command]
pub fn get_startup_apps() -> Vec<AppView> {
    enumerate_startup_apps()
        .into_iter()
        .map(|a| AppView {
            icon: icon_data_url(&a.exe_path, 32),
            id: a.id,
            name: a.name,
        })
        .collect()
}
```

- [ ] **Step 2: Register module + command in `lib.rs`**

Add `pub mod commands;` and in the Tauri builder chain add the handler:

```rust
.invoke_handler(tauri::generate_handler![commands::get_startup_apps])
```

(If an `invoke_handler` already exists from the scaffold, merge this command into its `generate_handler!` list.)

- [ ] **Step 3: Build**

Run: `cargo build -p startup-loading-bar 2>&1 | tail -15`
Expected: clean build.

- [ ] **Step 4: Commit**

```bash
git add src-tauri/src/commands.rs src-tauri/src/lib.rs
git commit -m "feat(overlay): get_startup_apps command with icons"
```

---

## Task 4: Start the monitor and forward events (Rust)

**Files:**
- Modify: `src-tauri/src/lib.rs`

- [ ] **Step 1: Spawn the monitor on setup and emit events to the webview**

In `lib.rs`, in the Tauri builder's `.setup(|app| { ... })` (add a `.setup` if absent), spawn a thread:

```rust
use tauri::{Emitter, Manager};

// inside .setup(|app| { ... Ok(()) })
let handle = app.handle().clone();
std::thread::spawn(move || {
    let expected = crate::detector::enumerate_startup_apps();
    crate::monitor::run(
        &expected,
        crate::monitor::MonitorConfig::default(),
        |ev| {
            // Forward every monitor event under a single channel name.
            let _ = handle.emit("monitor-event", &ev);
        },
    );
});
```

`MonitorEvent` already derives `Serialize` (1B Task 2), so it serializes directly. The frontend will receive `{ kind: "app-launched", id }`, `{ kind: "progress", done, total }`, etc.

- [ ] **Step 2: Build**

Run: `cargo build -p startup-loading-bar 2>&1 | tail -15`
Expected: clean build.

- [ ] **Step 3: Commit**

```bash
git add src-tauri/src/lib.rs
git commit -m "feat(overlay): run monitor and forward events to webview"
```

---

## Task 5: Width + compression logic (frontend, TDD)

**Files:**
- Create: `src/glass/layout.ts`, `src/glass/layout.test.ts`
- Modify: `package.json` (add Vitest)

- [ ] **Step 1: Add Vitest**

```bash
npm install -D vitest
```

Add to `package.json` `"scripts"`: `"test": "vitest run"`.

- [ ] **Step 2: Write the failing tests**

`src/glass/layout.ts` (signature only, so the test imports resolve — implementation in Step 4):

```typescript
export interface LayoutInput {
  appCount: number;
  monitorWidth: number;
  idealSegmentWidth?: number; // default 130
  minBarWidth?: number;       // default 220
}
export interface LayoutResult {
  barWidth: number;
  segmentWidth: number;
}
export function computeLayout(_input: LayoutInput): LayoutResult {
  throw new Error("not implemented");
}
```

`src/glass/layout.test.ts`:

```typescript
import { describe, it, expect } from "vitest";
import { computeLayout } from "./layout";

describe("computeLayout", () => {
  it("grows with app count below the cap", () => {
    const r = computeLayout({ appCount: 3, monitorWidth: 1920 });
    expect(r.barWidth).toBe(3 * 130); // 390, under 640 cap
    expect(r.segmentWidth).toBe(130);
  });

  it("caps bar width at one third of the monitor", () => {
    const r = computeLayout({ appCount: 20, monitorWidth: 1920 });
    expect(r.barWidth).toBe(640); // 1920/3
    expect(r.segmentWidth).toBe(640 / 20); // compressed
  });

  it("never shrinks below the minimum bar width", () => {
    const r = computeLayout({ appCount: 1, monitorWidth: 1920 });
    expect(r.barWidth).toBe(220); // minBarWidth, since 130 < 220
    expect(r.segmentWidth).toBe(220); // 1 segment fills the min width
  });

  it("compresses segments equally past the cap", () => {
    const r = computeLayout({ appCount: 10, monitorWidth: 900 });
    expect(r.barWidth).toBe(300); // 900/3
    expect(r.segmentWidth).toBe(30);
  });
});
```

- [ ] **Step 3: Run tests to confirm failure**

Run: `npm test`
Expected: failures ("not implemented").

- [ ] **Step 4: Implement `computeLayout`**

Replace the stub body in `layout.ts`:

```typescript
export function computeLayout(input: LayoutInput): LayoutResult {
  const ideal = input.idealSegmentWidth ?? 130;
  const minBar = input.minBarWidth ?? 220;
  const cap = Math.floor(input.monitorWidth / 3);
  const n = Math.max(input.appCount, 1);

  let barWidth = Math.min(n * ideal, cap);
  barWidth = Math.max(barWidth, minBar);
  // Don't exceed the cap even after applying the minimum.
  barWidth = Math.min(barWidth, Math.max(cap, minBar));

  const segmentWidth = barWidth / n;
  return { barWidth, segmentWidth };
}
```

- [ ] **Step 5: Run tests to confirm pass**

Run: `npm test`
Expected: all 4 tests PASS.

- [ ] **Step 6: Commit**

```bash
git add src/glass/layout.ts src/glass/layout.test.ts package.json package-lock.json
git commit -m "feat(glass): width and compression layout logic"
```

---

## Task 6: Glass renderer + styles, wired to events

**Files:**
- Create: `src/glass/render.ts`, `src/glass/glass.css`
- Modify: `src/main.ts`, `index.html`
- Modify: `src-tauri/src/lib.rs` (position + show window)

- [ ] **Step 1: Glass CSS**

`src/glass/glass.css`:

```css
:root { background: transparent; }
html, body { margin: 0; background: transparent; overflow: hidden; }

#bar {
  position: absolute; top: 0; left: 50%; transform: translateX(-50%);
  display: flex; height: 54px; border-radius: 27px; overflow: hidden;
  background: rgba(255,255,255,.06); border: 1px solid rgba(255,255,255,.16);
  backdrop-filter: blur(8px);
  box-shadow: 0 10px 30px rgba(0,0,0,.5), inset 0 1px 0 rgba(255,255,255,.08);
  font-family: "Segoe UI", system-ui, sans-serif;
}

/* dim base segments */
.seg {
  position: relative; flex: 1 1 0; min-width: 0; display: flex; align-items: center;
  gap: 8px; padding: 0 12px; color: #9aa6b8;
  border-right: 1px solid rgba(0,0,0,.22);
  transition: color .3s ease;
}
.seg:last-child { border-right: none; }
.seg img { width: 24px; height: 24px; flex: none; opacity: .5; transition: opacity .3s; }
.seg .nm { font-size: 13px; font-weight: 700; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }

/* done / current states */
.seg.done { color: #06301f; background: linear-gradient(180deg,#4ef0b0,#18c98b); }
.seg.done img { opacity: 1; }
.seg.current { color: #063; }
.seg.current img { opacity: 1; }
.seg.current::after {
  content: ""; position: absolute; inset: 0;
  background: linear-gradient(100deg, transparent 35%, rgba(255,255,255,.4) 50%, transparent 65%);
  background-size: 200% 100%; mix-blend-mode: screen;
  animation: shimmer 1.4s linear infinite;
}
@keyframes shimmer { 0% { background-position: 120% 0; } 100% { background-position: -120% 0; } }

/* compressed: hide names, keep icon — except the current segment */
#bar.compressed .seg:not(.current) .nm { display: none; }

/* completion + ready chip handled in 1D; base hooks here */
#bar.alldone { animation: donepulse .8s ease; }
@keyframes donepulse { 50% { box-shadow: 0 0 26px 4px rgba(78,240,176,.7); } }
```

- [ ] **Step 2: Glass renderer**

`src/glass/render.ts`:

```typescript
import { computeLayout } from "./layout";

export interface AppView { id: string; name: string; icon: string | null; }
type Status = "pending" | "current" | "done";

export class GlassRenderer {
  private bar: HTMLElement;
  private apps: AppView[] = [];
  private status = new Map<string, Status>();
  private order: string[] = [];

  constructor(bar: HTMLElement) { this.bar = bar; }

  setApps(apps: AppView[]) {
    this.apps = apps;
    this.order = apps.map(a => a.id);
    this.status = new Map(apps.map(a => [a.id, "pending" as Status]));
    this.relayout();
    this.paint();
  }

  markLaunched(id: string) {
    if (!this.status.has(id)) return;
    this.status.set(id, "done");
    // The "current" one is the first still-pending app.
    const nextPending = this.order.find(i => this.status.get(i) === "pending");
    if (nextPending) this.status.set(nextPending, "current");
    this.paint();
  }

  private relayout() {
    const { barWidth, segmentWidth } = computeLayout({
      appCount: this.apps.length,
      monitorWidth: window.screen.width,
    });
    this.bar.style.width = `${barWidth}px`;
    this.bar.classList.toggle("compressed", segmentWidth < 90);
  }

  private paint() {
    this.bar.innerHTML = "";
    for (const app of this.apps) {
      const seg = document.createElement("div");
      seg.className = `seg ${this.status.get(app.id) ?? "pending"}`;
      if (app.icon) {
        const img = document.createElement("img");
        img.src = app.icon; seg.appendChild(img);
      }
      const nm = document.createElement("span");
      nm.className = "nm"; nm.textContent = app.name;
      seg.appendChild(nm);
      this.bar.appendChild(seg);
    }
  }
}
```

- [ ] **Step 3: `index.html` body**

Replace the `<body>` contents with:

```html
<body>
  <div id="bar"></div>
  <script type="module" src="/src/main.ts"></script>
</body>
```

- [ ] **Step 4: `src/main.ts` — wire command + events**

```typescript
import "./glass/glass.css";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { GlassRenderer, AppView } from "./glass/render";

type MonitorEvent =
  | { kind: "app-launched"; id: string }
  | { kind: "progress"; done: number; total: number }
  | { kind: "settling"; cpu: number; disk_bps: number }
  | { kind: "ready"; elapsed_secs: number };

async function main() {
  const bar = document.getElementById("bar")!;
  const renderer = new GlassRenderer(bar);

  const apps = await invoke<AppView[]>("get_startup_apps");
  renderer.setApps(apps);

  await listen<MonitorEvent>("monitor-event", (e) => {
    const ev = e.payload;
    if (ev.kind === "app-launched") renderer.markLaunched(ev.id);
    // progress/settling/ready visuals handled in 1D
  });
}

main();
```

- [ ] **Step 5: Position + show the window from Rust**

In `lib.rs` `.setup`, before spawning the monitor thread, position the overlay top-center ~50px down, make it click-through, and show it:

```rust
if let Some(win) = app.get_webview_window("overlay") {
    let _ = win.set_ignore_cursor_events(true); // click-through
    if let Some(monitor) = win.current_monitor().ok().flatten() {
        let scr = monitor.size();
        let win_size = win.outer_size().unwrap_or(tauri::PhysicalSize { width: 600, height: 120 });
        let x = (scr.width.saturating_sub(win_size.width)) / 2;
        let y = 50u32;
        let _ = win.set_position(tauri::PhysicalPosition { x: x as i32, y: y as i32 });
    }
    let _ = win.show();
}
```

> **Tauri v2 API verification:** `get_webview_window`, `set_ignore_cursor_events`, `current_monitor`, `set_position`/`PhysicalPosition` target Tauri v2. If a name differs, check the Tauri v2 window API docs; intent is "click-through, top-center, ~50px down, shown."

- [ ] **Step 6: Run and verify the live overlay**

Run: `npm run tauri dev`
Expected: a transparent top-center Glass pill listing your startup apps with icons; as background apps are (re)launched it marks segments done with the shimmer on the active one. It should be click-through (clicks pass to the desktop).

- [ ] **Step 7: Commit**

```bash
git add src/ index.html src-tauri/src/lib.rs
git commit -m "feat(glass): segmented renderer wired to live monitor events"
```

---

## Self-Review (completed during authoring)

**Spec coverage (Phase 1 design §"Overlay Window", §"Theme Engine minimal", §5 width/compression, §6 Glass theme partial):**
- Transparent/borderless/always-on-top/skip-taskbar/click-through → Tasks 1, 6 ✅
- Top-center ~50px → Task 6 ✅
- Segmented pill, icon + name, rounded ends, flat-leading-edge fill via container clip → Tasks 6 (CSS uses container `overflow:hidden` + `border-radius`; `.done` fills segments, no rounded inner edges) ✅
- Fill sweep + shimmer on active → Task 6 CSS (`.current::after` shimmer; segment-by-segment fill) ✅
- Width cap ⅓ monitor + equal compression + min width → Task 5 ✅
- Compression default `current-keeps-name` (names hide when compressed except current) → Task 6 CSS (`#bar.compressed .seg:not(.current) .nm`) ✅
- Icons from exe → Tasks 2, 3 ✅
- Live updates from monitor events → Tasks 4, 6 ✅
- **Completion animation + "✓ Ready" chip → hooks present (`.alldone`), full flow in Phase 1D** ⚠️ intentional

**Placeholder scan:** Complete code/markup in every step. API-verification notes (`systemicons`, Tauri v2) specify intent + adjustment path, consistent with prior plans.

**Type consistency:** `AppView` shape matches between Rust (`commands.rs` Task 3) and TS (`render.ts` Task 6, `main.ts` Task 4). `MonitorEvent` kebab-case tags in `main.ts` match the Rust `#[serde(tag="kind", rename_all="kebab-case")]` from 1B. `computeLayout` input/output names match between Task 5 and `render.ts` usage. Event channel name `"monitor-event"` matches between Rust emit (Task 4) and JS listen (Task 6).
