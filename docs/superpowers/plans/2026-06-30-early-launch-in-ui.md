# Early Launch in the UI — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Expose early launch (the non-elevated onlogon Scheduled Task) as a first-class, default, UI-driven behavior — one "Start with Windows" toggle that prefers the task, warns loudly when it has fallen back to the throttled Run-key, plus a first-run onboarding prompt.

**Architecture:** The Rust `launch` module already implements task/Run-key registration and the elevated-helper CLI flags. This plan adds a live status query (`launch::status()`), two Tauri commands (`get_autostart_status`, `set_autostart`), makes `set_autostart` the single owner of `run_at_login` persistence + autostart side effects (removing that field from `BehaviorSettings`), and rebuilds the Behavior-panel checkbox into a status-aware toggle plus an onboarding step. All schtasks/registry/UAC work runs on a worker thread, never Tauri's STA main thread.

**Tech Stack:** Rust (Tauri 2, winreg, windows crate), TypeScript (Vite), vitest + happy-dom for frontend tests, cargo test for Rust.

## Global Constraints

- Target/platform: Windows only. Build with `npm run tauri build`; a running resident instance locks the release exe — kill it first.
- The onlogon Scheduled Task is named `StartupLoadingBar`, created `/rl limited` (non-elevated), trigger `onlogon`. Never use `/rl highest`.
- Elevation-requiring work (create/delete task) goes through `launch::relaunch_elevated(flag)` which triggers exactly one UAC prompt. Never block Tauri's STA main thread on schtasks/registry/UAC — spawn a worker thread (matches the existing `set_behavior_settings` pattern at `commands.rs`).
- Late-state (Run-key only) copy must make the degraded experience explicit — the bar starts last and misses most of the boot — not a neutral "starts late".
- `run_at_login` config default stays `true`.
- Rust command names use snake_case; they are invoked from TS by the same string.

---

### Task 1: `launch::status()` + `AutostartState::kind()`

Add a live registration-state query to the launch module and a pure semantic classifier the UI and tests can rely on.

**Files:**
- Modify: `src-tauri/src/launch.rs` (add struct + `status()` + `kind()` + a `#[cfg(test)]` module)

**Interfaces:**
- Produces:
  - `pub struct AutostartState { pub task: bool, pub run_key: bool }` (derives `Debug, Clone, Copy, PartialEq, Eq, serde::Serialize`)
  - `pub fn status() -> AutostartState`
  - `impl AutostartState { pub fn kind(&self) -> &'static str }` returning `"early" | "late" | "off"`

- [ ] **Step 1: Write the failing test**

Add to the bottom of `src-tauri/src/launch.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autostart_kind_prefers_task_then_run_key() {
        // Task present → early, regardless of the Run-key.
        assert_eq!(AutostartState { task: true, run_key: true }.kind(), "early");
        assert_eq!(AutostartState { task: true, run_key: false }.kind(), "early");
        // Only the throttled Run-key → late.
        assert_eq!(AutostartState { task: false, run_key: true }.kind(), "late");
        // Neither → off.
        assert_eq!(AutostartState { task: false, run_key: false }.kind(), "off");
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cd src-tauri && cargo test autostart_kind`
Expected: FAIL — `cannot find struct AutostartState` / `no function or associated item named status`.

- [ ] **Step 3: Write minimal implementation**

In `src-tauri/src/launch.rs`, in the "Public API" section (just below the `is_registered()` function, before `register()`), add:

