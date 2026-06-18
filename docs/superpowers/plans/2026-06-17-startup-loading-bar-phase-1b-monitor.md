# Phase 1B — Readiness Monitor Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Detect each expected app's process appearing (including ones already running before we launched), detect when the system has "settled" (CPU + disk activity below thresholds for a stability window), and emit a stream of monitor events — verifiable headlessly via a debug binary. Also adds the scheduled-task logon source deferred from 1A.

**Architecture:** A `monitor` module with pure, unit-tested logic (process matching, the settle state machine, progress) separated from an I/O loop that samples the system via `sysinfo` on a fixed interval and pushes `MonitorEvent`s to a caller-supplied sink. Scheduled-task enumeration is added to the existing `detector` module via the Windows Task Scheduler COM API.

**Tech Stack:** Rust, `sysinfo` (process list, CPU, disk I/O), `windows` crate (Task Scheduler COM), building on the Phase 1A detector.

**Depends on:** Phase 1A (detector types, `enumerate_startup_apps`).

---

## File Structure

- `src-tauri/Cargo.toml` — add `sysinfo`, `windows` deps
- `src-tauri/src/lib.rs` — add `pub mod monitor;`
- `src-tauri/src/monitor/mod.rs` — public API + the sampling loop
- `src-tauri/src/monitor/events.rs` — `MonitorEvent`
- `src-tauri/src/monitor/matching.rs` — pure: running-process → expected-app matching
- `src-tauri/src/monitor/settle.rs` — pure: `SettleDetector` state machine
- `src-tauri/src/detector/scheduled.rs` — I/O: logon-triggered scheduled tasks
- `src-tauri/src/bin/run_monitor.rs` — debug binary running the monitor live

---

## Task 1: Add dependencies and module skeleton

**Files:**
- Modify: `src-tauri/Cargo.toml`, `src-tauri/src/lib.rs`
- Create: `src-tauri/src/monitor/mod.rs`, `events.rs`, `matching.rs`, `settle.rs`

- [ ] **Step 1: Add deps to `src-tauri/Cargo.toml`**

```toml
sysinfo = "0.32"
windows = { version = "0.58", features = [
  "Win32_Foundation",
  "Win32_System_Com",
  "Win32_System_TaskScheduler",
  "Win32_System_Ole",
] }
```

- [ ] **Step 2: Declare module in `lib.rs`**

```rust
pub mod monitor;
```

- [ ] **Step 3: Create `monitor/mod.rs` with submodules**

```rust
pub mod events;
pub mod matching;
pub mod settle;

pub use events::MonitorEvent;
```

- [ ] **Step 4: Create `matching.rs` and `settle.rs` as empty stubs**

Each: `// implemented in a later task`. Create `events.rs` (filled in Task 2).

- [ ] **Step 5: Commit**

```bash
git add src-tauri/Cargo.toml src-tauri/src/lib.rs src-tauri/src/monitor/
git commit -m "chore(monitor): add deps and module skeleton"
```

---

## Task 2: Define MonitorEvent

**Files:**
- Modify: `src-tauri/src/monitor/events.rs`

- [ ] **Step 1: Write the event type**

```rust
use serde::Serialize;

/// Events emitted as startup progresses. `Serialize` so 1C can forward them
/// over Tauri's event channel unchanged.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum MonitorEvent {
    /// An expected app's process was observed (id = ExpectedApp.id).
    AppLaunched { id: String },
    /// Aggregate progress.
    Progress { done: usize, total: usize },
    /// A settle sample (for live UI feedback before "ready").
    Settling { cpu: f32, disk_bps: u64 },
    /// System has settled; startup considered ready.
    Ready { elapsed_secs: u64 },
}
```

- [ ] **Step 2: Verify compile**

Run: `cargo check -p startup-loading-bar 2>&1 | head -20`
Expected: errors only from the empty `matching`/`settle` stubs (not from `events.rs`).

- [ ] **Step 3: Commit**

```bash
git add src-tauri/src/monitor/events.rs
git commit -m "feat(monitor): define MonitorEvent"
```

---

## Task 3: Process matching (pure, TDD)

**Files:**
- Modify: `src-tauri/src/monitor/matching.rs`

