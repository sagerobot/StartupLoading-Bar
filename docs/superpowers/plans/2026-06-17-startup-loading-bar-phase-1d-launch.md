# Phase 1D — Launch + Completion Flow Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the app auto-launch at every login (via a logon scheduled task), run only one instance, persist minimal config, and finish with a satisfying completion animation → fade → lingering "✓ Ready (took Ns)" confirmation that auto-dismisses. This completes Phase 1.

**Architecture:** A `config` module (serde/TOML, TDD'd defaults + round-trip) stores settings under `%AppData%`. A `launch` module self-registers/unregisters a logon scheduled task via `schtasks`. Single-instance is enforced with `tauri-plugin-single-instance`. The frontend gains the `ready` handling: completion pulse, fade, confirmation chip, auto/click dismiss, then window close.

**Tech Stack:** Rust (`serde`, `toml`, `std::process::Command` for `schtasks`), `tauri-plugin-single-instance`, frontend TypeScript/CSS. Builds on 1A–1C.

**Depends on:** Phase 1A, 1B, 1C.

---

## File Structure

- `src-tauri/Cargo.toml` — add `toml`, `dirs`, `tauri-plugin-single-instance`
- `src-tauri/src/config.rs` — Config struct, defaults, load/save
- `src-tauri/src/launch.rs` — logon scheduled-task register/unregister/query
- `src-tauri/src/commands.rs` — add `get_config` command
- `src-tauri/src/lib.rs` — single-instance plugin, config load, self-register at login
- `src/main.ts` — ready/progress handling
- `src/glass/render.ts` — completion + confirmation rendering
- `src/glass/glass.css` — fade + chip styles

---

## Task 1: Config module (TDD)

**Files:**
- Modify: `src-tauri/Cargo.toml`, `src-tauri/src/lib.rs`
- Create: `src-tauri/src/config.rs`

- [ ] **Step 1: Add deps**

```toml
toml = "0.8"
dirs = "5"
```

- [ ] **Step 2: Write the failing tests**

In `config.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_sensible() {
        let c = Config::default();
        assert!(c.enabled);
        assert_eq!(c.theme, "glass");
        assert_eq!(c.confirmation_linger_secs, 5);
        assert!(c.run_at_login);
        assert_eq!(c.compression_mode, "current-keeps-name");
    }

    #[test]
    fn round_trips_through_toml() {
        let c = Config { confirmation_linger_secs: 9, ..Config::default() };
        let s = toml::to_string(&c).unwrap();
        let back: Config = toml::from_str(&s).unwrap();
        assert_eq!(back, c);
    }

    #[test]
    fn missing_fields_fall_back_to_defaults() {
        // An older/partial config file should still load.
        let back: Config = toml::from_str("theme = \"glass\"").unwrap();
        assert_eq!(back, Config::default());
    }
}
```

- [ ] **Step 3: Run tests to confirm failure**

Run: `cargo test -p startup-loading-bar config 2>&1 | head -20`
Expected: compile error (`Config` not found).

- [ ] **Step 4: Implement**

```rust
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub enabled: bool,
    pub theme: String,
    pub confirmation_linger_secs: u64,
    pub run_at_login: bool,
    pub compression_mode: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            theme: "glass".to_string(),
            confirmation_linger_secs: 5,
            run_at_login: true,
            compression_mode: "current-keeps-name".to_string(),
        }
    }
}

impl Config {
    pub fn config_path() -> PathBuf {
        let mut dir = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
        dir.push("StartupLoadingBar");
        dir.push("config.toml");
        dir
    }

    /// Load config, falling back to defaults if absent/unreadable/invalid.
    pub fn load() -> Self {
        let path = Self::config_path();
        match std::fs::read_to_string(&path) {
            Ok(s) => toml::from_str(&s).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    /// Persist config, creating the directory if needed.
    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let s = toml::to_string_pretty(self).expect("config serializes");
        std::fs::write(path, s)
    }
}
```

- [ ] **Step 5: Declare module + run tests**

Add `pub mod config;` to `lib.rs`. Run: `cargo test -p startup-loading-bar config 2>&1 | tail -15`
Expected: 3 tests PASS.

- [ ] **Step 6: Commit**

```bash
git add src-tauri/Cargo.toml src-tauri/src/config.rs src-tauri/src/lib.rs
git commit -m "feat(config): TOML config with defaults and round-trip"
```

---

## Task 2: Logon scheduled-task registration (launch)

**Files:**
- Create: `src-tauri/src/launch.rs`
- Modify: `src-tauri/src/lib.rs`

- [ ] **Step 1: Implement register/unregister/query via schtasks**

```rust
use std::process::Command;

const TASK_NAME: &str = "StartupLoadingBar";

/// Is our logon task already registered?
pub fn is_registered() -> bool {
    Command::new("schtasks")
        .args(["/query", "/tn", TASK_NAME])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Register a logon-triggered task that launches the current exe.
pub fn register() -> std::io::Result<bool> {
    let exe = std::env::current_exe()?;
    let exe_str = exe.to_string_lossy().to_string();
    let tr = format!("\"{exe_str}\"");
    let status = Command::new("schtasks")
        .args([
            "/create", "/tn", TASK_NAME,
            "/tr", &tr,
            "/sc", "onlogon",
            "/rl", "limited",
            "/f",
        ])
        .status()?;
    Ok(status.success())
}

/// Remove the logon task.
pub fn unregister() -> std::io::Result<bool> {
    let status = Command::new("schtasks")
        .args(["/delete", "/tn", TASK_NAME, "/f"])
        .status()?;
    Ok(status.success())
}

/// Reconcile registration with the desired state.
pub fn sync(run_at_login: bool) {
    let registered = is_registered();
    if run_at_login && !registered {
        let _ = register();
    } else if !run_at_login && registered {
        let _ = unregister();
    }
}
```

- [ ] **Step 2: Declare module + call `sync` at setup**

Add `pub mod launch;` to `lib.rs`. In `.setup`, after loading config:

```rust
let cfg = crate::config::Config::load();
crate::launch::sync(cfg.run_at_login);
```

- [ ] **Step 3: Build, then verify registration manually**

Run: `cargo build -p startup-loading-bar 2>&1 | tail -15` then `npm run tauri dev` once to trigger setup.
Then check: `schtasks /query /tn StartupLoadingBar`
Expected: the task is listed. (Clean up later with `schtasks /delete /tn StartupLoadingBar /f` if desired during dev.)

- [ ] **Step 4: Commit**

```bash
git add src-tauri/src/launch.rs src-tauri/src/lib.rs
git commit -m "feat(launch): logon scheduled-task self-registration"
```

---

## Task 3: Single-instance guard

**Files:**
- Modify: `src-tauri/Cargo.toml`, `src-tauri/src/lib.rs`

- [ ] **Step 1: Add the plugin**

```toml
tauri-plugin-single-instance = "2"
```

- [ ] **Step 2: Register it FIRST in the builder chain**

In `lib.rs`, the single-instance plugin must be the first `.plugin(...)` registered:

```rust
.plugin(tauri_plugin_single_instance::init(|_app, _argv, _cwd| {
    // A second launch (e.g., manual run while the logon task instance exists)
    // is ignored; the first instance keeps running.
}))
```

- [ ] **Step 3: Build and verify**

Run: `cargo build -p startup-loading-bar 2>&1 | tail -15`
Then run two instances: start `npm run tauri dev`, and while it runs, launch the built exe directly (`src-tauri/target/debug/startup-loading-bar.exe`).
Expected: the second invocation exits immediately; only one overlay exists.

- [ ] **Step 4: Commit**

```bash
git add src-tauri/Cargo.toml src-tauri/src/lib.rs
git commit -m "feat: single-instance guard"
```

---

## Task 4: `get_config` command

**Files:**
- Modify: `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs`

- [ ] **Step 1: Add the command**

In `commands.rs`:

```rust
use crate::config::Config;

#[tauri::command]
pub fn get_config() -> Config {
    Config::load()
}
```

- [ ] **Step 2: Register it**

In `lib.rs` `generate_handler!`, add `commands::get_config` alongside `commands::get_startup_apps`.

- [ ] **Step 3: Build**

Run: `cargo build -p startup-loading-bar 2>&1 | tail -15`
Expected: clean build.

- [ ] **Step 4: Commit**

```bash
git add src-tauri/src/commands.rs src-tauri/src/lib.rs
git commit -m "feat(commands): expose get_config to frontend"
```

---

## Task 5: Completion flow (frontend)

**Files:**
- Modify: `src/glass/render.ts`, `src/glass/glass.css`, `src/main.ts`

- [ ] **Step 1: CSS for fade + confirmation chip**

Append to `glass.css`:

```css
#bar.fading { opacity: 0; transition: opacity .6s ease; }

#chip {
  position: absolute; top: 0; left: 50%; transform: translateX(-50%);
  display: none; align-items: center; gap: 8px; height: 40px; padding: 0 18px;
  border-radius: 20px; color: #06301f;
  background: linear-gradient(180deg,#4ef0b0,#18c98b);
  box-shadow: 0 8px 24px rgba(0,0,0,.45), 0 0 18px rgba(78,240,176,.5);
  font: 700 14px "Segoe UI", system-ui, sans-serif; cursor: pointer;
}
#chip.show { display: inline-flex; animation: chipin .4s ease; }
#chip.fading { opacity: 0; transition: opacity .5s ease; }
@keyframes chipin { from { transform: translate(-50%, -8px); opacity: 0; } to { transform: translate(-50%, 0); opacity: 1; } }
```

- [ ] **Step 2: Add completion methods to `GlassRenderer`**

Add to the class in `render.ts`:

```typescript
  /** Play the completion sequence: pulse → fade bar → show chip. */
  showReady(elapsedSecs: number, lingerSecs: number, onDismiss: () => void) {
    // mark any stragglers done
    for (const id of this.order) this.status.set(id, "done");
    this.paint();
    this.bar.classList.add("alldone");

    window.setTimeout(() => {
      this.bar.classList.add("fading");
    }, 800);

    window.setTimeout(() => {
      this.bar.style.display = "none";
      const chip = this.ensureChip(elapsedSecs, onDismiss);
      chip.classList.add("show");

      const dismiss = () => {
        chip.classList.add("fading");
        window.setTimeout(onDismiss, 500);
      };
      chip.addEventListener("click", dismiss, { once: true });
      window.setTimeout(dismiss, Math.max(lingerSecs, 1) * 1000);
    }, 1400);
  }

  private ensureChip(elapsedSecs: number, _onDismiss: () => void): HTMLElement {
    let chip = document.getElementById("chip");
    if (!chip) {
      chip = document.createElement("div");
      chip.id = "chip";
      document.body.appendChild(chip);
    }
    chip.textContent = `✓ Ready (took ${elapsedSecs}s)`;
    return chip;
  }
```

- [ ] **Step 3: Handle `ready` in `main.ts` and close on dismiss**

Update `main.ts`:

```typescript
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { Config } from "./glass/render"; // see Step 4 for the type
```

Add inside `main()` after fetching apps:

```typescript
  const cfg = await invoke<Config>("get_config");
```

And in the event listener, handle `ready`:

```typescript
    if (ev.kind === "ready") {
      renderer.showReady(ev.elapsed_secs, cfg.confirmation_linger_secs, () => {
        getCurrentWindow().close();
      });
    }
```

- [ ] **Step 4: Add the `Config` TS type**

In `render.ts`, export:

```typescript
export interface Config {
  enabled: boolean;
  theme: string;
  confirmation_linger_secs: number;
  run_at_login: boolean;
  compression_mode: string;
}
```

- [ ] **Step 5: Run and verify the completion flow**

Run: `npm run tauri dev`
Expected: when the monitor emits `ready`, segments all show done, the bar pulses then fades, a "✓ Ready (took Ns)" chip appears, and after the linger (or a click) the window closes. (On an already-booted machine `ready` fires quickly — good enough to validate the visual flow.)

- [ ] **Step 6: Commit**

```bash
git add src/glass/render.ts src/glass/glass.css src/main.ts
git commit -m "feat(glass): completion pulse, fade, and Ready confirmation chip"
```

---

## Task 6: End-to-end login verification

**Files:** none (verification only)

- [ ] **Step 1: Build a release binary**

Run: `npm run tauri build`
Expected: a release exe under `src-tauri/target/release/` and an installer under `src-tauri/target/release/bundle/`.

- [ ] **Step 2: Ensure the logon task points at the real binary**

The task registered in dev points at the debug/dev exe. Re-register against the release exe: run the release binary once (its setup calls `launch::sync`), or manually:
`schtasks /delete /tn StartupLoadingBar /f` then run the release exe once.
Verify: `schtasks /query /tn StartupLoadingBar /v /fo list` shows the release exe path.

- [ ] **Step 3: Reboot / sign out and back in**

Expected at login: the Glass overlay appears top-center ~50px down almost immediately, segments tick off as apps come online (including apps that started before us, shown already-done), and once the system settles the "✓ Ready (took Ns)" chip shows then dismisses. Confirm it's click-through and leaves no taskbar entry.

- [ ] **Step 4: Tune if needed**

If "ready" fires too early/late, adjust `SettleConfig` defaults (1B `settle.rs`): `cpu_max`, `disk_max_bps`, `required_consecutive`. Re-build, re-test. Commit any tuning:

```bash
git add src-tauri/src/monitor/settle.rs
git commit -m "tune: settle thresholds from real login testing"
```

- [ ] **Step 5: Final full test run**

Run: `cargo test -p startup-loading-bar && npm test`
Expected: all Rust + frontend tests PASS.

---

## Self-Review (completed during authoring)

**Spec coverage (Phase 1 design §7 launch, §"Config & Settings", §6 completion):**
- Logon scheduled task (chosen over Run key) → Task 2 ✅
- Self-register/unregister + toggle reconcile → Task 2 (`sync`) ✅
- Single-instance guard → Task 3 ✅
- Minimal config file under `%AppData%` (enabled, theme, compression_mode, confirmation_linger) → Task 1 ✅
- Completion animation → fade → "✓ Ready (took Ns)" chip, auto-dismiss + click-dismiss → Task 5 ✅
- End-to-end login behavior + threshold tuning → Task 6 ✅

**Placeholder scan:** Complete code in every step. Task 6 is verification-only by nature (real login can't be unit-tested) with concrete commands and expected outcomes — not placeholders.

**Type consistency:** `Config` fields identical across Rust (`config.rs` Task 1, `get_config` Task 4) and TS (`render.ts` Task 5.4, used in `main.ts`). Field names use the same casing the serde struct emits (snake_case: `confirmation_linger_secs`, `run_at_login`, `compression_mode`) — TS interface matches. `showReady(elapsedSecs, lingerSecs, onDismiss)` signature matches its call in `main.ts`. `TASK_NAME` constant reused across `launch.rs` functions. Builder ordering note (single-instance first) is explicit.

---

## Phase 1 complete

With 1A–1D done: the app detects autostart programs (registry + folders + logon tasks), shows them in a transparent top-center animated Glass pill that ticks off live and reconciles already-running apps, detects system-settle to drive a "✓ Ready (took Ns)" confirmation, auto-launches at every login as a single lightweight instance, and is configurable via a TOML file — ready to grow into the Phase 2 theming engine.
