# Minimal Control Center (Slice 1) — window shell + surface Windows settings

**Date:** 2026-06-23
**Status:** Designed, approved — ready for implementation plan
**Parent:** `2026-06-17-startup-loading-bar-phase-2-design.md`

---

## Goal

Stand up a real **Control Center window** for the app — the home that the theming
engine and (later) a functional Startup Manager will live in. For this slice the
window is intentionally thin: it surfaces **Windows' own** startup/power settings
via deep links rather than managing anything itself. The value of this slice is
the *window + entry points*, built cheaply, ready to be themed next.

---

## In scope

- A second Tauri window `control` (decorated, resizable) with its own page.
- A `--control` launch mode (the boot/overlay path is unchanged).
- A **tray icon** (present while running in control mode): *Open Control Center*,
  *Quit*. Closing the window **hides to tray**; only *Quit* exits.
- A self-installing **Start Menu shortcut** (`… --control`) so the window is
  reachable after first launch.
- Control-mode **single-instance** guard (named mutex) so a second `--control`
  launch doesn't spawn a duplicate process/tray.
- A **Startup section** with buttons that open Windows settings:
  - Startup Apps → `explorer.exe ms-settings:startupapps`
  - Startup folder → `explorer.exe shell:startup`
  - Power & sleep → `explorer.exe ms-settings:powersleep`
  - Classic Power Options (Fast Startup lives here) → `control.exe powercfg.cpl`
- Neutral styling, structured so the **next project (theming)** can style both the
  overlay and this window.

## Out of scope (later slices / projects)

- Any custom startup-app listing or enable/disable/add/remove (later Startup
  Manager slices).
- Theming itself (the immediately-following project).
- "Stay resident in tray after boot" opt-in (deferred; the boot overlay path
  stays ephemeral and untouched in this slice).
- Per-app boot-impact / perf-log reading.
- Installer-integrated shortcut with arguments (we self-install the shortcut at
  runtime instead).

---

## Architecture

### Launch modes (one binary)

`lib.rs run()` dispatches on CLI args:

- **No flag (default)** → existing overlay/boot flow, unchanged. The onlogon task
  keeps launching with no args, so nothing about boot changes.
- **`--control`** → Control Center mode: engage the single-instance guard, create
  the `control` window, install the tray icon, ensure the Start Menu shortcut, and
  stay resident until *Quit*. No overlay, no monitor thread.

Rationale: keeping default = overlay means the validated, delicate boot path is
not touched, and single-instance/tray code only ever runs in control mode.

### Single-instance (control mode only)

A named mutex (`Global\StartupLoadingBarControl`) created **only** under
`--control`. If it already exists, another control instance is running, so the new
process exits immediately. The overlay/boot path never creates the mutex, so this
cannot regress the fast-startup path (the reason the single-instance *plugin* was
removed earlier). v1 limitation: a second launch while the window is hidden does
nothing visible — reach the window via the tray. (Proper "focus existing window"
is a small follow-up needing cross-process signalling.)

### Window lifecycle

- `control` window: decorated, resizable, ~900×600, created programmatically in
  control mode (not auto-created from config), shown on creation.
- **Close → hide** (intercept the close-requested event, `hide()` instead of
  destroy) so the app lives in the tray.
- Tray menu *Quit* → actually exit the process.

### Shortcut self-install

On `--control` startup, idempotently ensure a Start Menu shortcut exists pointing
at the current exe with the `--control` argument, via PowerShell + `WScript.Shell`
(no new crate):

```
%APPDATA%\Microsoft\Windows\Start Menu\Programs\Startup Loading Bar.lnk
  -> <current exe>  --control
```

The very first launch is done manually (the implementer creates the shortcut
during testing); thereafter the app keeps it present.

---

## Surfacing Windows settings

A single Tauri command opens a known target; the key→argv mapping is a pure,
unit-tested function:

```rust
/// Map a known settings key to (program, args). Pure + testable.
fn system_target_argv(key: &str) -> Option<(&'static str, &'static [&'static str])> {
    match key {
        "startup-apps"  => Some(("explorer.exe", &["ms-settings:startupapps"])),
        "startup-folder"=> Some(("explorer.exe", &["shell:startup"])),
        "power"         => Some(("explorer.exe", &["ms-settings:powersleep"])),
        "power-classic" => Some(("control.exe",  &["powercfg.cpl"])),
        _ => None,
    }
}

#[tauri::command]
fn open_system_target(key: String) -> Result<(), String> {
    let (program, args) = system_target_argv(&key).ok_or("unknown target")?;
    std::process::Command::new(program)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}
```

Unknown keys return an error (no command spawned).

---

## File structure

**Frontend**
- `control.html` (repo root, beside `index.html`) — Control Center page.
- `src/control/control.ts` — entry: wires buttons to `invoke("open_system_target", { key })`.
- `src/control/control.css` — neutral styling; CSS structured for later theming
  (semantic classes, CSS custom properties for colors).
- `vite.config.ts` — add `build.rollupOptions.input` with both `index.html` and
  `control.html` (multi-page).

**Rust (`src-tauri/src`)**
- `lib.rs` — mode dispatch (overlay vs control); the existing overlay setup moves
  behind the default branch unchanged.
- `control.rs` (new) — control-mode setup: window creation, tray, hide-on-close,
  shortcut install, mutex guard.
- `commands.rs` — add `open_system_target` + `system_target_argv` (+ its test).

---

## Testing

- **Unit:** `system_target_argv` — known keys map to the right (program, args);
  unknown keys return `None`.
- **Integration / manual:** windows, tray, mutex, and shortcut can't be
  unit-tested; verified by launching `--control` (window opens, buttons open the
  right Windows pages, close hides to tray, tray Quit exits, second `--control`
  launch doesn't duplicate), and a build that confirms multi-page bundling.

---

## Done =

Running the app with `--control` (or the Start Menu shortcut) opens a Control
Center window with a Startup section whose buttons open the correct Windows
settings pages; closing hides to the tray; tray *Quit* exits; a second launch
doesn't duplicate; and the boot overlay is completely unaffected. The window is
plain but structured so the next project — theming — can style it and the overlay
together.