- [ ] **Step 1: Write the failing tests**

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::detector::types::{ExpectedApp, StartupSource};

    fn app(id: &str, exe: &str) -> ExpectedApp {
        ExpectedApp {
            id: id.to_string(),
            name: "n".into(),
            exe_path: exe.into(),
            source: StartupSource::StartupFolder { common: false },
        }
    }

    #[test]
    fn matches_on_full_path_case_insensitive() {
        let apps = vec![app(r"c:\a\foo.exe", r"C:\A\Foo.exe")];
        assert_eq!(
            match_running(&apps, r"c:\a\foo.exe"),
            Some(r"c:\a\foo.exe".to_string())
        );
    }

    #[test]
    fn matches_on_file_name_when_paths_differ() {
        let apps = vec![app(r"c:\a\foo.exe", r"C:\A\Foo.exe")];
        // Running process reported from a different path but same exe name.
        assert_eq!(
            match_running(&apps, r"D:\relocated\Foo.exe"),
            Some(r"c:\a\foo.exe".to_string())
        );
    }

    #[test]
    fn no_match_returns_none() {
        let apps = vec![app(r"c:\a\foo.exe", r"C:\A\Foo.exe")];
        assert_eq!(match_running(&apps, r"C:\x\bar.exe"), None);
    }
}
```

- [ ] **Step 2: Run tests to confirm failure**

Run: `cargo test -p startup-loading-bar matching 2>&1 | head -20`
Expected: compile error (`match_running` not found).

- [ ] **Step 3: Implement**

```rust
use std::path::Path;

use crate::detector::types::ExpectedApp;

fn file_name_lower(path: &str) -> Option<String> {
    Path::new(path.trim())
        .file_name()
        .and_then(|s| s.to_str())
        .map(|s| s.to_lowercase())
}

/// Match a running process's exe path against the expected apps.
/// Returns the matched app's id. Prefers full-path equality (case-insensitive),
/// falls back to file-name equality.
pub fn match_running(expected: &[ExpectedApp], running_exe: &str) -> Option<String> {
    let running_norm = running_exe.trim().to_lowercase();
    // Full path first.
    if let Some(a) = expected.iter().find(|a| a.id == running_norm) {
        return Some(a.id.clone());
    }
    // File-name fallback.
    let running_name = file_name_lower(running_exe)?;
    expected
        .iter()
        .find(|a| file_name_lower(&a.exe_path).as_deref() == Some(running_name.as_str()))
        .map(|a| a.id.clone())
}
```

- [ ] **Step 4: Run tests to confirm pass**

Run: `cargo test -p startup-loading-bar matching 2>&1 | tail -15`
Expected: 3 tests PASS.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/monitor/matching.rs
git commit -m "feat(monitor): running-process to expected-app matching"
```

---

## Task 4: Settle state machine (pure, TDD)

**Files:**
- Modify: `src-tauri/src/monitor/settle.rs`

The detector is time-independent: it counts *consecutive* below-threshold samples. At a fixed sampling interval, `required_consecutive` samples = the stability window (e.g. 10 samples × 500ms = 5s).

- [ ] **Step 1: Write the failing tests**

```rust
#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> SettleConfig {
        SettleConfig { cpu_max: 15.0, disk_max_bps: 5_000_000, required_consecutive: 3 }
    }

    #[test]
    fn settles_after_required_consecutive_calm_samples() {
        let mut d = SettleDetector::new(cfg());
        assert!(!d.observe(5.0, 0));   // 1
        assert!(!d.observe(5.0, 0));   // 2
        assert!(d.observe(5.0, 0));    // 3 -> settled
    }

    #[test]
    fn a_busy_sample_resets_the_counter() {
        let mut d = SettleDetector::new(cfg());
        d.observe(5.0, 0);             // 1
        d.observe(5.0, 0);             // 2
        assert!(!d.observe(90.0, 0));  // busy CPU -> reset
        assert!(!d.observe(5.0, 0));   // 1 again
        assert!(!d.observe(5.0, 0));   // 2
        assert!(d.observe(5.0, 0));    // 3 -> settled
    }

    #[test]
    fn high_disk_also_resets() {
        let mut d = SettleDetector::new(cfg());
        d.observe(5.0, 0);
        assert!(!d.observe(5.0, 50_000_000)); // disk busy
    }

    #[test]
    fn stays_settled_once_reached() {
        let mut d = SettleDetector::new(cfg());
        d.observe(5.0, 0);
        d.observe(5.0, 0);
        d.observe(5.0, 0);             // settled
        assert!(d.observe(99.0, 0));   // remains settled
    }
}
```

- [ ] **Step 2: Run tests to confirm failure**

Run: `cargo test -p startup-loading-bar settle 2>&1 | head -20`
Expected: compile error (`SettleDetector` not found).

- [ ] **Step 3: Implement**

