# Demo / Preview Loading Bar Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A "Preview loading bar" button in the Control Center that spawns the real overlay on the desktop, plays a simulated startup cycle in the configured theme, and self-closes — no reboot, no change to the real boot/monitor flow.

**Architecture:** A Rust command `preview_overlay` recreates the `"overlay"` window (off the main thread) loading `index.html?demo=1`. `main.ts` detects that flag and, instead of registering the real `monitor-event` listener, plays a scripted cycle through the existing `BarRenderer` (driver in `src/demo/preview.ts`), then closes its own window. The window's transparent/top/click-through positioning is extracted into a shared helper so boot and preview don't duplicate it.

**Tech Stack:** Tauri v2 (Rust + WebView2), vanilla TypeScript + Vite (multi-page), Vitest. Builds on Phase 2A (`applyTheme`, theme manifests — already on `main`).

## Global Constraints

- **Reuse the `"overlay"` window label.** It is already in `src-tauri/capabilities/default.json` `windows` (`["overlay","main","control"]`) — do NOT add a new label, and do NOT change capabilities.
- **Build the overlay window OFF the main thread.** Building a WebView2 window on the main thread deadlocks (`build()` blocks the loop that drives creation). The command must spawn a worker thread (same pattern as `finish_overlay`).
- **The boot path (no `?demo=1`) must stay byte-for-byte unchanged in behavior.** The demo is a fully separate branch in `main.ts`.
- **The demo must NOT call `finish_overlay`** (that triggers the resident-tray handoff). It closes its own window via `@tauri-apps/api/window` `getCurrentWindow().close()` (`core:window:allow-close` is already granted to the overlay).
- **No new dependencies** (Rust or npm).
- Overlay window properties to replicate (from `tauri.conf.json`): `transparent`, `decorations:false`, `always_on_top`, `skip_taskbar`, `shadow:false`, `resizable:false`, `focused:false`, `visible:false` (shown after positioning), initial `inner_size` 600×120.
- Rust tests: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib`. Rust build: `cargo build --manifest-path "src-tauri/Cargo.toml"`.
- TS tests: `npm test` (Vitest). TS typecheck + bundle: `npm run build`.
- Release / final check: `npm run tauri build` — **kill any running resident instance first** (`taskkill /F /IM startup-loading-bar.exe`); it locks the release exe. Don't pipe the build through `tail` (it masks the exit code).

---

### Task 1: `position_and_show_overlay` helper + `preview_overlay` command

**Files:**
- Modify: `src-tauri/src/commands.rs` (add helper + command)
- Modify: `src-tauri/src/lib.rs` (use the helper in boot setup; register the command)

**Interfaces:**
- Produces: `pub fn position_and_show_overlay(win: &tauri::WebviewWindow)`; `#[tauri::command] pub fn preview_overlay(app: tauri::AppHandle)`.
- Consumes: the `index.html?demo=1` bundle (Tasks 2–3) at runtime; nothing at compile time.

- [ ] **Step 1: Add the shared positioning helper to `commands.rs`**

Add near the other free functions (e.g. above `finish_overlay`). It is the exact logic currently inlined in `lib.rs` boot setup, lifted so both callers share it:

```rust
/// Make the overlay click-through, span the top edge of its monitor, and show
/// it. Shared by the boot path (lib.rs setup) and the preview command so the
/// positioning isn't duplicated. Best-effort: each step's error is ignored.
pub fn position_and_show_overlay(win: &tauri::WebviewWindow) {
    let _ = win.set_ignore_cursor_events(true); // click-through
    if let Ok(Some(monitor)) = win.current_monitor() {
        // The window is transparent + click-through, so the empty area is
        // invisible; the bar centers within it via CSS. Span the full monitor
        // width pinned to its top edge (the bar sits ~50px down via CSS).
        let scr = monitor.size();
        let pos = monitor.position();
        let _ = win.set_size(tauri::PhysicalSize { width: scr.width, height: 200 });
        let _ = win.set_position(tauri::PhysicalPosition { x: pos.x, y: pos.y });
    }
    let _ = win.show();
}
```