```rust
/// Live autostart registration state: which mechanisms are currently present.
/// `task` is the non-elevated onlogon Scheduled Task (the good, early path);
/// `run_key` is the throttled HKCU Run-key fallback.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct AutostartState {
    pub task: bool,
    pub run_key: bool,
}

impl AutostartState {
    /// Semantic autostart level for the UI: "early" (onlogon task — first up at
    /// boot), "late" (Run-key only — Windows throttles it so the overlay shows
    /// up dead last), or "off" (neither).
    pub fn kind(&self) -> &'static str {
        if self.task {
            "early"
        } else if self.run_key {
            "late"
        } else {
            "off"
        }
    }
}

/// Query the live registration state (spawns schtasks once for the task check;
/// suppressed console via CREATE_NO_WINDOW inside `is_task_registered`).
pub fn status() -> AutostartState {
    AutostartState {
        task: is_task_registered(),
        run_key: is_run_key_registered(),
    }
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cd src-tauri && cargo test autostart_kind`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/launch.rs
git commit -m "feat(launch): expose live autostart status + semantic kind"
```

---

### Task 2: `get_autostart_status` + `set_autostart` commands; drop `run_at_login` from BehaviorSettings

Add the two Tauri commands and make `set_autostart` the single owner of `run_at_login` persistence and autostart side effects. Remove `run_at_login` from `BehaviorSettings` so there is exactly one registration path.

**Files:**
- Modify: `src-tauri/src/commands.rs` (struct `BehaviorSettings`, `apply_behavior_settings`, `set_behavior_settings`, add two commands + `AutostartStatus`, update 3 tests)
- Modify: `src-tauri/src/lib.rs:38-56` (register new commands in the invoke handler)

**Interfaces:**
- Consumes: `launch::status()`, `launch::AutostartState` (Task 1); existing `launch::sync(bool)`, `launch::relaunch_elevated(&str)`.
- Produces:
  - `#[tauri::command] pub fn get_autostart_status() -> AutostartStatus` where `pub struct AutostartStatus { pub run_at_login: bool, pub kind: String }` (derives `serde::Serialize`).
  - `#[tauri::command] pub fn set_autostart(enable: bool) -> Result<(), String>`

- [ ] **Step 1: Remove `run_at_login` from `BehaviorSettings` and `apply_behavior_settings`**

In `src-tauri/src/commands.rs`, delete the `pub run_at_login: bool,` line from the `BehaviorSettings` struct (currently `commands.rs:383`) and delete the `cfg.run_at_login = s.run_at_login;` line from `apply_behavior_settings` (currently `commands.rs:402`).

- [ ] **Step 2: Simplify `set_behavior_settings` (it no longer touches autostart)**

Replace the whole `set_behavior_settings` function (currently `commands.rs:419-432`) with:

```rust
/// Persist the behavior + placement settings (load → apply → save). Leaves
/// theme/customization/manager fields intact. Autostart (`run_at_login`) is NOT
/// handled here — it flows through `set_autostart` so there is a single code
/// path that registers/unregisters.
#[tauri::command]
pub fn set_behavior_settings(settings: BehaviorSettings) -> Result<(), String> {
    let cfg = apply_behavior_settings(Config::load(), settings);
    cfg.save().map_err(|e| e.to_string())
}
```

- [ ] **Step 3: Add the two autostart commands**

Immediately after `set_behavior_settings`, add:

```rust
/// Live autostart status for the Behavior panel: the persisted intent plus the
/// real registration level ("early" | "late" | "off").
#[derive(Debug, Clone, serde::Serialize)]
pub struct AutostartStatus {
    pub run_at_login: bool,
    pub kind: String,
}

#[tauri::command]
pub fn get_autostart_status() -> AutostartStatus {
    AutostartStatus {
        run_at_login: Config::load().run_at_login,
        kind: crate::launch::status().kind().to_string(),
    }
}

/// Turn "Start with Windows" on or off. Persists `run_at_login`, then on a
/// worker thread lays down (or removes) the Run-key baseline via `sync` and
/// triggers the one elevated helper that creates/deletes the onlogon task.
/// Never blocks the STA main thread on schtasks/registry/UAC.
#[tauri::command]
pub fn set_autostart(enable: bool) -> Result<(), String> {
    let mut cfg = Config::load();
    cfg.run_at_login = enable;
    cfg.save().map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        // Run-key baseline (enable) or removal (disable) — never blocks on UAC.
        crate::launch::sync(enable);
        // Elevated task create/delete — one UAC prompt.
        let flag = if enable {
            "--install-early-launch"
        } else {
            "--uninstall-early-launch"
        };
        let _ = crate::launch::relaunch_elevated(flag);
    });
    Ok(())
}
```

