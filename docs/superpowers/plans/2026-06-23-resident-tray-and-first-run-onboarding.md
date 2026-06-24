# Resident Tray + First-Run Onboarding Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** One process shows the loading bar then settles into a tray-resident Control Center instead of exiting; the first post-install boot shows the dashboard and, on close, asks how the app should behave (post-boot show/tray, X = minimize/exit) and remembers it.

**Architecture:** The boot (no-arg) process keeps its fast overlay path unchanged. When the bar's frontend dismisses, it invokes a new `finish_overlay` command instead of closing the window; Rust then destroys the overlay, builds the tray, optionally shows the dashboard, and keeps the process alive via a `RunEvent::ExitRequested` → `prevent_exit` guard (zero webview when idle). The dashboard's close button runs a pure `close_behavior` decision: onboard (first time), exit, or hide. A named Win32 event lets a later `--control` launch show the already-running instance instead of starting a second one.

**Tech Stack:** Rust + Tauri v2 (`tauri::Manager`, `Emitter`, tray-icon, `RunEvent`), `windows` crate (named mutex + event, already-enabled `Win32_System_Threading`/`Win32_Foundation`), vanilla TypeScript + Vite, serde/toml config.

## Global Constraints

- Windows-only; lib crate `startup_loading_bar_lib`; package `startup-loading-bar`. Cargo at `C:\Users\sager\.cargo\bin\cargo.exe` if not on PATH.
- **No new dependencies** (Cargo or npm) and **no new `windows` crate features** — `CreateEventW`/`OpenEventW`/`SetEvent`/`WaitForSingleObject` are in the already-enabled `Win32_System_Threading`; constants in `Win32_Foundation`.
- Rust tests: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib`
- TS tests: `npx vitest run`
- Production build (the user reboot-tests this): from repo root, `export PATH="/c/Users/sager/.cargo/bin:$PATH"` then `npm run tauri build`. The release exe is `src-tauri/target/release/startup-loading-bar.exe`.
- TDD where there is pure logic to test (config, decision helpers): write the failing test, watch it fail, minimal code, watch it pass. Window/tray/event wiring is verified by build + the manual reboot test (consistent with how `control.rs` is already exercised).
- Commit after each task.
- **Branch:** do this work on a `resident-tray` branch off `main` (the executing/worktree skill creates it). Base commit: `main` after the Control Center merge (`0682ab5`).
- Spec: `docs/superpowers/specs/2026-06-23-resident-tray-and-first-run-onboarding-design.md`.
- `#[serde(default)]` on `Config` must keep older `config.toml` files loadable — never remove it.

---

## File Structure

- `src-tauri/src/config.rs` *(modify)* — add `onboarded`, `post_boot`, `close_action` fields + tests.
- `src-tauri/src/control.rs` *(modify)* — pure decision helpers (`should_show_dashboard`, `close_behavior`) + tests; resident-lifecycle statics (`RESIDENT`/`QUITTING`); `go_resident`, `create_dashboard`, `show_or_create_dashboard`, `handle_close_request`; `build_tray` takes `&AppHandle`; named-event `spawn_show_waiter` + `signal_show`.
- `src-tauri/src/commands.rs` *(modify)* — `finish_overlay`, `complete_onboarding` commands.
- `src-tauri/src/lib.rs` *(modify)* — register new commands; boot path claims singleton + spawns the show-waiter off the critical path; `--control` already-running → `signal_show` then exit; switch `.run(context)` to `.build(context)?.run(|_, event| …)` with the `prevent_exit` guard.
- `src/main.ts` *(modify)* — overlay `onDismiss` → `invoke("finish_overlay")` instead of `getCurrentWindow().close()`.
- `control.html` *(modify)* — hidden onboarding modal markup.
- `src/control/control.css` *(modify)* — onboarding modal styles (reuse `--cc-*` tokens).
- `src/control/control.ts` *(modify)* — listen for `show-onboarding`; render modal; invoke `complete_onboarding`.

---

## Task 1: Config fields + pure decision helpers

**Files:**
- Modify: `src-tauri/src/config.rs`
- Modify: `src-tauri/src/control.rs`