- [ ] **Step 2: Add the `preview_overlay` command to `commands.rs`**

Add below the helper:

```rust
/// Recreate the overlay window in DEMO mode so the Control Center can preview
/// the loading bar's look. Builds off the main thread (WebView2 `build()`
/// deadlocks on the main thread) and reuses the "overlay" label with a `?demo=1`
/// flag so `main.ts` plays a simulated cycle instead of waiting on the monitor.
/// If a preview is already on screen, it restarts the cycle in place.
#[tauri::command]
pub fn preview_overlay(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

        if let Some(win) = app.get_webview_window("overlay") {
            // Already showing (mid-demo): restart the cycle without rebuilding
            // the window (avoids a same-label destroy/build race).
            let _ = win.show();
            let _ = win.eval("window.location.reload()");
            return;
        }

        let built = WebviewWindowBuilder::new(
            &app,
            "overlay",
            WebviewUrl::App("index.html?demo=1".into()),
        )
        .transparent(true)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .shadow(false)
        .resizable(false)
        .focused(false)
        .visible(false)
        .inner_size(600.0, 120.0)
        .build();

        match built {
            Ok(win) => position_and_show_overlay(&win),
            Err(e) => eprintln!("[control] preview_overlay build failed: {e}"),
        }
    });
}
```

- [ ] **Step 3: Use the helper in `lib.rs` boot setup**

In `src-tauri/src/lib.rs`, replace the inlined positioning block in the `.setup()` closure. Replace this exact block:

```rust
            if let Some(win) = app.get_webview_window("overlay") {
                let _ = win.set_ignore_cursor_events(true); // click-through
                if let Ok(Some(monitor)) = win.current_monitor() {
                    // Span the full width of the monitor and pin to its top edge.
                    // The window is transparent + click-through, so the empty area
                    // is invisible; the bar centers within it via CSS and is never
                    // clipped no matter how wide it grows. The bar sits ~50px down
                    // (see #bar `top` in glass.css).
                    let scr = monitor.size();
                    let pos = monitor.position();
                    let _ = win.set_size(tauri::PhysicalSize { width: scr.width, height: 200 });
                    let _ = win.set_position(tauri::PhysicalPosition { x: pos.x, y: pos.y });
                }
                let _ = win.show();
            }
```

with:

```rust
            // Show the overlay window ASAP; positioning is shared with the
            // preview command (commands::position_and_show_overlay).
            if let Some(win) = app.get_webview_window("overlay") {
                crate::commands::position_and_show_overlay(&win);
            }
```

- [ ] **Step 4: Register the command in `lib.rs`**

Add `commands::preview_overlay` to the existing `tauri::generate_handler!` list:

```rust
        .invoke_handler(tauri::generate_handler![
            commands::get_startup_apps,
            commands::get_icons,
            commands::get_config,
            commands::open_system_target,
            commands::finish_overlay,
            commands::complete_onboarding,
            commands::preview_overlay
        ])
```

- [ ] **Step 5: Build and run the Rust tests**

Run: `cargo build --manifest-path "src-tauri/Cargo.toml"`
Expected: compiles cleanly (the helper + command are new; the boot block now calls the helper).
Run: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib`
Expected: PASS — the existing command tests are unaffected (this task adds integration-only code; no unit test is added because the helper/command are Tauri-window-coupled and verified by launch in Task 4).

- [ ] **Step 6: Commit**

```bash
git add src-tauri/src/commands.rs src-tauri/src/lib.rs
git commit -m "feat(demo): preview_overlay command + shared overlay positioning helper"
```

---

### Task 2: Demo driver module (`src/demo/preview.ts`) — TDD for `demoApps`

**Files:**
- Create: `src/demo/preview.ts`
- Create: `src/demo/preview.test.ts`

**Interfaces:**
- Consumes: `BarRenderer`, `AppView`, `Config` (types) from `../engine/render`.
- Produces: `demoApps(real: AppView[]): AppView[]` (pure); `runPreview(renderer: BarRenderer, apps: AppView[], cfg: Config, onDone: () => void): void`.

- [ ] **Step 1: Write the failing test `src/demo/preview.test.ts`**

```typescript
import { describe, it, expect } from "vitest";
import { demoApps } from "./preview";
import type { AppView } from "../engine/render";

