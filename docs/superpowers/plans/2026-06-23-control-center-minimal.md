# Minimal Control Center Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add a Control Center window (opened via `--control`, tray, and a Start Menu shortcut) whose Startup section deep-links to Windows' own settings — the foundation for theming and a functional Startup Manager later.

**Architecture:** One `tauri::Builder` (so `generate_context!` is called once); the `setup` closure branches on a `--control` CLI flag — default builds the existing overlay flow, `--control` builds the Control Center (window + tray) and skips the overlay/monitor. A small named-mutex guard runs only in control mode. The Startup buttons call one Rust command that shells out to `explorer.exe`/`control.exe`.

**Tech Stack:** Tauri v2 (Rust + WebView2), vanilla TypeScript + Vite (multi-page), `windows` crate.

## Global Constraints

- Default launch (no flag) = overlay/boot flow, **unchanged**; `--control` = Control Center. The onlogon task keeps launching with no args.
- No new crates. Enable the `tray-icon` feature on the existing `tauri` dependency.
- The `control` window label MUST be added to `src-tauri/capabilities/default.json` `windows` or `invoke` silently fails.
- Single-instance logic runs ONLY in control mode (never on the boot/overlay path).
- Rust tests: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib`
- TS build check: `npm run build`
- Production build / final check: `npm run tauri build`
- TDD for pure logic; window/tray/mutex/shortcut are integration, verified by launching `--control`.

---

### Task 1: `open_system_target` command + pure key→argv map

**Files:**
- Modify: `src-tauri/src/commands.rs`
- Modify: `src-tauri/src/lib.rs` (register the command)

**Interfaces:**
- Produces: `open_system_target(key: String) -> Result<(), String>` (Tauri command); pure helper `system_target_argv(key: &str) -> Option<(&'static str, &'static [&'static str])>`.

- [ ] **Step 1: Write the failing test**

Add a `tests` module at the end of `src-tauri/src/commands.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_targets_map_to_commands() {
        assert_eq!(
            system_target_argv("startup-apps"),
            Some(("explorer.exe", &["ms-settings:startupapps"][..]))
        );
        assert_eq!(
            system_target_argv("startup-folder"),
            Some(("explorer.exe", &["shell:startup"][..]))
        );
        assert_eq!(
            system_target_argv("power"),
            Some(("explorer.exe", &["ms-settings:powersleep"][..]))
        );
        assert_eq!(
            system_target_argv("power-classic"),
            Some(("control.exe", &["powercfg.cpl"][..]))
        );
    }

    #[test]
    fn unknown_target_is_none() {
        assert_eq!(system_target_argv("nope"), None);
    }
}
```

- [ ] **Step 2: Run the test to verify it fails**

Run: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib commands`
Expected: compile error — `system_target_argv` not found.

- [ ] **Step 3: Implement the helper and command**

At the top of `src-tauri/src/commands.rs`, add the import and constant (below the existing `use` lines):

```rust
use std::os::windows::process::CommandExt;

/// Suppress a transient console window when spawning helper processes.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
```

Then add, above the `#[cfg(test)]` module:

```rust
/// Map a known settings key to (program, args). Pure + unit-tested.
fn system_target_argv(key: &str) -> Option<(&'static str, &'static [&'static str])> {
    match key {
        "startup-apps" => Some(("explorer.exe", &["ms-settings:startupapps"])),
        "startup-folder" => Some(("explorer.exe", &["shell:startup"])),
        "power" => Some(("explorer.exe", &["ms-settings:powersleep"])),
        "power-classic" => Some(("control.exe", &["powercfg.cpl"])),
        _ => None,
    }
}

/// Open a known Windows settings target by key (used by the Control Center's
/// Startup section). Returns an error for unknown keys; never blocks.
#[tauri::command]
pub fn open_system_target(key: String) -> Result<(), String> {
    let (program, args) = system_target_argv(&key).ok_or_else(|| format!("unknown target: {key}"))?;
    std::process::Command::new(program)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}
```

- [ ] **Step 4: Register the command in `lib.rs`**

In `src-tauri/src/lib.rs`, add `commands::open_system_target` to the existing `tauri::generate_handler!` list:

```rust
        .invoke_handler(tauri::generate_handler![
            commands::get_startup_apps,
            commands::get_icons,
            commands::get_config,
            commands::open_system_target
        ])
```

- [ ] **Step 5: Run tests to verify they pass**

Run: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib commands`
Expected: PASS (2 tests). Run `cargo build --manifest-path "src-tauri/Cargo.toml"` to confirm the whole crate still compiles.

- [ ] **Step 6: Commit**

```bash
git add src-tauri/src/commands.rs src-tauri/src/lib.rs
git commit -m "feat(control): open_system_target command for Windows settings deep-links"
```

---

### Task 2: Control Center frontend page (multi-page Vite)

**Files:**
- Create: `control.html` (repo root)
- Create: `src/control/control.ts`
- Create: `src/control/control.css`
- Modify: `vite.config.ts`

**Interfaces:**
- Consumes: `open_system_target` (Task 1) via `invoke`.
- Produces: a `control.html` bundle entry (built into `dist/control.html`).

- [ ] **Step 1: Create `control.html`**

```html
<!doctype html>
<html lang="en">
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <title>Startup Loading Bar — Control Center</title>
  </head>
  <body>
    <main id="app">
      <h1>Startup Loading Bar</h1>
      <section class="card">
        <h2>Startup</h2>
        <p class="muted">Manage what runs at startup. These open Windows' own settings for now.</p>
        <div class="actions">
          <button data-target="startup-apps">Startup Apps</button>
          <button data-target="startup-folder">Startup Folder</button>
          <button data-target="power">Power &amp; Sleep</button>
          <button data-target="power-classic">Classic Power Options</button>
        </div>
      </section>
    </main>
    <script type="module" src="/src/control/control.ts"></script>
  </body>
</html>
```

- [ ] **Step 2: Create `src/control/control.ts`**

```typescript
import "./control.css";
import { invoke } from "@tauri-apps/api/core";

// Wire each Startup button to the Rust command that opens the Windows setting.
document.querySelectorAll<HTMLButtonElement>("button[data-target]").forEach((btn) => {
  btn.addEventListener("click", () => {
    const key = btn.dataset.target!;
    invoke("open_system_target", { key }).catch((e) =>
      console.error("[control] open_system_target failed:", e)
    );
  });
});
```

- [ ] **Step 3: Create `src/control/control.css`**

Neutral styling driven by CSS custom properties, so the theming project can restyle it by overriding the variables:

```css
:root {
  --cc-bg: #14181f;
  --cc-surface: #1c222c;
  --cc-text: #e6ebf2;
  --cc-muted: #9aa6b6;
  --cc-accent: #18c98b;
  --cc-border: rgba(255, 255, 255, 0.1);
  color-scheme: dark;
}
* { box-sizing: border-box; }
html, body { margin: 0; height: 100%; }
body {
  background: var(--cc-bg);
  color: var(--cc-text);
  font-family: "Segoe UI", system-ui, sans-serif;
}
#app { max-width: 760px; margin: 0 auto; padding: 28px 24px; }
h1 { font-size: 20px; margin: 0 0 20px; }
.card {
  background: var(--cc-surface);
  border: 1px solid var(--cc-border);
  border-radius: 12px;
  padding: 18px 18px 20px;
}
.card h2 { font-size: 15px; margin: 0 0 4px; }
.muted { color: var(--cc-muted); font-size: 13px; margin: 0 0 14px; }
.actions { display: flex; flex-wrap: wrap; gap: 10px; }
button {
  appearance: none;
  cursor: pointer;
  font: 600 13px "Segoe UI", system-ui, sans-serif;
  color: var(--cc-text);
  background: #232b37;
  border: 1px solid var(--cc-border);
  border-radius: 8px;
  padding: 9px 14px;
  transition: background 0.15s, border-color 0.15s;
}
button:hover { background: #2b3543; border-color: var(--cc-accent); }
```

- [ ] **Step 4: Make Vite multi-page**

In `vite.config.ts`, add a `build` block inside the returned config object (e.g. right after the `server: { ... }` block). The keys are relative to the project root:

```typescript
  build: {
    rollupOptions: {
      input: {
        main: "index.html",
        control: "control.html",
      },
    },
  },
```

- [ ] **Step 5: Verify the build emits both pages**

Run: `npm run build`
Expected: completes successfully and produces both `dist/index.html` and `dist/control.html`. Confirm with: `ls dist/index.html dist/control.html` (Bash) — both exist.

- [ ] **Step 6: Commit**

```bash
git add control.html src/control/control.ts src/control/control.css vite.config.ts
git commit -m "feat(control): Control Center page with Windows-settings buttons (multi-page Vite)"
```

---

### Task 3: Control mode — dispatch + window + capability

**Files:**
- Create: `src-tauri/src/control.rs`
- Modify: `src-tauri/src/lib.rs`
- Modify: `src-tauri/capabilities/default.json`

**Interfaces:**
- Consumes: `open_system_target` (Task 1), `control.html` bundle (Task 2).
- Produces: `crate::control::setup_control(app: &tauri::App) -> tauri::Result<()>`; a `--control` launch mode.

- [ ] **Step 1: Add the `control` window to capabilities**

In `src-tauri/capabilities/default.json`, add `"control"` to the `windows` array:

```json
  "windows": ["overlay", "main", "control"],
```

- [ ] **Step 2: Create `src-tauri/src/control.rs`**

```rust
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

/// Build the Control Center window. In control mode the overlay window (auto-
/// created from tauri.conf) is unused, so destroy it to avoid an invisible
/// window keeping the app alive.
pub fn setup_control(app: &tauri::App) -> tauri::Result<()> {
    if let Some(overlay) = app.get_webview_window("overlay") {
        let _ = overlay.destroy();
    }

    WebviewWindowBuilder::new(app, "control", WebviewUrl::App("control.html".into()))
        .title("Startup Loading Bar")
        .inner_size(900.0, 600.0)
        .resizable(true)
        .build()?;

    Ok(())
}
```

- [ ] **Step 3: Add the module and branch the setup in `lib.rs`**

In `src-tauri/src/lib.rs`, add the module near the other `pub mod` lines:

```rust
pub mod control;
```

Then change `run()` so the `setup` closure branches on the `--control` flag. Replace the current `.setup(|app| { ... })` body so it reads:

```rust
            let control_mode = std::env::args().any(|a| a == "--control");
            if control_mode {
                crate::control::setup_control(app)?;
                return Ok(());
            }

            // ----- existing overlay setup below, unchanged -----
            use tauri::Manager;
            if let Some(win) = app.get_webview_window("overlay") {
                // (… the entire current overlay setup body stays exactly as-is …)
            }
            // (… including the std::thread::spawn monitor block …)
            Ok(())
```

Keep every existing line of the overlay setup (window sizing/show + the monitor thread) intact below the `control_mode` early-return. Do not move `lower_priority()` — it stays at the very top of `run()` as today (harmless in control mode).

- [ ] **Step 4: Verify it compiles**

Run: `cargo build --manifest-path "src-tauri/Cargo.toml"`
Expected: builds cleanly. Run `cargo test --manifest-path "src-tauri/Cargo.toml" --lib` — still passes (no behavior change to tested code).

- [ ] **Step 5: Manual launch test**

Run: `npm run tauri build`, then launch the built exe with the flag:
`& "src-tauri/target/release/startup-loading-bar.exe" --control`
Expected: a Control Center window opens showing the Startup buttons; clicking each opens the matching Windows page (Startup Apps, Startup folder, Power & sleep, classic Power Options). (No tray yet — closing the window exits the app; that's expected until Task 4.)

- [ ] **Step 6: Commit**

```bash
git add src-tauri/src/control.rs src-tauri/src/lib.rs src-tauri/capabilities/default.json
git commit -m "feat(control): --control launch mode opens the Control Center window"
```

---

### Task 4: Tray, hide-on-close, single-instance, shortcut

**Files:**
- Modify: `src-tauri/Cargo.toml` (enable `tray-icon` feature)
- Modify: `src-tauri/src/control.rs`
- Modify: `src-tauri/src/lib.rs` (mutex guard before the builder)

**Interfaces:**
- Consumes: `setup_control` (Task 3).
- Produces: `crate::control::acquire_singleton() -> bool`; tray + hide-on-close behavior.

- [ ] **Step 1: Enable the tray feature**

In `src-tauri/Cargo.toml`, change the `tauri` dependency line:

```toml
tauri = { version = "2", features = ["tray-icon"] }
```

- [ ] **Step 2: Add tray, hide-on-close, mutex, and shortcut to `control.rs`**

Replace the entire contents of `src-tauri/src/control.rs` with:

```rust
use std::os::windows::process::CommandExt;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

use windows::core::HSTRING;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Threading::CreateMutexW;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Control-mode single-instance guard. Creates a named mutex; if it already
/// exists another Control Center is running and this launch should abort. Only
/// ever called in control mode, so it cannot affect the boot/overlay path.
/// Fails open (returns true) on any error.
pub fn acquire_singleton() -> bool {
    unsafe {
        let name = HSTRING::from(r"Global\StartupLoadingBarControl");
        match CreateMutexW(None, true, &name) {
            Ok(handle) => {
                if GetLastError() == ERROR_ALREADY_EXISTS {
                    let _ = CloseHandle(handle);
                    false
                } else {
                    // Keep the mutex for the process lifetime.
                    std::mem::forget(handle);
                    true
                }
            }
            Err(_) => true,
        }
    }
}

/// Build the Control Center window + tray. The overlay window (auto-created from
/// tauri.conf) is unused in control mode, so destroy it.
pub fn setup_control(app: &tauri::App) -> tauri::Result<()> {
    ensure_shortcut();

    if let Some(overlay) = app.get_webview_window("overlay") {
        let _ = overlay.destroy();
    }

    let win = WebviewWindowBuilder::new(app, "control", WebviewUrl::App("control.html".into()))
        .title("Startup Loading Bar")
        .inner_size(900.0, 600.0)
        .resizable(true)
        .build()?;

    // Close hides to the tray instead of exiting.
    let hidden = win.clone();
    win.on_window_event(move |event| {
        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            let _ = hidden.hide();
        }
    });

    build_tray(app)?;
    Ok(())
}

fn build_tray(app: &tauri::App) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open Control Center", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &quit])?;

    let icon = app
        .default_window_icon()
        .cloned()
        .expect("bundled default window icon");

    TrayIconBuilder::new()
        .icon(icon)
        .tooltip("Startup Loading Bar")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => {
                if let Some(w) = app.get_webview_window("control") {
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)?;
    Ok(())
}

/// Idempotently ensure a Start Menu shortcut launches the Control Center
/// (`<exe> --control`). Best-effort: any failure is ignored.
fn ensure_shortcut() {
    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(_) => return,
    };
    let appdata = match std::env::var("APPDATA") {
        Ok(v) => v,
        Err(_) => return,
    };
    let lnk = format!(
        r"{appdata}\Microsoft\Windows\Start Menu\Programs\Startup Loading Bar.lnk"
    );
    if std::path::Path::new(&lnk).exists() {
        return;
    }
    let ps = format!(
        "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{lnk}'); \
         $s.TargetPath='{exe}'; $s.Arguments='--control'; $s.Save()",
        lnk = lnk,
        exe = exe.display()
    );
    let _ = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &ps])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}