```rust
#[derive(Debug, Clone)]
pub struct SettleConfig {
    pub cpu_max: f32,
    pub disk_max_bps: u64,
    pub required_consecutive: u32,
}

impl Default for SettleConfig {
    fn default() -> Self {
        // ~5s window at a 500ms sampling interval; thresholds tuned on real HW.
        SettleConfig { cpu_max: 15.0, disk_max_bps: 5_000_000, required_consecutive: 10 }
    }
}

#[derive(Debug)]
pub struct SettleDetector {
    cfg: SettleConfig,
    consecutive: u32,
    settled: bool,
}

impl SettleDetector {
    pub fn new(cfg: SettleConfig) -> Self {
        Self { cfg, consecutive: 0, settled: false }
    }

    /// Feed one sample; returns whether the system is considered settled.
    /// Once settled, stays settled (latching).
    pub fn observe(&mut self, cpu: f32, disk_bps: u64) -> bool {
        if self.settled {
            return true;
        }
        let calm = cpu <= self.cfg.cpu_max && disk_bps <= self.cfg.disk_max_bps;
        if calm {
            self.consecutive += 1;
        } else {
            self.consecutive = 0;
        }
        if self.consecutive >= self.cfg.required_consecutive {
            self.settled = true;
        }
        self.settled
    }

    pub fn is_settled(&self) -> bool {
        self.settled
    }
}
```

- [ ] **Step 4: Run tests to confirm pass**

Run: `cargo test -p startup-loading-bar settle 2>&1 | tail -15`
Expected: 4 tests PASS.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/monitor/settle.rs
git commit -m "feat(monitor): settle state machine"
```

---

## Task 5: The sampling loop (I/O)

**Files:**
- Modify: `src-tauri/src/monitor/mod.rs`

Hard to unit-test (samples real system), so it's structured around a caller-supplied sink and verified live by the debug binary in Task 7.

- [ ] **Step 1: Implement the loop in `monitor/mod.rs`**

Append below the `pub use`:

```rust
use std::collections::HashSet;
use std::time::{Duration, Instant};

use sysinfo::System;

use crate::detector::types::ExpectedApp;
use crate::monitor::matching::match_running;
use crate::monitor::settle::{SettleConfig, SettleDetector};

/// Configuration for the sampling loop.
pub struct MonitorConfig {
    pub interval: Duration,
    pub settle: SettleConfig,
}

impl Default for MonitorConfig {
    fn default() -> Self {
        Self { interval: Duration::from_millis(500), settle: SettleConfig::default() }
    }
}

/// Run the monitor loop until the system settles, invoking `sink` for every
/// emitted event. Blocking; intended to run on a dedicated thread.
pub fn run<F: FnMut(MonitorEvent)>(
    expected: &[ExpectedApp],
    cfg: MonitorConfig,
    mut sink: F,
) {
    let start = Instant::now();
    let total = expected.len();
    let mut launched: HashSet<String> = HashSet::new();
    let mut detector = SettleDetector::new(cfg.settle);

    let mut sys = System::new_all();
    sys.refresh_all();

    // Reconcile: anything already running counts as launched.
    detect_launched(&sys, expected, &mut launched, &mut sink);
    sink(MonitorEvent::Progress { done: launched.len(), total });

    loop {
        std::thread::sleep(cfg.interval);
        sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
        sys.refresh_cpu_usage();

        let before = launched.len();
        detect_launched(&sys, expected, &mut launched, &mut sink);
        if launched.len() != before {
            sink(MonitorEvent::Progress { done: launched.len(), total });
        }

        let cpu = sys.global_cpu_usage();
        let disk_bps = total_disk_bps(&sys, cfg.interval);
        sink(MonitorEvent::Settling { cpu, disk_bps });

        if detector.observe(cpu, disk_bps) {
            sink(MonitorEvent::Ready { elapsed_secs: start.elapsed().as_secs() });
            break;
        }
    }
}

fn detect_launched<F: FnMut(MonitorEvent)>(
    sys: &System,
    expected: &[ExpectedApp],
    launched: &mut HashSet<String>,
    sink: &mut F,
) {
    for proc in sys.processes().values() {
        let exe = match proc.exe() {
            Some(p) => p.to_string_lossy().to_string(),
            None => continue,
        };
        if let Some(id) = match_running(expected, &exe) {
            if launched.insert(id.clone()) {
                sink(MonitorEvent::AppLaunched { id });
            }
        }
    }
}