describe("demoApps", () => {
  it("returns the real apps unchanged when some were detected", () => {
    const real: AppView[] = [{ id: "a", name: "A", provisional: false }];
    expect(demoApps(real)).toBe(real);
  });

  it("falls back to a non-empty canned set when none were detected", () => {
    const out = demoApps([]);
    expect(out.length).toBeGreaterThan(0);
    expect(out.every((a) => a.id !== "" && a.name !== "")).toBe(true);
  });
});
```

- [ ] **Step 2: Run the test to verify it fails**

Run: `npx vitest run src/demo/preview.test.ts`
Expected: FAIL — cannot resolve `./preview` (module does not exist yet).

- [ ] **Step 3: Implement `src/demo/preview.ts`**

```typescript
import type { BarRenderer, AppView, Config } from "../engine/render";

/** Milliseconds between each simulated app "launching". */
const STEP_MS = 400;

/** Shown when the machine has no detected startup apps, so the preview still
 *  demonstrates the look. Generic names, no icons. */
const CANNED: AppView[] = [
  { id: "demo-browser", name: "Browser", provisional: false },
  { id: "demo-chat", name: "Chat", provisional: false },
  { id: "demo-music", name: "Music", provisional: false },
  { id: "demo-cloud", name: "Cloud", provisional: false },
];

/** The real startup apps if any were detected, else the canned set. Pure. */
export function demoApps(real: AppView[]): AppView[] {
  return real.length > 0 ? real : CANNED;
}

/** Drive the renderer through a simulated startup cycle: each app ticks off
 *  STEP_MS apart, then the completion sequence plays. `onDone` fires when the
 *  user dismisses the "Ready" chip or its linger elapses. Assumes the caller
 *  already called `renderer.setApps(apps)`. */