```

- [ ] **Step 3: Engage the mutex guard in `lib.rs`**

In `src-tauri/src/lib.rs`, at the very start of `run()` (before `tauri::Builder`), add the control-mode guard. Place it just after the existing `lower_priority()` call:

```rust
    crate::launch::lower_priority();

    // Control mode: abort if another Control Center is already running.
    if std::env::args().any(|a| a == "--control") && !crate::control::acquire_singleton() {
        return;
    }
```

- [ ] **Step 4: Verify it compiles and tests pass**

Run: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib`
Expected: PASS (no test regressions; the new code is integration-only).

- [ ] **Step 5: Production build**

Run: `npm run tauri build`
Expected: exits 0; `src-tauri/target/release/startup-loading-bar.exe` is ~4–5 MB.

- [ ] **Step 6: Manual verification**

Launch `& "src-tauri/target/release/startup-loading-bar.exe" --control` and confirm:
- A tray icon appears; its menu has *Open Control Center* and *Quit*.
- Closing the window hides it (app stays alive); *Open Control Center* re-shows it; *Quit* exits.
- Launching `--control` a second time while it's running does NOT create a second process/tray.
- A Start Menu entry "Startup Loading Bar" now exists and launches the Control Center.
- Reboot once: the boot overlay still appears and behaves exactly as before (control mode is fully separate).