**Interfaces:**
- Produces:
  - `Config.onboarded: bool` (default `false`), `Config.post_boot: String` (default `"show"`), `Config.close_action: String` (default `"minimize"`).
  - `control::should_show_dashboard(onboarded: bool, post_boot: &str) -> bool`
  - `control::CloseBehavior { Onboard, Exit, Hide }` and `control::close_behavior(onboarded: bool, close_action: &str) -> CloseBehavior`

- [ ] **Step 1: Add the three config fields**

In `src-tauri/src/config.rs`, add to the `Config` struct (after `compression_mode`):

```rust
    /// First-run onboarding has completed (set true after the dialog).
    pub onboarded: bool,
    /// After the loading bar: "show" the dashboard, or stay "tray"-only.
    pub post_boot: String,
    /// Dashboard X-button behavior: "minimize" to tray or "exit" the app.
    pub close_action: String,
```

And in `impl Default for Config`, add (after `compression_mode`):

```rust
            onboarded: false,
            post_boot: "show".to_string(),
            close_action: "minimize".to_string(),
```

- [ ] **Step 2: Write the failing config tests**

In `src-tauri/src/config.rs` `mod tests`, extend `defaults_are_sensible` and add a fallback test:

```rust
    #[test]
    fn new_defaults_are_sensible() {
        let c = Config::default();
        assert!(!c.onboarded);
        assert_eq!(c.post_boot, "show");
        assert_eq!(c.close_action, "minimize");
    }

    #[test]
    fn missing_new_fields_fall_back_to_defaults() {
        // A config written before these fields existed must still load.
        let back: Config = toml::from_str("theme = \"glass\"").unwrap();
        assert!(!back.onboarded);
        assert_eq!(back.post_boot, "show");
        assert_eq!(back.close_action, "minimize");
    }
```

- [ ] **Step 3: Run config tests — verify pass**

Run: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib config`
Expected: PASS (the existing `missing_fields_fall_back_to_defaults` still passes because `#[serde(default)]` fills the new fields; the new tests pass).

- [ ] **Step 4: Add the pure decision helpers + failing tests**

In `src-tauri/src/control.rs`, add near the top (after the imports, before `acquire_singleton`):

```rust
/// What the dashboard's X button should do, given persisted settings.
#[derive(Debug, PartialEq, Eq)]
pub enum CloseBehavior {
    /// First run: show the onboarding dialog instead of closing.
    Onboard,
    /// Quit the whole app.
    Exit,
    /// Hide to tray (keep resident).
    Hide,
}

/// Decide the close behavior. Unknown `close_action` values are treated as the
/// safe default (hide), so a hand-edited config never bricks the window.
pub fn close_behavior(onboarded: bool, close_action: &str) -> CloseBehavior {
    if !onboarded {
        CloseBehavior::Onboard
    } else if close_action == "exit" {
        CloseBehavior::Exit
    } else {
        CloseBehavior::Hide
    }
}

/// After the loading bar, should the dashboard window be shown? Always on first
/// run (onboarding); afterward only when `post_boot == "show"`.
pub fn should_show_dashboard(onboarded: bool, post_boot: &str) -> bool {
    !onboarded || post_boot == "show"
}
```

Add a tests module at the end of `src-tauri/src/control.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_run_always_onboards_on_close() {
        assert_eq!(close_behavior(false, "minimize"), CloseBehavior::Onboard);
        assert_eq!(close_behavior(false, "exit"), CloseBehavior::Onboard);
    }

    #[test]
    fn onboarded_close_action_maps_to_exit_or_hide() {
        assert_eq!(close_behavior(true, "exit"), CloseBehavior::Exit);
        assert_eq!(close_behavior(true, "minimize"), CloseBehavior::Hide);
        assert_eq!(close_behavior(true, "garbage"), CloseBehavior::Hide);
    }

    #[test]
    fn first_run_always_shows_dashboard() {
        assert!(should_show_dashboard(false, "tray"));
        assert!(should_show_dashboard(false, "show"));
    }

    #[test]
    fn onboarded_show_dashboard_follows_post_boot() {
        assert!(should_show_dashboard(true, "show"));
        assert!(!should_show_dashboard(true, "tray"));
        assert!(!should_show_dashboard(true, "garbage"));
    }
}
```

- [ ] **Step 5: Run helper tests — verify pass**