export function runPreview(
  renderer: BarRenderer,
  apps: AppView[],
  cfg: Config,
  onDone: () => void,
): void {
  apps.forEach((app, i) => {
    window.setTimeout(() => renderer.markLaunched(app.id), (i + 1) * STEP_MS);
  });
  const readyAt = (apps.length + 1) * STEP_MS;
  window.setTimeout(
    () => renderer.showReady(readyAt / 1000, cfg.confirmation_linger_secs, onDone),
    readyAt,
  );
}
```

- [ ] **Step 4: Run the test to verify it passes**

Run: `npx vitest run src/demo/preview.test.ts`
Expected: PASS (2 tests).

- [ ] **Step 5: Full suite + typecheck**

Run: `npm test` → all tests pass (the 2 new + existing 15).
Run: `npm run build` → `tsc` clean, `vite build` succeeds. (`runPreview` is exported and type-checked even though it has no unit test — its timing/DOM behavior is verified by launch in Task 4.)

- [ ] **Step 6: Commit**

```bash
git add src/demo/preview.ts src/demo/preview.test.ts
git commit -m "feat(demo): demo driver module (demoApps + runPreview)"
```

---

### Task 3: `main.ts` demo branch

**Files:**
- Modify: `src/main.ts`

**Interfaces:**
- Consumes: `demoApps`, `runPreview` (Task 2); `applyTheme` (Phase 2A); `preview_overlay` is invoked from the Control Center (Task 4), not here.
- Produces: a demo render path gated on `?demo=1`; the boot path is unchanged.

- [ ] **Step 1: Add the demo imports to `src/main.ts`**

Add these alongside the existing imports at the top:

```typescript
import { getCurrentWindow } from "@tauri-apps/api/window";
import { applyTheme } from "./themes/params";
import { demoApps, runPreview } from "./demo/preview";
```

(Note: `applyTheme(cfg.theme)` is already called in the boot path from Phase 2A. If the boot path already imports `applyTheme`, do not duplicate the import — add only the missing ones.)

- [ ] **Step 2: Branch `main()` on the demo flag**

At the very top of `main()`, right after the `renderer` is constructed, add the demo branch so the boot code below is never touched in demo mode:

```typescript
async function main() {
  const bar = document.getElementById("bar")!;
  const renderer = new BarRenderer(bar);

  // Demo/preview mode: the Control Center opened this overlay with ?demo=1.
  // Play a simulated cycle instead of listening for real monitor events, and
  // close our own window at the end (never finish_overlay → resident handoff).
  if (new URLSearchParams(location.search).has("demo")) {
    await runDemo(renderer);
    return;
  }

  // ----- existing boot path below, unchanged -----
```

Keep every existing line of the boot path (the `monitor-event` listener, `Promise.all`, `applyTheme`, `setApps`, buffered events, icons) exactly as-is below this branch.

- [ ] **Step 3: Add the `runDemo` function to `src/main.ts`**

Add it below `main()` (above the `main().catch(...)` call):

```typescript
/** Demo mode: load the real apps + theme, paint, and play a simulated startup
 *  cycle, then close this preview window. Falls back to a canned app set when
 *  no startup apps are detected. */
async function runDemo(renderer: BarRenderer) {
  const [real, cfg] = await Promise.all([
    invoke<AppView[]>("get_startup_apps").catch(() => [] as AppView[]),
    invoke<Config>("get_config"),
  ]);
  applyTheme(cfg.theme);

  const apps = demoApps(real);
  renderer.setApps(apps);

  // Icons load after first paint (canned apps have none — the lookup just
  // returns nothing for them).
  invoke<Record<string, string>>("get_icons", { ids: apps.map((a) => a.id) })
    .then((icons) => renderer.applyIcons(icons))
    .catch((e) => console.error("[demo] icon load failed:", e));

  runPreview(renderer, apps, cfg, () => {
    getCurrentWindow()
      .close()
      .catch((e) => console.error("[demo] window close failed:", e));
  });
}
```

- [ ] **Step 4: Typecheck + build + tests**

Run: `npm run build`
Expected: `tsc` clean (`AppView`/`Config` are already imported in `main.ts` from `./engine/render`; `invoke` is already imported), `vite build` emits both pages.
Run: `npm test` → all green (no test changes; this confirms the boot path still compiles/renders the same in the existing tests).

- [ ] **Step 5: Commit**

```bash
git add src/main.ts
git commit -m "feat(demo): play a simulated cycle when the overlay opens with ?demo=1"
```

---

### Task 4: Control Center "Preview loading bar" button + end-to-end verification

**Files:**
- Modify: `control.html`
- Modify: `src/control/control.ts`

**Interfaces:**
- Consumes: `preview_overlay` (Task 1) via `invoke`; the demo render path (Tasks 2–3).
- Produces: the user-facing trigger.

- [ ] **Step 1: Add an Appearance card with the preview button to `control.html`**

Insert a new `<section class="card">` immediately after the closing `</section>` of the Startup card and before the `<div id="onboarding" ...>`:

```html
      <section class="card">
        <h2>Appearance</h2>
        <p class="muted">Preview how the loading bar looks with your current theme.</p>
        <div class="actions">
          <button id="preview-bar">Preview loading bar</button>
        </div>
      </section>
```

(Use a plain `id`, NOT `data-target` — `data-target` buttons are wired to `open_system_target`.)

- [ ] **Step 2: Wire the button in `src/control/control.ts`**

Add after the existing `data-target` wiring block (before or after the onboarding code — anywhere at top level):

```typescript
// Appearance: spawn the real overlay in demo mode to preview the look.
document.getElementById("preview-bar")!.addEventListener("click", () => {
  invoke("preview_overlay").catch((e) =>
    console.error("[control] preview_overlay failed:", e)
  );
});
```

- [ ] **Step 3: Typecheck + build**

Run: `npm run build`
Expected: `tsc` clean, `vite build` emits `dist/index.html` + `dist/control.html`.

- [ ] **Step 4: Release build**

Kill any running resident instance first, then:

Run: `npm run tauri build`
Expected: exits 0 (read the real exit code); produces `src-tauri/target/release/startup-loading-bar.exe`. `cargo test --manifest-path "src-tauri/Cargo.toml" --lib` and `npm test` both green.

- [ ] **Step 5: Manual end-to-end verification**

Launch the built exe with `--control`:
`& "src-tauri/target/release/startup-loading-bar.exe" --control`

Confirm:
- The Control Center shows an **Appearance** card with a **Preview loading bar** button.
- Clicking it makes the **real loading bar appear top-center of the desktop**, segments tick off (~400 ms apart), the "✓ Ready" chip shows, and the overlay fades/closes on dismiss (or after the linger).
- The Control Center window stays open the whole time; the app does not exit.
- Clicking the button again while the bar is still on screen restarts the cycle.
- With the configured theme = `glass`, it looks frosted/green; then set `theme = "minimal"` in the config TOML (see `config.rs::config_path`) and click again → flat/blue/no-blur/no-shimmer. (This is the deferred Phase 2A two-theme visual check.) Revert the config afterward.
- Reboot once (or relaunch the boot path): the real boot overlay still appears and behaves exactly as before — the demo branch is fully separate.

- [ ] **Step 6: Commit**

```bash
git add control.html src/control/control.ts
git commit -m "feat(demo): Control Center 'Preview loading bar' button"
```

---

## Self-Review

**Spec coverage (against `2026-06-24-demo-preview-loading-bar-design.md`):**
- Control Center button → invoke `preview_overlay` → Task 4 (button) + Task 1 (command).
- `preview_overlay` builds the overlay off-thread, reuses `"overlay"` label + `index.html?demo=1`, replicates window properties, positions full-width/top + click-through, idempotent restart → Task 1.
- Shared `position_and_show_overlay` helper used by boot + preview → Task 1 (Steps 1, 3).
- Frontend demo mode: detect `?demo=1`, skip the monitor listener, load apps+config, `applyTheme`, scripted cycle, close own window (not `finish_overlay`) → Task 3 + Task 2 (`runPreview`).
- Real apps with canned fallback → Task 2 (`demoApps`).
- Testing: unit-test `demoApps`; manual end-to-end incl. the two-theme check → Task 2 (Step 1) + Task 4 (Step 5).
- Out-of-scope (embedded preview, theme picker, live re-render) → not present. Correct.

**Placeholder scan:** none — every step has concrete code or exact commands. Task 1 Step 3 shows the exact block to replace and its replacement; Task 3 Step 2 preserves the boot path verbatim below the branch with an explicit instruction not to change it.

**Type consistency:** `demoApps(real: AppView[]): AppView[]` and `runPreview(renderer: BarRenderer, apps: AppView[], cfg: Config, onDone: () => void): void` are identical between their definitions (Task 2), the test (Task 2), and the `runDemo` call site (Task 3). `position_and_show_overlay(&tauri::WebviewWindow)` and `preview_overlay(tauri::AppHandle)` signatures match between `commands.rs` (Task 1) and their callers (`lib.rs` boot setup + the `generate_handler!` registration). `AppView`/`Config` are the existing `engine/render` types reused throughout. The command name string `"preview_overlay"` matches between the handler registration (Task 1) and the `invoke` call (Task 4). `BarRenderer.markLaunched`/`setApps`/`applyIcons`/`showReady` are the existing renderer methods used by `runPreview`/`runDemo`.