/// Sum the per-process disk read+write deltas for this refresh window and
/// convert to bytes/sec using the sampling interval.
fn total_disk_bps(sys: &System, interval: Duration) -> u64 {
    let mut bytes: u64 = 0;
    for proc in sys.processes().values() {
        let u = proc.disk_usage();
        bytes += u.read_bytes + u.written_bytes; // deltas since last refresh
    }
    let secs = interval.as_secs_f64().max(0.001);
    (bytes as f64 / secs) as u64
}
```

> **`sysinfo` API verification:** method names (`global_cpu_usage`, `refresh_processes(ProcessesToUpdate::All, true)`, `refresh_cpu_usage`, `Process::exe()`, `Process::disk_usage()` returning `DiskUsage { read_bytes, written_bytes }`) target `sysinfo 0.32`. If `cargo build` reports a signature mismatch, run `cargo doc -p sysinfo --open` and adjust the calls — semantics are: refresh processes + CPU each tick, read global CPU %, read per-process disk deltas, read process exe path.

- [ ] **Step 2: Build**

Run: `cargo build -p startup-loading-bar 2>&1 | tail -20`
Expected: clean build (apply the API-verification note if needed).

- [ ] **Step 3: Commit**

```bash
git add src-tauri/src/monitor/mod.rs
git commit -m "feat(monitor): sampling loop emitting monitor events"
```

---

## Task 6: Scheduled-task logon source (detector, I/O)

**Files:**
- Create: `src-tauri/src/detector/scheduled.rs`
- Modify: `src-tauri/src/detector/mod.rs` (add `pub mod scheduled;` and include in `enumerate_startup_apps`)

- [ ] **Step 1: Implement scheduled-task enumeration**

```rust
use windows::core::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::TaskScheduler::*;

use crate::detector::cmdline::{exe_from_command, expand_env};
use crate::detector::naming::{display_name, stable_id};
use crate::detector::types::{ExpectedApp, StartupSource};

/// Enumerate enabled tasks that have a logon trigger and an exec action,
/// returning them as ExpectedApp entries. Failures degrade to an empty list.
pub fn read_logon_scheduled_tasks() -> Vec<ExpectedApp> {
    let mut out = Vec::new();
    unsafe {
        // COM init (ignore "already initialized" outcomes).
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let result = (|| -> Result<()> {
            let service: ITaskService =
                CoCreateInstance(&TaskScheduler, None, CLSCTX_ALL)?;
            service.Connect(
                &VARIANT::default(),
                &VARIANT::default(),
                &VARIANT::default(),
                &VARIANT::default(),
            )?;
            let root = service.GetFolder(&BSTR::from("\\"))?;
            walk_folder(&root, &mut out)?;
            Ok(())
        })();
        if result.is_err() {
            out.clear();
        }
    }
    out
}

unsafe fn walk_folder(folder: &ITaskFolder, out: &mut Vec<ExpectedApp>) -> Result<()> {
    let tasks = folder.GetTasks(0)?;
    let count = tasks.Count()?;
    for i in 1..=count {
        let task = tasks.get_Item(&VARIANT::from(i))?;
        if let Ok(app) = extract_logon_exec(&task) {
            if let Some(a) = app {
                out.push(a);
            }
        }
    }
    // Recurse subfolders.
    let subfolders = folder.GetFolders(0)?;
    let fcount = subfolders.Count()?;
    for i in 1..=fcount {
        let sub = subfolders.get_Item(&VARIANT::from(i))?;
        walk_folder(&sub, out)?;
    }
    Ok(())
}

unsafe fn extract_logon_exec(task: &IRegisteredTask) -> Result<Option<ExpectedApp>> {
    if task.Enabled()?.as_bool() == false {
        return Ok(None);
    }
    let def = task.Definition()?;
    // Has a logon trigger?
    let triggers = def.Triggers()?;
    let tcount = triggers.Count()?;
    let mut has_logon = false;
    for i in 1..=tcount {
        let trg = triggers.get_Item(i)?;
        if trg.Type()? == TASK_TRIGGER_LOGON {
            has_logon = true;
            break;
        }
    }
    if !has_logon {
        return Ok(None);
    }
    // First exec action's path/command.
    let actions = def.Actions()?;
    let acount = actions.Count()?;
    for i in 1..=acount {
        let act = actions.get_Item(i)?;
        if act.Type()? == TASK_ACTION_EXEC {
            let exec: IExecAction = act.cast()?;
            let path = exec.Path()?.to_string();
            let expanded = expand_env(&path);
            if let Some(exe) = exe_from_command(&expanded) {
                if exe.to_lowercase().ends_with(".exe") {
                    return Ok(Some(ExpectedApp {
                        id: stable_id(&exe),
                        name: display_name(&exe),
                        exe_path: exe,
                        source: StartupSource::ScheduledTaskLogon,
                    }));
                }
            }
        }
    }
    Ok(None)
}
```

- [ ] **Step 2: Add the `ScheduledTaskLogon` variant to `StartupSource`**

In `src-tauri/src/detector/types.rs`, add to the `StartupSource` enum:

```rust
    /// A Task Scheduler task with a logon trigger.
    ScheduledTaskLogon,