- [ ] **Step 4: Register the commands in the invoke handler**

In `src-tauri/src/lib.rs`, inside `tauri::generate_handler![ ... ]` (the list at `lib.rs:38-56`), add two lines after `commands::set_behavior_settings,`:

```rust
            commands::get_autostart_status,
            commands::set_autostart,
```

- [ ] **Step 5: Fix the three existing tests that construct `BehaviorSettings`**

In the `#[cfg(test)]` module of `commands.rs`, remove the `run_at_login: ...,` line from each of the three `BehaviorSettings { ... }` literals (currently at `commands.rs:514`, `:538`, `:562`). No assertions reference `run_at_login`, so nothing else changes.

- [ ] **Step 6: Run tests to verify they pass and it compiles**

Run: `cd src-tauri && cargo test`
Expected: PASS — all existing tests plus Task 1's compile and pass. (If the build complains about an unused import for the old sync path, remove it.)

- [ ] **Step 7: Commit**

```bash
git add src-tauri/src/commands.rs src-tauri/src/lib.rs
git commit -m "feat(commands): get_autostart_status + set_autostart; single autostart path"
```

---

### Task 3: Pure frontend helper `statusLine(kind)`

Extract the status-line copy into a pure, unit-tested module so the Behavior panel and onboarding share exact wording.

**Files:**
- Create: `src/control/sections/autostart-status.ts`
- Test: `src/control/sections/autostart-status.test.ts`

**Interfaces:**
- Produces:
  - `type AutostartKind = "early" | "late" | "off"`
  - `interface StatusLine { text: string; warn: boolean; showEnable: boolean }`
  - `function statusLine(kind: AutostartKind): StatusLine`

- [ ] **Step 1: Write the failing test**

Create `src/control/sections/autostart-status.test.ts`:

```ts
import { describe, it, expect } from "vitest";
import { statusLine } from "./autostart-status";

describe("statusLine", () => {
  it("early: reassuring, no warning, no enable button", () => {
    const s = statusLine("early");
    expect(s.warn).toBe(false);
    expect(s.showEnable).toBe(false);
    expect(s.text).toMatch(/early/i);
  });

  it("late: warns loudly about missing the boot and offers enable", () => {
    const s = statusLine("late");
    expect(s.warn).toBe(true);
    expect(s.showEnable).toBe(true);
    expect(s.text).toMatch(/late/i);
    expect(s.text).toMatch(/miss/i);
  });

  it("off: explains the bar can't track startup", () => {
    const s = statusLine("off");
    expect(s.warn).toBe(false);
    expect(s.showEnable).toBe(false);
    expect(s.text).toMatch(/track startup/i);
  });
});
```

- [ ] **Step 2: Run test to verify it fails**

Run: `npm test -- autostart-status`
Expected: FAIL — cannot resolve `./autostart-status`.

- [ ] **Step 3: Write minimal implementation**

Create `src/control/sections/autostart-status.ts`:

```ts
export type AutostartKind = "early" | "late" | "off";

export interface StatusLine {
  text: string;
  warn: boolean;
  showEnable: boolean;
}

/** UI copy + affordances for each live autostart level. The "late" wording must
 *  make the degraded experience unmistakable — the bar starts last and misses
 *  most of the boot it exists to show. */
export function statusLine(kind: AutostartKind): StatusLine {
  switch (kind) {
    case "early":
      return { text: "✓ Starts early — first thing at boot.", warn: false, showEnable: false };
    case "late":
      return {
        text:
          "⚠ Starting LATE — Windows delays this until after your other startup apps, so the bar misses most of your boot.",
        warn: true,
        showEnable: true,
      };
    case "off":
      return {
        text: "The bar can't track startup unless it launches with Windows.",
        warn: false,
        showEnable: false,
      };
  }
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `npm test -- autostart-status`
Expected: PASS (3 tests).

- [ ] **Step 5: Commit**

```bash
git add src/control/sections/autostart-status.ts src/control/sections/autostart-status.test.ts
git commit -m "feat(control): pure statusLine helper for autostart states"
```

---

### Task 4: Behavior panel — status-aware "Start with Windows" toggle

Rebuild the plain checkbox into a toggle backed by live status, with the Late-state enable button and a poll-after-UAC refresh.

**Files:**
- Modify: `src/control/sections/behavior.ts`
- Modify: `src/control/control.css` (status-line + warn styles)

**Interfaces:**
- Consumes: `statusLine`, `AutostartKind` (Task 3); Tauri commands `get_autostart_status` → `{ run_at_login: boolean; kind: AutostartKind }`, `set_autostart({ enable: boolean })` (Task 2).

- [ ] **Step 1: Update the markup for the autostart row**

In `src/control/sections/behavior.ts`, in the `panel.innerHTML` template, replace this line (currently `behavior.ts:10`):

```html
      <label class="bh-row"><input type="checkbox" id="bh-run-at-login" /> <span>Run at login</span></label>