Run: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib control`
Expected: PASS (7 helper assertions across 4 tests).

- [ ] **Step 6: Run the whole lib suite**

Run: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib`
Expected: PASS (72 prior + new tests).

- [ ] **Step 7: Commit**

```bash
git add src-tauri/src/config.rs src-tauri/src/control.rs
git commit -m "feat(config): onboarded/post_boot/close_action + pure close/show helpers"
```

---

## Task 2: Resident lifecycle — tray on AppHandle, statics, prevent_exit

This task makes the app *capable* of staying resident with no window. No behavior change yet at boot (still wired in Task 3's `finish_overlay`), but `--control` mode is refactored onto the new helpers and must still work.

**Files:**
- Modify: `src-tauri/src/control.rs`
- Modify: `src-tauri/src/lib.rs`

**Interfaces:**
- Produces:
  - `control::mark_resident()`, `control::begin_quit()`, `control::should_prevent_exit() -> bool`
  - `control::build_tray(app: &tauri::AppHandle) -> tauri::Result<()>` *(signature changed from `&tauri::App`)*
  - `control::create_dashboard(app: &tauri::AppHandle) -> tauri::Result<tauri::WebviewWindow>`
  - `control::show_or_create_dashboard(app: &tauri::AppHandle)`
  - `control::go_resident(app: &tauri::AppHandle, show_dashboard: bool)`
- Consumes: `close_behavior`, `should_show_dashboard` (Task 1).

- [ ] **Step 1: Add the resident-lifecycle statics**

In `src-tauri/src/control.rs`, add after the existing `use` lines:

```rust
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::Emitter;

/// True once the app has committed to running resident in the tray. Gates
/// `prevent_exit` so we never keep a windowless process alive before the tray
/// exists.
static RESIDENT: AtomicBool = AtomicBool::new(false);
/// Set just before an intentional quit so the exit guard lets it through.
static QUITTING: AtomicBool = AtomicBool::new(false);

pub fn mark_resident() {
    RESIDENT.store(true, Ordering::SeqCst);
}
pub fn begin_quit() {
    QUITTING.store(true, Ordering::SeqCst);
}
/// Keep the process alive on the last-window-closed event only while resident
/// and not deliberately quitting.
pub fn should_prevent_exit() -> bool {
    RESIDENT.load(Ordering::SeqCst) && !QUITTING.load(Ordering::SeqCst)
}
```

- [ ] **Step 2: Change `build_tray` to take `&AppHandle` and wire Quit through `begin_quit`**

In `src-tauri/src/control.rs`, replace the `fn build_tray(app: &tauri::App) -> tauri::Result<()> {` signature line with:

```rust
pub fn build_tray(app: &tauri::AppHandle) -> tauri::Result<()> {
```

In its `on_menu_event` closure, replace the `"open"` and `"quit"` arms with:

```rust
            "open" => show_or_create_dashboard(app),
            "quit" => {
                begin_quit();
                app.exit(0);
            }
```

(`app` inside the closure is already `&AppHandle` in Tauri's tray callback; `default_window_icon()`, `MenuItem::with_id`, `Menu::with_items`, and `TrayIconBuilder::build` all accept `&AppHandle`.)

- [ ] **Step 3: Add `create_dashboard`, `show_or_create_dashboard`, `handle_close_request`, `go_resident`**

In `src-tauri/src/control.rs`, add these functions (place them above `setup_control`):

```rust
/// Create the Control Center window with the close handler wired in. Does not
/// show onboarding by itself — that is driven by `handle_close_request`.
pub fn create_dashboard(app: &tauri::AppHandle) -> tauri::Result<tauri::WebviewWindow> {
    let win = WebviewWindowBuilder::new(app, "control", WebviewUrl::App("control.html".into()))
        .title("Startup Loading Bar")
        .inner_size(900.0, 600.0)
        .resizable(true)
        .build()?;

    let app_handle = app.clone();
    let win_for_event = win.clone();
    win.on_window_event(move |event| {
        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            handle_close_request(&app_handle, &win_for_event);
        }
    });
    Ok(win)
}

/// Show the existing dashboard (or create it if it doesn't exist yet) and focus it.
pub fn show_or_create_dashboard(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("control") {
        let _ = w.show();
        let _ = w.set_focus();
    } else if let Ok(w) = create_dashboard(app) {
        let _ = w.set_focus();
    }
}

/// Decide what the dashboard's X button does from persisted settings.
fn handle_close_request(app: &tauri::AppHandle, win: &tauri::WebviewWindow) {
    let cfg = crate::config::Config::load();
    match close_behavior(cfg.onboarded, &cfg.close_action) {
        CloseBehavior::Onboard => {
            let _ = app.emit_to("control", "show-onboarding", ());
        }
        CloseBehavior::Exit => {
            begin_quit();
            app.exit(0);
        }
        CloseBehavior::Hide => {
            let _ = win.hide();
        }
    }
}

/// Become a resident tray app: mark resident, build the tray, and optionally
/// show the dashboard. The caller destroys the overlay afterward (boot path).
pub fn go_resident(app: &tauri::AppHandle, show_dashboard: bool) {
    mark_resident();
    let _ = build_tray(app);
    if show_dashboard {
        show_or_create_dashboard(app);
    }
}
```

- [ ] **Step 4: Rewrite `setup_control` onto the new helpers**

In `src-tauri/src/control.rs`, replace the body of `setup_control` (keep its signature `pub fn setup_control(app: &tauri::App) -> tauri::Result<()>`) with:

```rust
pub fn setup_control(app: &tauri::App) -> tauri::Result<()> {
    ensure_shortcut();

    if let Some(overlay) = app.get_webview_window("overlay") {
        let _ = overlay.destroy();
    }

    let handle = app.handle();
    mark_resident();
    build_tray(handle)?;
    create_dashboard(handle)?; // --control always opens the dashboard
    Ok(())
}
```

(The old inline window-build + close-to-hide handler is now in `create_dashboard`; the old `build_tray(app)` call is replaced by `build_tray(handle)`.)

- [ ] **Step 5: Add the `prevent_exit` guard in `lib.rs`**

In `src-tauri/src/lib.rs`, replace the final builder tail:

```rust
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
```

with:

```rust
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|_app, event| {
            // Keep the tray-resident process alive when the last window closes;
            // an intentional quit sets the QUITTING flag to let the exit through.
            if let tauri::RunEvent::ExitRequested { api, .. } = event {
                if crate::control::should_prevent_exit() {
                    api.prevent_exit();
                }
            }
        });
```

- [ ] **Step 6: Verify it compiles and all tests pass**

Run: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib`
Expected: PASS. (No new unit tests here — this is window/tray/lifecycle wiring; correctness is confirmed by build + manual test. The `--control` path is exercised in Step 7.)

- [ ] **Step 7: Build and smoke-test `--control`**

Run: `export PATH="/c/Users/sager/.cargo/bin:$PATH" && npm run tauri build`
Expected: build succeeds; `src-tauri/target/release/startup-loading-bar.exe` is ~5 MB.

Manual: launch `startup-loading-bar.exe --control`. Confirm the dashboard window opens, the tray icon is present (check the `^` overflow), tray **Open** focuses the window, and tray **Quit** exits the process. (Close-button behavior is finished in Task 3 — for now closing emits an event no one handles yet, so the window just stays open; that's expected at this step.)

- [ ] **Step 8: Commit**

```bash
git add src-tauri/src/control.rs src-tauri/src/lib.rs
git commit -m "feat(control): resident lifecycle (AppHandle tray, prevent_exit, dashboard helpers)"
```

---

## Task 3: Boot handoff — finish_overlay, close handling, onboarding command

**Files:**
- Modify: `src-tauri/src/commands.rs`
- Modify: `src-tauri/src/lib.rs`
- Modify: `src/main.ts`

**Interfaces:**
- Consumes: `control::go_resident`, `control::should_show_dashboard`, `control::begin_quit` (Task 2/1).
- Produces:
  - `finish_overlay(app: tauri::AppHandle)` command.
  - `complete_onboarding(app: tauri::AppHandle, post_boot: String, close_action: String)` command.

- [ ] **Step 1: Add the two commands**

In `src-tauri/src/commands.rs`, add at the end (before `#[cfg(test)] mod tests`):

```rust
/// Called by the overlay frontend once the loading bar's completion sequence
/// finishes. Transitions this boot process into the resident tray app instead
/// of letting the window close (which would exit). Shows the dashboard on first
/// run or when `post_boot == "show"`.
#[tauri::command]
pub fn finish_overlay(app: tauri::AppHandle) {
    use tauri::Manager;
    let cfg = Config::load();
    let show = crate::control::should_show_dashboard(cfg.onboarded, &cfg.post_boot);
    crate::control::go_resident(&app, show);
    if let Some(overlay) = app.get_webview_window("overlay") {
        let _ = overlay.destroy();
    }
}

/// Persist the user's onboarding choices, mark onboarded, then perform the close
/// they just triggered (hide to tray, or quit). Inputs are sanitized to the two
/// allowed values each.
#[tauri::command]
pub fn complete_onboarding(app: tauri::AppHandle, post_boot: String, close_action: String) {
    use tauri::Manager;
    let mut cfg = Config::load();
    cfg.onboarded = true;
    cfg.post_boot = if post_boot == "tray" { "tray" } else { "show" }.to_string();
    cfg.close_action = if close_action == "exit" { "exit" } else { "minimize" }.to_string();
    let _ = cfg.save();

    if cfg.close_action == "exit" {
        crate::control::begin_quit();
        app.exit(0);
    } else if let Some(w) = app.get_webview_window("control") {
        let _ = w.hide();
    }
}
```

(`Config` is already imported in `commands.rs`.)

- [ ] **Step 2: Register the commands**

In `src-tauri/src/lib.rs`, extend the `tauri::generate_handler!` list:

```rust
        .invoke_handler(tauri::generate_handler![
            commands::get_startup_apps,
            commands::get_icons,
            commands::get_config,
            commands::open_system_target,
            commands::finish_overlay,
            commands::complete_onboarding
        ])
```

- [ ] **Step 3: Point the overlay's dismiss at `finish_overlay`**

In `src/main.ts`, in the `ready` event handler, replace:

```typescript
        renderer.showReady(ev.elapsed_secs, lingerSecs, () => {
          getCurrentWindow().close();
        });
```

with:

```typescript
        renderer.showReady(ev.elapsed_secs, lingerSecs, () => {
          // Hand off to Rust: become the resident tray app instead of closing
          // (closing the only window would exit the process).
          invoke("finish_overlay").catch((e) =>
            console.error("[overlay] finish_overlay failed:", e)
          );
        });
```

If `getCurrentWindow` is now unused, remove its import line (`import { getCurrentWindow } from "@tauri-apps/api/window";`).

- [ ] **Step 4: Verify it compiles and tests pass**

Run: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib` then `npx vitest run`
Expected: PASS for both (no new unit tests — boot/lifecycle is build+manual; existing `order`/`layout`/`config`/`control` tests stay green).

- [ ] **Step 5: Build**

Run: `export PATH="/c/Users/sager/.cargo/bin:$PATH" && npm run tauri build`
Expected: build succeeds.

- [ ] **Step 6: Commit**

```bash
git add src-tauri/src/commands.rs src-tauri/src/lib.rs src/main.ts
git commit -m "feat(overlay): hand off to resident tray via finish_overlay; onboarding command"
```

---

## Task 4: Onboarding dialog UI

**Files:**
- Modify: `control.html`
- Modify: `src/control/control.css`
- Modify: `src/control/control.ts`

**Interfaces:**
- Consumes: `show-onboarding` event (emitted by `handle_close_request`), `complete_onboarding` command (Task 3).

- [ ] **Step 1: Add the modal markup**

In `control.html`, immediately before the closing `</main>` tag (after the `</section>`), add:

```html
      <div id="onboarding" class="ob-overlay" aria-hidden="true">
        <div class="ob-card" role="dialog" aria-modal="true" aria-labelledby="ob-title">
          <h2 id="ob-title">Before you go — how should this app behave?</h2>

          <fieldset class="ob-group">
            <legend>After the loading bar each startup:</legend>
            <label><input type="radio" name="post_boot" value="show" checked /> Show this dashboard</label>
            <label><input type="radio" name="post_boot" value="tray" /> Stay in the tray (open it yourself)</label>
          </fieldset>

          <fieldset class="ob-group">
            <legend>When you click the window's ✕:</legend>
            <label><input type="radio" name="close_action" value="minimize" checked /> Minimize to the tray</label>
            <label><input type="radio" name="close_action" value="exit" /> Close the app</label>
          </fieldset>

          <div class="ob-actions">
            <button id="ob-confirm">Save</button>
          </div>
        </div>
      </div>
```

- [ ] **Step 2: Add the modal styles**

In `src/control/control.css`, append:

```css
.ob-overlay {
  position: fixed; inset: 0; display: none;
  align-items: center; justify-content: center;
  background: rgba(0, 0, 0, 0.55);
}
.ob-overlay.show { display: flex; }
.ob-card {
  background: var(--cc-surface);
  border: 1px solid var(--cc-border);
  border-radius: 12px;
  padding: 22px 22px 18px;
  width: min(440px, 90vw);
}
.ob-card h2 { font-size: 16px; margin: 0 0 16px; }
.ob-group { border: none; margin: 0 0 14px; padding: 0; }
.ob-group legend { color: var(--cc-muted); font-size: 13px; margin-bottom: 8px; padding: 0; }
.ob-group label { display: flex; align-items: center; gap: 8px; font-size: 14px; padding: 5px 0; cursor: pointer; }
.ob-actions { display: flex; justify-content: flex-end; margin-top: 6px; }
#ob-confirm { background: var(--cc-accent); border-color: transparent; color: #06231a; }
#ob-confirm:hover { background: #15b87e; border-color: transparent; }
```

- [ ] **Step 3: Wire the dialog in `control.ts`**

In `src/control/control.ts`, replace the entire file with:

```typescript
import "./control.css";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

// Wire each Startup button to the Rust command that opens the Windows setting.
document.querySelectorAll<HTMLButtonElement>("button[data-target]").forEach((btn) => {
  btn.addEventListener("click", () => {
    const key = btn.dataset.target!;
    invoke("open_system_target", { key }).catch((e) =>
      console.error("[control] open_system_target failed:", e)
    );
  });
});

// First-run onboarding: Rust emits this when the window is closed before the
// user has chosen how the app should behave.
const overlay = document.getElementById("onboarding")!;
listen("show-onboarding", () => overlay.classList.add("show"));

document.getElementById("ob-confirm")!.addEventListener("click", () => {
  const postBoot = (document.querySelector('input[name="post_boot"]:checked') as HTMLInputElement).value;
  const closeAction = (document.querySelector('input[name="close_action"]:checked') as HTMLInputElement).value;
  // Rust persists the choice and then performs the close (hide or quit).
  invoke("complete_onboarding", { postBoot, closeAction }).catch((e) =>
    console.error("[control] complete_onboarding failed:", e)
  );
});
```

(Tauri converts the camelCase JS args `postBoot`/`closeAction` to the Rust snake_case `post_boot`/`close_action` params.)

- [ ] **Step 4: Run TS tests + build**

Run: `npx vitest run`
Expected: PASS (existing tests; no new ones — the dialog is DOM/IPC wiring verified manually).

Run: `export PATH="/c/Users/sager/.cargo/bin:$PATH" && npm run tauri build`
Expected: build succeeds and emits both `index.html` and `control.html` (multi-page Vite).

- [ ] **Step 5: Manual onboarding test**

Delete any existing config so `onboarded` is false:
`rm -f "$APPDATA/StartupLoadingBar/config.toml"` (Git Bash) — or delete `%APPDATA%\StartupLoadingBar\config.toml`.
Launch `startup-loading-bar.exe --control`. Click ✕ → the onboarding dialog appears. Pick options → **Save** → the window hides (minimize) or the app exits (close), matching the choice. Re-open via tray/shortcut and ✕ again → **no dialog** this time; it just performs the saved action.

- [ ] **Step 6: Commit**

```bash
git add control.html src/control/control.css src/control/control.ts
git commit -m "feat(control): first-run onboarding dialog (post-boot + close behavior)"
```

---

## Task 5: Single-instance "show existing" via a named event

Make a `--control` launch (Start Menu shortcut) **show the already-running resident instance's dashboard** instead of aborting silently. The boot process claims the singleton mutex and listens for a show-signal off the critical path.

**Files:**
- Modify: `src-tauri/src/control.rs`
- Modify: `src-tauri/src/lib.rs`

**Interfaces:**
- Consumes: `control::acquire_singleton` (existing), `control::show_or_create_dashboard` (Task 2).
- Produces:
  - `control::spawn_show_waiter(app: tauri::AppHandle)` — creates the named event + waits, showing the dashboard on each signal.
  - `control::signal_show() -> bool` — opens the named event and signals it; returns false if no resident instance.

- [ ] **Step 1: Add the event imports**

In `src-tauri/src/control.rs`, extend the Windows imports. Replace:

```rust
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Threading::CreateMutexW;
```

with:

```rust
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, OpenEventW, SetEvent, WaitForSingleObject, EVENT_MODIFY_STATE,
    INFINITE,
};
```

- [ ] **Step 2: Add `spawn_show_waiter` and `signal_show`**

In `src-tauri/src/control.rs`, add (place them after `acquire_singleton`):

```rust
const SHOW_EVENT_NAME: &str = r"Global\StartupLoadingBarShow";

/// Spawn a background thread that owns a named auto-reset event and, each time
/// it is signaled (by a second `--control` launch), shows/creates the dashboard
/// on the main thread. The resident instance calls this once.
pub fn spawn_show_waiter(app: tauri::AppHandle) {
    std::thread::spawn(move || unsafe {
        let name = HSTRING::from(SHOW_EVENT_NAME);
        // Auto-reset (false manual-reset), initially nonsignaled.
        let event = match CreateEventW(None, false, false, &name) {
            Ok(h) => h,
            Err(_) => return,
        };
        loop {
            if WaitForSingleObject(event, INFINITE) != WAIT_OBJECT_0 {
                break;
            }
            let app = app.clone();
            let _ = app.clone().run_on_main_thread(move || {
                show_or_create_dashboard(&app);
            });
        }
    });
}

/// Signal the resident instance to show its dashboard. Returns true if a resident
/// instance's event existed and was signaled.
pub fn signal_show() -> bool {
    unsafe {
        let name = HSTRING::from(SHOW_EVENT_NAME);
        match OpenEventW(EVENT_MODIFY_STATE, false, &name) {
            Ok(handle) => {
                let ok = SetEvent(handle).is_ok();
                let _ = CloseHandle(handle);
                ok
            }
            Err(_) => false,
        }
    }
}
```

- [ ] **Step 3: Spawn the waiter in `--control` setup**

Each resident process spawns the show-waiter exactly once. The `--control`
process does it in `setup_control`; the boot process does it in `lib.rs`
(Step 4). `go_resident` deliberately does **not** spawn it (the boot process
already holds the mutex and waiter before `go_resident` runs).

In `src-tauri/src/control.rs`, in `setup_control`, add the waiter spawn after
`mark_resident();` so that block reads:

```rust
    let handle = app.handle();
    mark_resident();
    spawn_show_waiter(handle.clone());
    build_tray(handle)?;
    create_dashboard(handle)?; // --control always opens the dashboard
    Ok(())
```

(Leave `go_resident` from Task 2 unchanged — no waiter there.)

- [ ] **Step 4: Boot process claims the singleton + waiter is reachable; `--control` already-running signals show**

In `src-tauri/src/lib.rs`, update the early `--control` guard in `run()`:

```rust
    // Control mode: if another instance is already resident, tell it to show its
    // dashboard and exit; otherwise we hold the singleton and become resident.
    let is_control = std::env::args().any(|a| a == "--control");
    if is_control && !crate::control::acquire_singleton() {
        crate::control::signal_show();
        return;
    }
```

Then, in the boot branch of the `.setup(...)` closure (the non-control path, after `win.show();` and after the monitor `std::thread::spawn`), add a block that claims the singleton off the critical path so a later `--control` can find and signal us:

```rust
            // Off the critical path: claim the singleton and listen for a
            // show-signal so the Start Menu shortcut focuses THIS instance
            // instead of starting a second one. (Cheap CreateMutexW — not the
            // single-instance plugin, so it never exits the process.)
            let signal_handle = app.handle().clone();
            std::thread::spawn(move || {
                if crate::control::acquire_singleton() {
                    crate::control::spawn_show_waiter(signal_handle);
                }
            });
```

Place this block right after the existing monitor `std::thread::spawn(move || { … });` and before `Ok(())`.

(Each process calls `acquire_singleton` exactly once: `--control` in `run()`, boot in this thread. The boot process's waiter is the one spawned here; `go_resident` — called later by `finish_overlay` — must **not** spawn another, or there would be two waiters on the same auto-reset event. Step 3 already keeps the waiter only in `setup_control`, so `go_resident` stays waiter-free.)

- [ ] **Step 5: Verify compile + tests**

Run: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib`
Expected: PASS (existing suite; the named-event code is integration-verified).

- [ ] **Step 6: Build**

Run: `export PATH="/c/Users/sager/.cargo/bin:$PATH" && npm run tauri build`
Expected: build succeeds.

- [ ] **Step 7: Manual single-instance test**

Launch `startup-loading-bar.exe --control` (instance A, dashboard shows). Hide it (✕ with minimize chosen, or tray). Launch `startup-loading-bar.exe --control` again (instance B). Expected: instance B exits immediately and instance A's dashboard re-appears/focuses (no second process, no second window). Verify with Task Manager that only one `startup-loading-bar.exe` remains.

- [ ] **Step 8: Commit**

```bash
git add src-tauri/src/control.rs src-tauri/src/lib.rs
git commit -m "feat(control): show the running instance on second --control via named event"
```

---

## Task 6: Full reboot verification

**Files:** none (verification only).

- [ ] **Step 1: Install the fresh build's launch entry**

Ensure `run_at_login` is on (default). Launch the overlay once normally (`startup-loading-bar.exe` no args) so `launch::sync` registers the Run key at the new release exe path, then let it finish.

- [ ] **Step 2: Clear onboarding to test first-run**

Delete `%APPDATA%\StartupLoadingBar\config.toml` so `onboarded` is false.

- [ ] **Step 3: Reboot and observe**

Restart Windows. Expected sequence:
1. The loading bar appears fast (unchanged) and fills as apps launch.
2. On "Ready", the bar fades and the **dashboard window appears** (first run).
3. Close it (✕) → onboarding dialog → choose options → Save.
4. The tray icon is present (check the `^` overflow); tray **Open** shows the dashboard; tray **Quit** exits.

- [ ] **Step 4: Reboot again and confirm remembered behavior**

Restart again. Expected: behavior matches the saved settings — `post_boot:"show"` shows the dashboard after the bar; `post_boot:"tray"` stays in the tray only. Clicking the Start Menu **Startup Loading Bar** shortcut focuses the already-running instance (no second process). The ✕ obeys the saved `close_action`.

- [ ] **Step 5: Done**

No commit. Record the outcome in the session/progress notes.

---

## Self-Review

**Spec coverage:**
- One process: bar → resident tail → Task 3 (`finish_overlay`) + Task 2 (`go_resident`, `prevent_exit`).
- First-run shows dashboard + onboarding on close → Task 1 (`should_show_dashboard`, `close_behavior`), Task 3 (`finish_overlay` show logic), Task 4 (dialog), Task 3 (`complete_onboarding`).
- Settings `onboarded`/`post_boot`/`close_action` → Task 1 (fields + defaults + fallback) ; written by `complete_onboarding` (Task 3).
- Residency = zero webview when idle (`prevent_exit` + lazy dashboard) → Task 2.
- Dashboard X = onboard/exit/hide → Task 2 (`handle_close_request`) + Task 1 (`close_behavior`).
- Single-instance "show existing" via named event (not the plugin) → Task 5.
- `run_in_tray` dropped; residency implied → reflected: no such field added.
- Startup summary out of scope → not in plan (follow-up spec).

**Placeholder scan:** none — every step has concrete code/commands. (Waiter ownership is stated once: `setup_control` spawns it for `--control`; the `lib.rs` boot thread spawns it for boot; `go_resident` never does.)

**Type consistency:** `build_tray(&AppHandle)` defined in Task 2, called in Task 2 (`go_resident`, `setup_control`); `should_show_dashboard`/`close_behavior`/`CloseBehavior` defined in Task 1, used in Tasks 2–3; `go_resident(&AppHandle, bool)` defined Task 2, called Task 3; `finish_overlay`/`complete_onboarding` defined Task 3, registered Task 3, invoked from `main.ts`/`control.ts` (Tasks 3–4); `spawn_show_waiter(AppHandle)`/`signal_show()` defined Task 5, used Task 5; `mark_resident`/`begin_quit`/`should_prevent_exit` defined Task 2, used Tasks 2–3 and `lib.rs`.