```

- [ ] **Step 3: Wire into `enumerate_startup_apps` and declare the module**

In `src-tauri/src/detector/mod.rs`, add `pub mod scheduled;` to the module list and update the function:

```rust
pub fn enumerate_startup_apps() -> Vec<ExpectedApp> {
    let mut apps = registry::read_run_keys();
    apps.extend(folders::read_startup_folders());
    apps.extend(scheduled::read_logon_scheduled_tasks());
    collate::dedup_and_filter(apps)
}
```

- [ ] **Step 4: Build and run the 1A debug binary to confirm tasks now appear**

Run: `cargo run -p startup-loading-bar --bin list_startup`
Expected: the list now also includes logon scheduled-task exes (e.g. updater/helper tasks). No panic if COM enumeration partially fails.

> **`windows` crate API verification:** Task Scheduler interface/method names (`ITaskService::Connect`, `GetFolder`, `ITaskFolder::GetTasks`/`GetFolders`, `IRegisteredTask::Enabled`/`Definition`, `ITaskDefinition::Triggers`/`Actions`, `ITrigger::Type`, `IExecAction::Path`, constants `TASK_TRIGGER_LOGON`, `TASK_ACTION_EXEC`) target `windows 0.58`. If signatures differ (e.g. `VARIANT::from(i)` for the 1-based index, or `get_Item` shape), run `cargo doc -p windows --open` for `Win32::System::TaskScheduler` and adjust; the algorithm (enabled + logon trigger + first exec action's path) is unchanged.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/detector/
git commit -m "feat(detector): logon-triggered scheduled-task source"
```

---

## Task 7: Debug binary — run the monitor live

**Files:**
- Create: `src-tauri/src/bin/run_monitor.rs`

- [ ] **Step 1: Write the binary**

(Use the library name `LIBNAME` confirmed in Phase 1A Task 9; below assumes `startup_loading_bar_lib`.)

```rust
use startup_loading_bar_lib::detector::enumerate_startup_apps;
use startup_loading_bar_lib::monitor::{run, MonitorConfig};

fn main() {
    let expected = enumerate_startup_apps();
    println!("Watching {} expected app(s). Ctrl+C to stop.", expected.len());
    run(&expected, MonitorConfig::default(), |ev| {
        println!("{ev:?}");
    });
    println!("Done.");
}
```

- [ ] **Step 2: Run it and observe live events**

Run: `cargo run -p startup-loading-bar --bin run_monitor`
Expected: a stream of `AppLaunched`/`Progress`/`Settling` events, ending with a `Ready { elapsed_secs }` once CPU + disk go quiet for the window. (Running from an already-booted session settles quickly — that's fine; the real test is at login in 1D.)

- [ ] **Step 3: Run the full test suite**

Run: `cargo test -p startup-loading-bar 2>&1 | tail -25`
Expected: all tests PASS.

- [ ] **Step 4: Commit**

```bash
git add src-tauri/src/bin/run_monitor.rs
git commit -m "feat(monitor): run-monitor debug binary"
```

---

## Self-Review (completed during authoring)

**Spec coverage (Phase 1 design §"Readiness Monitor" + deferred scheduled tasks):**
- Live process detection (polling) → Tasks 3, 5 ✅ (polling chosen over WMI/ETW per spec's "fall back to polling"; documented)
- Already-running reconciliation → Task 5 (`detect_launched` before the loop) ✅
- Process→app matching with normalization → Task 3 ✅
- System-settling detection (CPU + disk, stability window) → Tasks 4, 5 ✅
- Events emitted (`app-launched`, `progress`, `settling`, `ready`) → Task 2 ✅
- Ready decision driven by settle signal → Task 5 ✅
- Scheduled-task logon source (deferred from 1A) → Task 6 ✅

**Placeholder scan:** Complete code in every step. The two API-verification notes (`sysinfo`, `windows`) specify exact intended semantics + how to adjust, consistent with 1A's `lnk` note — not placeholders.

**Type consistency:** `MonitorEvent` variants match between Task 2 and Task 5 emission sites. `match_running` (Task 3) signature matches its use in Task 5. `SettleDetector::new`/`observe` (Task 4) match Task 5 usage. `ExpectedApp` fields and the new `StartupSource::ScheduledTaskLogon` variant are consistent with 1A's type. `MonitorConfig`/`SettleConfig` field names consistent across Tasks 4, 5, 7.