```

with:

```html
      <label class="bh-row"><input type="checkbox" id="bh-run-at-login" /> <span>Start with Windows</span></label>
      <div class="bh-autostart-status" id="bh-autostart-status"></div>
      <button type="button" id="bh-enable-early" class="bh-enable-early" hidden>Enable early launch</button>
```

- [ ] **Step 2: Add the import and remove `run_at_login` from the behavior payload**

At the top of `behavior.ts`, add:

```ts
import { statusLine, type AutostartKind } from "./autostart-status";
```

In the `current()` function, delete the `run_at_login: runAtLogin.checked,` line (it no longer belongs in `set_behavior_settings`).

- [ ] **Step 3: Wire status, toggle, enable button, and polling**

Replace the config-population block (the `invoke<Config>("get_config").then(...)` block, currently `behavior.ts:85-103`) so it no longer reads/writes `run_at_login` there, and add the autostart wiring. Concretely:

First, delete `runAtLogin.checked = cfg.run_at_login;` from inside the `get_config` `.then(...)`.

Then, just before the `$("bh-preview").addEventListener(...)` line, add:

```ts
  // --- Autostart ("Start with Windows") -------------------------------------
  interface AutostartStatus { run_at_login: boolean; kind: AutostartKind }
  const statusEl = $("bh-autostart-status");
  const enableBtn = $("bh-enable-early") as HTMLButtonElement;

  function applyStatus(st: AutostartStatus) {
    runAtLogin.checked = st.run_at_login;
    const line = statusLine(st.kind);
    statusEl.textContent = line.text;
    statusEl.classList.toggle("warn", line.warn);
    enableBtn.hidden = !line.showEnable;
  }

  async function refreshStatus() {
    try {
      applyStatus(await invoke<AutostartStatus>("get_autostart_status"));
    } catch (e) {
      console.error("[control] get_autostart_status failed:", e);
    }
  }

  // After a UAC round-trip the elevated helper finishes slightly later; poll
  // briefly until the level settles (early/off) or we give up (still late).
  async function pollStatus() {
    for (let i = 0; i < 6; i++) {
      await new Promise((r) => setTimeout(r, 800));
      let st: AutostartStatus;
      try {
        st = await invoke<AutostartStatus>("get_autostart_status");
      } catch (e) {
        console.error("[control] get_autostart_status failed:", e);
        return;
      }
      applyStatus(st);
      if (st.kind === "early" || st.kind === "off") return;
    }
  }

  function setAutostart(enable: boolean) {
    invoke("set_autostart", { enable })
      .then(() => pollStatus())
      .catch((e) => console.error("[control] set_autostart failed:", e));
  }

  runAtLogin.addEventListener("change", () => setAutostart(runAtLogin.checked));
  enableBtn.addEventListener("click", () => setAutostart(true));
  refreshStatus();
```

- [ ] **Step 4: Exclude the autostart checkbox from the generic behavior-save loop**

In the `get_config` `.then(...)`, the loop that wires generic `save` handlers is:

```ts
    for (const el of panel.querySelectorAll("input, select")) {
      el.addEventListener("change", save);
      if (el instanceof HTMLInputElement && el.type === "range") el.addEventListener("input", save);
    }
