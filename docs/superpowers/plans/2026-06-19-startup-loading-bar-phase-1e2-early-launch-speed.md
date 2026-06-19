# Phase 1E-2 — Early Launch & Build Speed Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let the user opt into launching the overlay near the front of startup (one UAC prompt → a high-priority logon Scheduled Task), and shave our own cold-start with release-profile flags.

**Architecture:** A self-elevating CLI path: `--request-early-launch` (non-elevated) re-launches the exe elevated via `ShellExecute "runas"`; the elevated `--install-early-launch` creates a `/rl highest` logon Scheduled Task and removes the HKCU `Run` fallback. Flags are handled in `main()` before Tauri starts. Convenience `.cmd` scripts invoke them now; the polished in-app toggle is Phase 2. Build speed comes from a tuned `[profile.release]`.

**Tech Stack:** Rust + Tauri v2; `windows` crate (`ShellExecuteW`), `schtasks`; building on Phase 1D's `launch.rs`.

## Global Constraints
- Windows-only; cargo at `C:\Users\sager\.cargo\bin\cargo.exe` if not on PATH; lib crate `startup_loading_bar_lib`.
- When a task adds a dependency or a `windows` crate feature, **commit `Cargo.lock`**.
- Scheduled-task creation requires elevation (confirmed) — the `Run` key remains the zero-admin default; early launch is opt-in.
- Recommended sequencing: land **Plan 1E-1 first** (it rewrites `monitor`/`commands`); this plan is independent of those files but assumes a building tree.

---

## File Structure
- `src-tauri/Cargo.toml` *(modify)* — `[profile.release]`; add `Win32_UI_Shell` + `Win32_UI_WindowsAndMessaging` windows features.
- `src-tauri/src/launch.rs` *(modify)* — `install_early_launch`, `uninstall_early_launch`, `relaunch_elevated`.
- `src-tauri/src/main.rs` *(modify)* — parse early-launch CLI flags before `run()`.
- `scripts/enable-early-launch.cmd`, `scripts/disable-early-launch.cmd` *(new)*.

---

## Task 1: Release-profile build speed

**Files:**
- Modify: `src-tauri/Cargo.toml`

- [ ] **Step 1: Append a release profile** to `src-tauri/Cargo.toml`:

```toml
[profile.release]
opt-level = 3
lto = true
codegen-units = 1
strip = true
panic = "abort"
```

- [ ] **Step 2: Build release to verify it compiles cleanly**

Run (Git Bash): `export PATH="/c/Users/sager/.cargo/bin:$PATH" && npm run tauri build 2>&1 | tail -5`
Expected: a successful release build producing the exe + MSI/NSIS bundles.
If `panic = "abort"` causes any Tauri/plugin build error, remove just that line and rebuild (the other flags are the main size/speed win). Report if you had to drop it.

- [ ] **Step 3: Commit**

```bash
git add src-tauri/Cargo.toml src-tauri/Cargo.lock
git commit -m "perf: tuned release profile (lto, opt-level, strip)"
```

---

## Task 2: Early-launch functions in launch.rs

**Files:**
- Modify: `src-tauri/src/launch.rs`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`

**Interfaces:**
- Produces:
  - `launch::install_early_launch() -> std::io::Result<bool>` (run elevated)
  - `launch::uninstall_early_launch() -> std::io::Result<bool>` (run elevated)
  - `launch::relaunch_elevated(flag: &str) -> std::io::Result<bool>` (non-elevated; triggers UAC)

- [ ] **Step 1: Add windows features** to the `windows` dependency in `src-tauri/Cargo.toml` (merge into the existing `features` list):

```toml
windows = { version = "0.58", features = [
  "Win32_Foundation",
  "Win32_System_Com",
  "Win32_System_TaskScheduler",
  "Win32_System_Ole",
  "Win32_UI_Shell",
  "Win32_UI_WindowsAndMessaging",
] }
```

- [ ] **Step 2: Implement** the early-launch functions — append to `src-tauri/src/launch.rs` (reuses the existing `TASK_NAME`, `CREATE_NO_WINDOW`, `unregister_run_key`, `unregister_scheduled_task`):

```rust
use windows::core::HSTRING;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_NORMAL;