- [ ] **Step 7: Commit**

```bash
git add src-tauri/Cargo.toml src-tauri/src/control.rs src-tauri/src/lib.rs
git commit -m "feat(control): tray, hide-on-close, single-instance, and Start Menu shortcut"
```

---

## Self-Review

**Spec coverage:**
- Second `control` window + own page → Tasks 2, 3.
- `--control` launch mode, overlay path unchanged → Task 3 (branch + early return).
- Tray (Open / Quit), close-hides-to-tray → Task 4.
- Self-installing Start Menu shortcut → Task 4 (`ensure_shortcut`).
- Control-only single-instance via named mutex → Task 4 (`acquire_singleton`, guarded by the `--control` check).
- Startup section deep links (startup-apps / startup-folder / power / power-classic) → Task 1 (map) + Task 2 (buttons).
- Theming hook (CSS variables, structured markup) → Task 2 CSS.
- Capability includes `control` → Task 3 Step 1.
- Out-of-scope items (custom listing, theming, stay-in-tray-after-boot, perf-log) → not present. Correct.

**Placeholder scan:** none — every step has concrete code/commands. (Task 3 Step 3 intentionally preserves the existing overlay setup body verbatim rather than reprinting it, with an explicit instruction not to change it.)

**Type consistency:** `system_target_argv` signature identical in Task 1 def and its test; `open_system_target` registered (Task 1) matches the command name invoked from `control.ts` (Task 2); `setup_control`/`acquire_singleton` signatures consistent between `control.rs` (Tasks 3/4) and their callers in `lib.rs`; `CREATE_NO_WINDOW` defined in each file that uses it (commands.rs, control.rs).