```

Replace its first line body to skip the autostart checkbox (which has its own handler):

```ts
    for (const el of panel.querySelectorAll("input, select")) {
      if (el === runAtLogin) continue;
      el.addEventListener("change", save);
      if (el instanceof HTMLInputElement && el.type === "range") el.addEventListener("input", save);
    }
```

- [ ] **Step 5: Add styles**

In `src/control/control.css`, near the `.bh-row` rule, add:

```css
.bh-autostart-status {
  font-size: 12px;
  opacity: 0.8;
  margin: 2px 0 6px 24px;
}
.bh-autostart-status.warn {
  color: #ffb020;
  opacity: 1;
}
.bh-enable-early {
  margin: 0 0 8px 24px;
}
```

- [ ] **Step 6: Verify frontend build + tests**

Run: `npm run build`
Expected: `tsc` passes (no type errors), Vite build succeeds.
Run: `npm test`
Expected: PASS (Task 3 tests still green; no test regressions).

- [ ] **Step 7: Commit**

```bash
git add src/control/sections/behavior.ts src/control/control.css
git commit -m "feat(control): status-aware Start with Windows toggle"
```

---

### Task 5: First-run onboarding step

Add a prominent early-launch prompt to the first-run onboarding overlay.

**Files:**
- Modify: `control.html:39-59` (onboarding card markup)
- Modify: `src/control/sections/onboarding.ts`

**Interfaces:**
- Consumes: Tauri commands `set_autostart({ enable: true })`, `get_autostart_status` (Task 2).

- [ ] **Step 1: Add the onboarding markup**

In `control.html`, inside `<div class="ob-card" ...>`, immediately before the `<div class="ob-actions">` block (currently `control.html:55`), insert:

```html
          <fieldset class="ob-group ob-early">
            <legend>Start early at boot (strongly recommended)</legend>
            <p class="ob-note">For the bar to track your startup, it has to launch before your other apps. Windows will ask permission once. Skip this and the bar starts last — after everything else — and misses most of your boot.</p>
            <button type="button" id="ob-enable-early">Enable early launch</button>
            <span id="ob-early-state" class="ob-early-state"></span>
          </fieldset>
```

- [ ] **Step 2: Wire the onboarding button**

Replace the body of `mountOnboarding()` in `src/control/sections/onboarding.ts` so it also wires the early-launch button. Add, inside `mountOnboarding()` after the existing `listen("show-onboarding", ...)` line:

```ts
  const earlyBtn = document.getElementById("ob-enable-early") as HTMLButtonElement;
  const earlyState = document.getElementById("ob-early-state")!;
  earlyBtn.addEventListener("click", () => {
    earlyBtn.disabled = true;
    earlyState.textContent = "Waiting for Windows permission…";
    invoke("set_autostart", { enable: true })
      .then(() => pollEarlyState())
      .catch((e) => {
        console.error("[control] set_autostart failed:", e);
        earlyBtn.disabled = false;
        earlyState.textContent = "";
      });
  });

  async function pollEarlyState() {
    for (let i = 0; i < 6; i++) {
      await new Promise((r) => setTimeout(r, 800));
      let st: { kind: string };
      try {
        st = await invoke<{ kind: string }>("get_autostart_status");
      } catch (e) {
        console.error("[control] get_autostart_status failed:", e);
        break;
      }
      if (st.kind === "early") {
        earlyState.textContent = "✓ Early launch enabled";
        earlyBtn.hidden = true;
        return;
      }
    }
    // Declined or still pending: let them retry.
    earlyBtn.disabled = false;
    earlyState.textContent = "Not enabled — the bar will start late.";
  }