/// Create the high-priority logon Scheduled Task (REQUIRES elevation) pointing
/// at the current exe, and remove the HKCU Run fallback so we don't double-launch.
/// Returns Ok(true) on success.
pub fn install_early_launch() -> std::io::Result<bool> {
    let exe = std::env::current_exe()?;
    let tr = format!("\"{}\"", exe.to_string_lossy());
    let status = Command::new("schtasks")
        .args([
            "/create", "/tn", TASK_NAME, "/tr", &tr,
            "/sc", "onlogon", "/rl", "highest", "/f",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .status()?;
    if status.success() {
        let _ = unregister_run_key(); // the task supersedes the Run key
    }
    Ok(status.success())
}

/// Remove the logon Scheduled Task (REQUIRES elevation). After this, normal
/// `sync(run_at_login)` re-establishes the Run-key fallback on next launch.
pub fn uninstall_early_launch() -> std::io::Result<bool> {
    unregister_scheduled_task()
}

/// Re-launch ourselves elevated to execute `flag` (e.g. "--install-early-launch").
/// Triggers a single UAC prompt. Returns Ok(true) if the elevated process was
/// started (the user may still cancel UAC, which returns Ok(false)).
pub fn relaunch_elevated(flag: &str) -> std::io::Result<bool> {
    let exe = std::env::current_exe()?;
    let exe_w = HSTRING::from(exe.as_os_str());
    let verb = HSTRING::from("runas");
    let params = HSTRING::from(flag);
    let hinst = unsafe {
        ShellExecuteW(HWND::default(), &verb, &exe_w, &params, None, SW_NORMAL)
    };
    // ShellExecuteW returns an HINSTANCE; a value > 32 indicates success.
    Ok(hinst.0 as isize > 32)
}
```

> **`windows` 0.58 API verification:** `ShellExecuteW(hwnd, lpoperation, lpfile, lpparameters, lpdirectory, nshowcmd) -> HINSTANCE`, params accept `&HSTRING` (via `Param<PCWSTR>`), `SW_NORMAL: SHOW_WINDOW_CMD`, `HINSTANCE.0` is a pointer cast to `isize`. If signatures differ, `cargo doc -p windows --open` (Win32::UI::Shell) and adjust; intent: ShellExecute the current exe with verb "runas" and `flag` as the parameter. Report any change.

- [ ] **Step 3: Build**

Run: `cargo build -p startup-loading-bar 2>&1 | tail -5`
Expected: clean build (the new windows features resolve).

- [ ] **Step 4: Commit**

```bash
git add src-tauri/Cargo.toml src-tauri/Cargo.lock src-tauri/src/launch.rs
git commit -m "feat(launch): elevated early-launch install/uninstall + self-elevate"
```

---

## Task 3: CLI flag handling in main.rs

**Files:**
- Modify: `src-tauri/src/main.rs`

**Interfaces:**
- Consumes: `launch::{install_early_launch, uninstall_early_launch, relaunch_elevated}`

- [ ] **Step 1: READ** `src-tauri/src/main.rs` (scaffold form is roughly):

```rust
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    startup_loading_bar_lib::run()
}
```

- [ ] **Step 2: Implement** flag handling BEFORE `run()` (so it executes regardless of any running overlay instance — this runs before Tauri/single-instance initializes):

```rust
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Early-launch management flags are handled here, before the Tauri app (and
    // its single-instance guard) starts, then the process exits.
    if let Some(flag) = std::env::args().nth(1) {
        match flag.as_str() {
            // Elevated workers (invoked via relaunch_elevated under UAC):
            "--install-early-launch" => {
                let _ = startup_loading_bar_lib::launch::install_early_launch();
                return;
            }
            "--uninstall-early-launch" => {
                let _ = startup_loading_bar_lib::launch::uninstall_early_launch();
                return;
            }
            // Non-elevated entry points (trigger UAC, then exit):
            "--request-early-launch" => {
                let _ = startup_loading_bar_lib::launch::relaunch_elevated("--install-early-launch");
                return;
            }
            "--revoke-early-launch" => {
                let _ = startup_loading_bar_lib::launch::relaunch_elevated("--uninstall-early-launch");
                return;
            }
            _ => {}
        }
    }

    startup_loading_bar_lib::run()
}
```

- [ ] **Step 3: Build**

Run: `cargo build -p startup-loading-bar 2>&1 | tail -5`
Expected: clean build.

- [ ] **Step 4: Commit**

```bash
git add src-tauri/src/main.rs
git commit -m "feat: early-launch CLI flags (install/uninstall/request/revoke)"
```

---

## Task 4: Trigger scripts + manual verification

**Files:**
- Create: `scripts/enable-early-launch.cmd`, `scripts/disable-early-launch.cmd`

- [ ] **Step 1: Create `scripts/enable-early-launch.cmd`:**

```bat
@echo off
REM One-click "Enable early launch": prompts for admin once, then registers a
REM high-priority logon scheduled task so the overlay starts near the front.
set "EXE=%~dp0..\src-tauri\target\release\startup-loading-bar.exe"
if not exist "%EXE%" set "EXE=%~dp0..\src-tauri\target\debug\startup-loading-bar.exe"
if not exist "%EXE%" (
  echo Build the app first: npm run tauri build
  pause
  exit /b 1
)
"%EXE%" --request-early-launch
echo Approve the UAC prompt to enable early launch.
```

- [ ] **Step 2: Create `scripts/disable-early-launch.cmd`:**

```bat
@echo off
REM Disable early launch (removes the scheduled task). Prompts for admin once.
set "EXE=%~dp0..\src-tauri\target\release\startup-loading-bar.exe"
if not exist "%EXE%" set "EXE=%~dp0..\src-tauri\target\debug\startup-loading-bar.exe"
if not exist "%EXE%" (
  echo Build the app first: npm run tauri build
  pause
  exit /b 1
)
"%EXE%" --revoke-early-launch
echo Approve the UAC prompt to disable early launch.
```

- [ ] **Step 3: Manual verification** (requires a real UAC prompt — document the result):
  1. Build release: `export PATH="/c/Users/sager/.cargo/bin:$PATH" && npm run tauri build`.
  2. Run `scripts\enable-early-launch.cmd`, approve UAC.
  3. Confirm the task exists and is high-priority:
     `schtasks /query /tn StartupLoadingBar /v /fo list` → "Run Level: Highest", "Task To Run" = the exe, schedule "At logon".
  4. Confirm the Run key was removed:
     `reg query "HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Run" /v StartupLoadingBar` → should report it does NOT exist.
  5. Run `scripts\disable-early-launch.cmd`, approve UAC; confirm `schtasks /query /tn StartupLoadingBar` now reports the task is gone.
  6. **Reboot test:** with early launch enabled, confirm the overlay appears noticeably earlier than the prior `Run`-key behavior. Record where it lands relative to other startup apps (this informs whether the Phase-1E §"native splash" follow-up is needed).

- [ ] **Step 4: Commit**

```bash
git add scripts/enable-early-launch.cmd scripts/disable-early-launch.cmd
git commit -m "feat: enable/disable early-launch trigger scripts"
```

---

## Self-Review (completed during authoring)

**Spec coverage (Phase 1E §4 + §5.1):**
- High-priority logon scheduled task via one elevation → Tasks 2,3,4 ✅
- `Run` key stays default; task supersedes it (run-key removed on install) → Task 2 ✅
- Disable path → Tasks 2,3,4 ✅
- Minimal trigger now (scripts), polished toggle Phase 2 → Task 4 ✅
- Self-elevation (reusable by the Phase 2 in-app button) → Task 2 (`relaunch_elevated`) ✅
- Release-profile speed win (§5.1) → Task 1 ✅
- Icon-decouple speed win (§5.2) → **Plan 1E-1 Tasks 7–8** (it's coupled to the candidate/render path) ⚠️ intentional

**Placeholder scan:** Complete code/commands in every step. The `windows`-API verification note in Task 2 specifies intent + adjustment path (consistent with prior plans). Task 4 is manual-by-nature (UAC can't be unit-tested) with exact commands + expected output.

**Type consistency:** `install_early_launch`/`uninstall_early_launch`/`relaunch_elevated` signatures consistent between Task 2 (definition) and Task 3 (call sites). Reuses existing `launch.rs` items (`TASK_NAME`, `CREATE_NO_WINDOW`, `unregister_run_key`, `unregister_scheduled_task`) defined in Phase 1D. Flag strings match between `main.rs` (Task 3) and the scripts (Task 4): `--request-early-launch` / `--revoke-early-launch` (user-facing), `--install-early-launch` / `--uninstall-early-launch` (elevated workers).