```

- [ ] **Step 3: Add minimal onboarding styles**

In `src/control/control.css`, near the `.ob-group` rule, add:

```css
.ob-early .ob-note {
  font-size: 12px;
  opacity: 0.85;
  margin: 4px 0 8px;
}
.ob-early-state {
  margin-left: 8px;
  font-size: 12px;
}
```

- [ ] **Step 4: Verify build**

Run: `npm run build`
Expected: `tsc` + Vite pass, no type errors.

- [ ] **Step 5: Commit**

```bash
git add control.html src/control/sections/onboarding.ts src/control/control.css
git commit -m "feat(control): early-launch step in first-run onboarding"
```

---

### Task 6: Integration build + manual verification

Build the release, install/run it, and verify the real UAC + task behavior end-to-end.

**Files:** none (verification only).

- [ ] **Step 1: Kill any resident instance and build**

```bash
powershell -Command "Get-Process -Name 'startup-loading-bar' -ErrorAction SilentlyContinue | Stop-Process -Force"
npm run tauri build
```
Expected: exit code 0; bundles produced under `src-tauri/target/release/bundle/`.

- [ ] **Step 2: Launch the Control Center**

Run the built exe with `--control` so the Behavior panel is visible:
```bash
"src-tauri/target/release/startup-loading-bar.exe" --control
```

- [ ] **Step 3: Verify the toggle reflects reality**

With the machine's current onlogon task present, the Behavior panel's "Start with Windows" is checked and the status reads `✓ Starts early — first thing at boot.` Confirm the task exists:
```bash
schtasks /query /tn StartupLoadingBar
```
Expected: the task is listed, `Ready`.

- [ ] **Step 4: Verify disable → UAC → task removed**

Uncheck "Start with Windows". Approve the UAC prompt. After the poll settles, the row shows the off state and:
```bash
schtasks /query /tn StartupLoadingBar
```
Expected: `ERROR: The system cannot find the file specified.` (task gone). Run-key also absent:
```bash
powershell -Command "(Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -EA SilentlyContinue).StartupLoadingBar"
```
Expected: empty.

- [ ] **Step 5: Verify enable → UAC → early, and the decline path**

Re-check the toggle; approve UAC → status returns to `✓ Starts early`. Then toggle again and this time **decline** UAC: confirm the status lands on the loud Late warning with an **[Enable early launch]** button, and a Run-key baseline exists (autostart still works, just late):
```bash
powershell -Command "(Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -EA SilentlyContinue).StartupLoadingBar"
```
Expected: the quoted installed-exe path.

- [ ] **Step 6: Leave the machine in the good state**

Click **[Enable early launch]**, approve UAC, confirm `✓ Starts early` and the task is present again.

- [ ] **Step 7: Final commit (if any verification tweaks were needed)**

Only if steps above required fixes; otherwise nothing to commit.

---

## Self-Review

**Spec coverage:**
- §1 one toggle + two real states → Task 1 (`kind`), Task 3 (`statusLine`), Task 4 (toggle + status line). ✓
- §2 enable/disable flows + where UAC happens → Task 2 (`set_autostart` worker: sync baseline + elevated helper), Task 4 (poll), Task 6 (verification). ✓
- §2 "Enable early launch" retry button in Late state → Task 3 (`showEnable` on `late`), Task 4 (button wiring). ✓
- §3 onboarding step → Task 5. ✓
- §4 backend `launch::status()`, `get_autostart_status`, `set_autostart` single-owner, drop `run_at_login` from `BehaviorSettings` → Tasks 1, 2. ✓
- §5 edge cases: UAC declined on enable → Run-key baseline + warning (Task 2 sync + Task 4 late state); declined on disable → task remains, poll shows no change (Task 4/5 give-up branch); dev vs installed exe → `current_exe` unchanged. ✓
- §6 testing: pure Rust `kind` test (Task 1), pure TS `statusLine` test (Task 3), manual verification (Task 6). ✓

**Placeholder scan:** No TBD/TODO; every code step shows complete code. ✓

**Type consistency:** `AutostartState { task, run_key }` and `kind()` (Task 1) are consumed by `get_autostart_status` (Task 2). `AutostartStatus { run_at_login, kind }` (Task 2) matches the TS `AutostartStatus`/inline `{ run_at_login, kind }` shapes (Tasks 4, 5). `statusLine`/`AutostartKind`/`StatusLine` (Task 3) match their use in Task 4. Command names `get_autostart_status` / `set_autostart` and the `{ enable }` argument are identical across Rust registration (Task 2) and TS invokes (Tasks 4, 5). ✓
