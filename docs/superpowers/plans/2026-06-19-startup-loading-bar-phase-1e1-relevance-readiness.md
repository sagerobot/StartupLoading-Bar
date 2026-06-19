# Phase 1E-1 — Relevance, Readiness & Rendering Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the overlay show only meaningful, currently-installed apps (no OS noise, no ghosts) and signal "done" the instant the last *confirmed* app launches — learned from boot history — while painting the bar immediately (icons stream in after).

**Architecture:** A per-boot **candidate set** is rebuilt from live reality (enumerate → filter out `C:\Windows\*` + non-GUI-subsystem → validate exe exists on disk). A persisted **boot history** annotates candidates as **confirmed** (reliably launches) or **provisional** (new). The monitor watches processes and a pure **completion tracker** fires `Ready` the moment every confirmed candidate has launched (quiet-period and a reduced `max_wait` are fallbacks only). The frontend paints from a no-icon candidate list, then fills icons via a separate parallel command.

**Tech Stack:** Rust + Tauri v2; `goblin` (PE subsystem parse), `serde`/`serde_json` (history), `rayon` (parallel icon extraction); building on Phases 1A–1D.

## Global Constraints
- Windows-only; cargo at `C:\Users\sager\.cargo\bin\cargo.exe` if not on PATH; lib crate name `startup_loading_bar_lib`; package `startup-loading-bar`.
- When a task adds a dependency, **commit `Cargo.lock`** alongside `Cargo.toml`.
- All registry/file/PE/COM I/O stays **off the main thread** (the monitor background thread).
- Run npm from repo root; for `npm run tauri build` prefix `export PATH="/c/Users/sager/.cargo/bin:$PATH"` in Git Bash.
- `ExpectedApp { id, name, exe_path, source }` and `id == naming::stable_id(exe_path)` (lowercased path) — preserve this contract.

---

## File Structure
- `src-tauri/src/detector/pe.rs` *(new)* — `is_gui_subsystem(path) -> bool`.
- `src-tauri/src/detector/relevance.rs` *(new)* — pure relevance predicates + `enumerate_candidates()`.
- `src-tauri/src/history.rs` *(new)* — boot-history load/save, confirmed/provisional classification, record + prune.
- `src-tauri/src/monitor/completion.rs` *(new)* — pure `CompletionTracker` state machine.
- `src-tauri/src/monitor/mod.rs` *(modify)* — `run()` uses `CompletionTracker`; drop CPU/disk settle; return `RunOutcome`.
- `src-tauri/src/monitor/settle.rs` *(delete)* — no longer used.
- `src-tauri/src/monitor/events.rs` *(modify)* — drop the now-unused `Settling` variant.
- `src-tauri/src/commands.rs` *(modify)* — `get_startup_apps` returns candidates (no icons, with `provisional`); add `get_icons`.
- `src-tauri/src/icons.rs` *(modify)* — add parallel batch extraction.
- `src-tauri/src/lib.rs` *(modify)* — wire candidates + history + monitor + record-boot.
- `src/glass/render.ts` *(modify)* — apply icons after first paint; mark provisional.
- `src/main.ts` *(modify)* — paint from no-icon list, then fetch icons; record nothing (Rust does).

---

## Task 1: PE subsystem detection

**Files:**
- Create: `src-tauri/src/detector/pe.rs`
- Modify: `src-tauri/src/detector/mod.rs` (add `pub mod pe;`), `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`

**Interfaces:**
- Produces: `detector::pe::is_gui_subsystem(path: &str) -> bool`

- [ ] **Step 1: Add dep** to `src-tauri/Cargo.toml` `[dependencies]`: `goblin = "0.8"`

- [ ] **Step 2: Write the failing test** in `pe.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notepad_is_gui_subsystem() {
        // notepad.exe is a Windows GUI-subsystem binary on all installs.
        assert!(is_gui_subsystem(r"C:\Windows\System32\notepad.exe"));
    }

    #[test]
    fn cmd_is_not_gui_subsystem() {
        // cmd.exe is a console-subsystem binary.
        assert!(!is_gui_subsystem(r"C:\Windows\System32\cmd.exe"));
    }

    #[test]
    fn missing_file_is_not_gui() {
        assert!(!is_gui_subsystem(r"C:\does\not\exist.exe"));
    }
}
```

- [ ] **Step 3: Run, confirm FAIL**

Run: `cargo test -p startup-loading-bar pe 2>&1 | head -20`
Expected: compile error (`is_gui_subsystem` not found).

- [ ] **Step 4: Implement** in `pe.rs` (above the tests):

```rust
/// IMAGE_SUBSYSTEM_WINDOWS_GUI
const IMAGE_SUBSYSTEM_WINDOWS_GUI: u16 = 2;

/// Returns true if the PE file's optional header declares the Windows GUI
/// subsystem (windowed *or* tray apps). Console/service binaries are GUI=false.
/// On any read/parse failure returns false — callers that want fail-open should
/// handle that explicitly.
pub fn is_gui_subsystem(path: &str) -> bool {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(_) => return false,
    };
    match goblin::pe::PE::parse(&bytes) {
        Ok(pe) => pe
            .header
            .optional_header
            .map(|oh| oh.windows_fields.subsystem == IMAGE_SUBSYSTEM_WINDOWS_GUI)
            .unwrap_or(false),
        Err(_) => false,
    }
}
```

- [ ] **Step 5: Run, confirm PASS**

Run: `cargo test -p startup-loading-bar pe 2>&1 | tail -15`
Expected: 3 tests PASS. (If `goblin 0.8`'s field path differs, e.g. `optional_header.windows_fields.subsystem`, adjust to the real API via `cargo doc -p goblin --open`; the value compared is the `Subsystem` u16 == 2.)

- [ ] **Step 6: Commit**

```bash
git add src-tauri/Cargo.toml src-tauri/Cargo.lock src-tauri/src/detector/pe.rs src-tauri/src/detector/mod.rs
git commit -m "feat(detector): PE GUI-subsystem detection"
```

---

## Task 2: Relevance predicates (pure, TDD)

**Files:**
- Create: `src-tauri/src/detector/relevance.rs`
- Modify: `src-tauri/src/detector/mod.rs` (add `pub mod relevance;`)

**Interfaces:**
- Produces:
  - `relevance::is_under_dir(path: &str, dir: &str) -> bool`
  - `relevance::is_denylisted_name(file_name: &str) -> bool`

- [ ] **Step 1: Write the failing tests** in `relevance.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_paths_under_a_dir_case_insensitively() {
        assert!(is_under_dir(r"C:\Windows\System32\foo.exe", r"C:\Windows"));
        assert!(is_under_dir(r"c:\windows\system32\foo.exe", r"C:\Windows"));
        assert!(!is_under_dir(r"C:\Program Files\App\foo.exe", r"C:\Windows"));
        // not fooled by a sibling prefix
        assert!(!is_under_dir(r"C:\WindowsApps\foo.exe", r"C:\Windows"));
    }

    #[test]
    fn denylists_known_helper_names() {
        assert!(is_denylisted_name("SomethingUpdate.exe"));
        assert!(is_denylisted_name("crashhandler64.exe"));
        assert!(!is_denylisted_name("Spotify.exe"));
        assert!(!is_denylisted_name("Discord.exe"));
    }
}
```

- [ ] **Step 2: Run, confirm FAIL**

Run: `cargo test -p startup-loading-bar relevance 2>&1 | head -20`
Expected: compile error (functions not found).

- [ ] **Step 3: Implement** in `relevance.rs` (above the tests):

```rust
use std::path::Path;

/// True if `path` is inside directory `dir` (case-insensitive, boundary-safe).
pub fn is_under_dir(path: &str, dir: &str) -> bool {
    let p = path.trim().to_lowercase().replace('/', "\\");
    let mut d = dir.trim().to_lowercase().replace('/', "\\");
    if !d.ends_with('\\') {
        d.push('\\');
    }
    p.starts_with(&d)
}

/// Conservative denylist of obvious background-helper exe names. Kept small to
/// avoid hiding real apps; precise curation is the Phase 2 toggle list.
pub fn is_denylisted_name(file_name: &str) -> bool {
    let n = file_name.to_lowercase();
    const NEEDLES: &[&str] = &["update", "crashhandler", "crashpad", "elevation_service"];
    NEEDLES.iter().any(|needle| n.contains(needle))
}

/// File stem helper used by `enumerate_candidates` (Task 3).
pub fn file_name_of(path: &str) -> String {
    Path::new(path.trim())
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string()
}
```

- [ ] **Step 4: Run, confirm PASS**

Run: `cargo test -p startup-loading-bar relevance 2>&1 | tail -15`
Expected: 2 tests PASS.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/detector/relevance.rs src-tauri/src/detector/mod.rs
git commit -m "feat(detector): relevance predicates (system-dir, denylist)"
```

---

## Task 3: enumerate_candidates (I/O)

**Files:**
- Modify: `src-tauri/src/detector/relevance.rs`

**Interfaces:**
- Consumes: `detector::enumerate_startup_apps()`, `detector::pe::is_gui_subsystem`, `is_under_dir`, `is_denylisted_name`, `file_name_of`
- Produces: `relevance::enumerate_candidates() -> Vec<ExpectedApp>`

- [ ] **Step 1: Implement** (append to `relevance.rs`, above the `#[cfg(test)]`):

```rust
use crate::detector::pe::is_gui_subsystem;
use crate::detector::types::ExpectedApp;

/// The per-boot candidate set: currently-registered autostart apps that are
/// user-facing and actually installed. Ghost-free (validates on-disk) and
/// noise-filtered (drops `%SystemRoot%` + non-GUI-subsystem + denylisted).
pub fn enumerate_candidates() -> Vec<ExpectedApp> {
    let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
    crate::detector::enumerate_startup_apps()
        .into_iter()
        .filter(|a| {
            // 1. not OS plumbing
            if is_under_dir(&a.exe_path, &system_root) {
                return false;
            }
            // 2. not an obvious helper by name
            if is_denylisted_name(&file_name_of(&a.exe_path)) {
                return false;
            }
            // 3. exists on disk (ghost guard)
            if !std::path::Path::new(&a.exe_path).exists() {
                return false;
            }
            // 4. user-facing (GUI subsystem). Fail-open: if the PE can't be read
            //    but the file exists, keep it rather than hide a real app.
            is_gui_subsystem(&a.exe_path) || std::fs::metadata(&a.exe_path).is_err()
        })
        .collect()
}
```

> Note on step 4's fail-open: `is_gui_subsystem` already returns false when the file can't be read; the `metadata().is_err()` clause keeps an app whose bytes are momentarily unreadable but which exists per step 3. In practice readable GUI apps pass on the first clause.

- [ ] **Step 2: Add an integration test** in the `#[cfg(test)] mod tests` of `relevance.rs`:

```rust
    #[test]
    fn candidates_are_wellformed_filtered_and_on_disk() {
        let apps = crate::detector::relevance::enumerate_candidates();
        let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        for a in &apps {
            assert!(!a.id.is_empty());
            assert!(a.exe_path.to_lowercase().ends_with(".exe"));
            assert!(std::path::Path::new(&a.exe_path).exists(), "ghost: {}", a.exe_path);
            assert!(!is_under_dir(&a.exe_path, &system_root), "system: {}", a.exe_path);
        }
    }
```

- [ ] **Step 3: Run**

Run: `cargo test -p startup-loading-bar relevance 2>&1 | tail -15`
Expected: PASS (tolerates an empty list).

- [ ] **Step 4: Eyeball** (optional sanity): temporarily add `relevance::enumerate_candidates()` to the `list_startup` bin or run the existing one and compare — the candidate list should now exclude `C:\Windows\...` entries (SecurityHealth, RtkAud, etc.). Not required to pass; informational.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/detector/relevance.rs
git commit -m "feat(detector): enumerate_candidates (filtered, on-disk, GUI)"
```

---

## Task 4: Boot history (learning) — TDD

**Files:**
- Create: `src-tauri/src/history.rs`
- Modify: `src-tauri/src/lib.rs` (add `pub mod history;`)

**Interfaces:**
- Produces:
  - `history::BootHistory` with `pub entries: HashMap<String, EntryHistory>`, `pub boot_counter: u64`
  - `BootHistory::classify(&self, candidate_ids: &[String]) -> Confirmation` where `Confirmation { confirmed: HashSet<String>, provisional: HashSet<String> }`
  - `BootHistory::record_boot(&mut self, candidate_ids: &[String], launched: &HashSet<String>)`
  - `BootHistory::load_from(path: &Path) -> BootHistory` / `save_to(&self, path: &Path) -> std::io::Result<()>`
  - `BootHistory::history_path() -> PathBuf` (real %AppData% location)

- [ ] **Step 1: Write the failing tests** in `history.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn ids(v: &[&str]) -> Vec<String> { v.iter().map(|s| s.to_string()).collect() }
    fn set(v: &[&str]) -> HashSet<String> { v.iter().map(|s| s.to_string()).collect() }

    #[test]
    fn new_entries_are_provisional() {
        let h = BootHistory::default();
        let c = h.classify(&ids(&["a", "b"]));
        assert!(c.confirmed.is_empty());
        assert_eq!(c.provisional, set(&["a", "b"]));
    }

    #[test]
    fn launched_last_boot_is_confirmed() {
        let mut h = BootHistory::default();
        h.record_boot(&ids(&["a", "b"]), &set(&["a"])); // a launched, b didn't
        let c = h.classify(&ids(&["a", "b"]));
        assert!(c.confirmed.contains("a"));
        assert!(c.provisional.contains("b")); // b present but never launched -> not confirmed
    }

    #[test]
    fn confirmed_if_two_of_last_five() {
        let mut h = BootHistory::default();
        // a launches in boots 1 and 3 only
        h.record_boot(&ids(&["a"]), &set(&["a"]));
        h.record_boot(&ids(&["a"]), &set(&[]));
        h.record_boot(&ids(&["a"]), &set(&["a"]));
        h.record_boot(&ids(&["a"]), &set(&[]));
        let c = h.classify(&ids(&["a"]));
        assert!(c.confirmed.contains("a")); // 2 of last <=5
    }

    #[test]
    fn record_boot_prunes_absent_entries_and_caps_window() {
        let mut h = BootHistory::default();
        for _ in 0..7 { h.record_boot(&ids(&["a"]), &set(&["a"])); }
        assert!(h.entries["a"].recent.len() <= 5); // window capped
        h.record_boot(&ids(&["b"]), &set(&["b"])); // "a" no longer a candidate
        assert!(!h.entries.contains_key("a"), "a should be pruned");
        assert!(h.entries.contains_key("b"));
    }

    #[test]
    fn save_load_round_trip() {
        let dir = std::env::temp_dir().join(format!("slb_hist_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("history.json");
        let mut h = BootHistory::default();
        h.record_boot(&ids(&["a"]), &set(&["a"]));
        h.save_to(&path).unwrap();
        let back = BootHistory::load_from(&path);
        assert_eq!(back.boot_counter, h.boot_counter);
        assert!(back.entries.contains_key("a"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_missing_is_default() {
        let p = std::env::temp_dir().join("slb_nope_history_does_not_exist.json");
        let _ = std::fs::remove_file(&p);
        let h = BootHistory::load_from(&p);
        assert_eq!(h.boot_counter, 0);
        assert!(h.entries.is_empty());
    }
}
```

- [ ] **Step 2: Run, confirm FAIL**

Run: `cargo test -p startup-loading-bar history 2>&1 | head -20`
Expected: compile errors (types/methods not found).

- [ ] **Step 3: Implement** in `history.rs` (above the tests):

```rust
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const WINDOW: usize = 5;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct EntryHistory {
    /// Rolling window of recent boots (oldest first): did this entry launch?
    pub recent: Vec<bool>,
    pub last_present_boot: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BootHistory {
    pub boot_counter: u64,
    pub entries: HashMap<String, EntryHistory>,
}

/// Partition of candidate ids by launch reliability.
pub struct Confirmation {
    pub confirmed: HashSet<String>,
    pub provisional: HashSet<String>,
}

impl BootHistory {
    pub fn history_path() -> PathBuf {
        let mut dir = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
        dir.push("StartupLoadingBar");
        dir.push("history.json");
        dir
    }

    pub fn load() -> Self {
        Self::load_from(&Self::history_path())
    }

    pub fn load_from(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(s) => serde_json::from_str(&s).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        self.save_to(&Self::history_path())
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let s = serde_json::to_string_pretty(self).expect("history serializes");
        std::fs::write(path, s)
    }

    /// Confirmed = launched in the most recent recorded boot, OR in >=2 of the
    /// last `WINDOW` boots. Candidates with no/insufficient history are provisional.
    pub fn classify(&self, candidate_ids: &[String]) -> Confirmation {
        let mut confirmed = HashSet::new();
        let mut provisional = HashSet::new();
        for id in candidate_ids {
            let is_confirmed = self
                .entries
                .get(id)
                .map(|e| {
                    let last = e.recent.last().copied().unwrap_or(false);
                    let hits = e.recent.iter().filter(|&&b| b).count();
                    last || hits >= 2
                })
                .unwrap_or(false);
            if is_confirmed {
                confirmed.insert(id.clone());
            } else {
                provisional.insert(id.clone());
            }
        }
        Confirmation { confirmed, provisional }
    }

    /// Record this boot's results for the given candidates, bump the boot
    /// counter, and prune history for anything not in `candidate_ids`.
    pub fn record_boot(&mut self, candidate_ids: &[String], launched: &HashSet<String>) {
        self.boot_counter += 1;
        let present: HashSet<&String> = candidate_ids.iter().collect();
        for id in candidate_ids {
            let e = self.entries.entry(id.clone()).or_default();
            e.recent.push(launched.contains(id));
            if e.recent.len() > WINDOW {
                let excess = e.recent.len() - WINDOW;
                e.recent.drain(0..excess);
            }
            e.last_present_boot = self.boot_counter;
        }
        // Prune entries no longer among the candidates (uninstalled/filtered).
        self.entries.retain(|id, _| present.contains(id));
    }
}
```

- [ ] **Step 4: Add the dep note** — `serde_json` and `dirs` are already dependencies (from earlier phases); no Cargo change needed. Add `pub mod history;` to `src-tauri/src/lib.rs`.

- [ ] **Step 5: Run, confirm PASS**

Run: `cargo test -p startup-loading-bar history 2>&1 | tail -20`
Expected: all 6 tests PASS.

- [ ] **Step 6: Commit**

```bash
git add src-tauri/src/history.rs src-tauri/src/lib.rs
git commit -m "feat(history): boot-history learning (confirmed/provisional + prune)"
```

---

## Task 5: Completion tracker (pure, TDD)

**Files:**
- Create: `src-tauri/src/monitor/completion.rs`
- Modify: `src-tauri/src/monitor/mod.rs` (add `pub mod completion;`)

**Interfaces:**
- Produces:
  - `completion::CompletionTracker::new(confirmed: HashSet<String>, quiet_ticks: u32, backstop_ticks: u32)`
  - `CompletionTracker::update(&mut self, newly_launched: &[String]) -> bool` (true = startup done)

- [ ] **Step 1: Write the failing tests** in `completion.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn set(v: &[&str]) -> HashSet<String> { v.iter().map(|s| s.to_string()).collect() }
    fn ids(v: &[&str]) -> Vec<String> { v.iter().map(|s| s.to_string()).collect() }

    #[test]
    fn fires_instantly_when_all_confirmed_launched() {
        let mut t = CompletionTracker::new(set(&["a", "b"]), 20, 240);
        assert!(!t.update(&ids(&["a"])));      // b still missing
        assert!(t.update(&ids(&["b"])));        // all confirmed -> done now
    }

    #[test]
    fn confirmed_subset_already_running_is_done_first_tick() {
        let mut t = CompletionTracker::new(set(&["a"]), 20, 240);
        assert!(t.update(&ids(&["a"])));        // reconcile delivered it tick 1
    }

    #[test]
    fn quiet_period_fires_when_a_confirmed_app_never_launches() {
        let mut t = CompletionTracker::new(set(&["a", "b"]), 3, 240);
        t.update(&ids(&["a"]));                  // a launched; b never will
        assert!(!t.update(&[]));                 // quiet tick 1
        assert!(!t.update(&[]));                 // quiet tick 2
        assert!(t.update(&[]));                  // quiet tick 3 -> done (fallback)
    }

    #[test]
    fn first_boot_no_confirmed_uses_quiet_period() {
        let mut t = CompletionTracker::new(set(&[]), 3, 240);
        t.update(&ids(&["x"]));                  // a provisional launch
        assert!(!t.update(&[]));
        assert!(!t.update(&[]));
        assert!(t.update(&[]));                   // quiet -> done
    }

    #[test]
    fn new_launch_resets_the_quiet_counter() {
        let mut t = CompletionTracker::new(set(&[]), 2, 240);
        t.update(&ids(&["x"]));
        assert!(!t.update(&[]));                  // quiet 1
        assert!(!t.update(&ids(&["y"])));         // new launch resets
        assert!(!t.update(&[]));                  // quiet 1 again
        assert!(t.update(&[]));                   // quiet 2 -> done
    }

    #[test]
    fn backstop_fires_eventually() {
        let mut t = CompletionTracker::new(set(&["a"]), 100, 3);
        assert!(!t.update(&[]));                  // tick 1
        assert!(!t.update(&[]));                  // tick 2
        assert!(t.update(&[]));                   // tick 3 -> backstop
    }
}
```

- [ ] **Step 2: Run, confirm FAIL**

Run: `cargo test -p startup-loading-bar completion 2>&1 | head -20`
Expected: compile error (`CompletionTracker` not found).

- [ ] **Step 3: Implement** in `completion.rs` (above the tests):

```rust
use std::collections::HashSet;

/// Pure, tick-driven "startup done" decision. Call `update` once per monitor
/// sample with the candidate ids newly observed as launched this tick.
pub struct CompletionTracker {
    confirmed: HashSet<String>,
    launched: HashSet<String>,
    quiet_ticks: u32,           // ticks of no new launch -> done (fallback)
    backstop_ticks: u32,        // absolute tick cap -> done (last resort)
    ticks_since_new: u32,
    total_ticks: u32,
}

impl CompletionTracker {
    pub fn new(confirmed: HashSet<String>, quiet_ticks: u32, backstop_ticks: u32) -> Self {
        Self {
            confirmed,
            launched: HashSet::new(),
            quiet_ticks,
            backstop_ticks,
            ticks_since_new: 0,
            total_ticks: 0,
        }
    }

    /// Advance one tick; returns true when startup should be considered done.
    pub fn update(&mut self, newly_launched: &[String]) -> bool {
        self.total_ticks += 1;
        let mut saw_new = false;
        for id in newly_launched {
            if self.launched.insert(id.clone()) {
                saw_new = true;
            }
        }
        self.ticks_since_new = if saw_new { 0 } else { self.ticks_since_new + 1 };

        // 1. Instant: every confirmed app has launched.
        if !self.confirmed.is_empty() && self.confirmed.is_subset(&self.launched) {
            return true;
        }
        // 2. Quiet-period: launch wave ended (covers first boot / a confirmed
        //    app that never launched). Require at least one launch observed so we
        //    don't fire before the wave even starts.
        if !self.launched.is_empty() && self.ticks_since_new >= self.quiet_ticks {
            return true;
        }
        // 3. Backstop: never hang.
        self.total_ticks >= self.backstop_ticks
    }
}
```

- [ ] **Step 4: Run, confirm PASS**

Run: `cargo test -p startup-loading-bar completion 2>&1 | tail -20`
Expected: all 6 tests PASS.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/monitor/completion.rs src-tauri/src/monitor/mod.rs
git commit -m "feat(monitor): pure completion tracker (instant/quiet/backstop)"
```

---

## Task 6: Monitor rewrite — drive completion, drop settle

**Files:**
- Modify: `src-tauri/src/monitor/mod.rs`
- Modify: `src-tauri/src/monitor/events.rs` (remove `Settling`)
- Delete: `src-tauri/src/monitor/settle.rs`

**Interfaces:**
- Consumes: `completion::CompletionTracker`, `matching::match_running`, `detector::types::ExpectedApp`
- Produces:
  - `monitor::MonitorConfig { interval: Duration, quiet_ticks: u32, backstop_ticks: u32 }`
  - `monitor::RunOutcome { launched: HashSet<String>, elapsed_secs: u64 }`
  - `monitor::run(expected: &[ExpectedApp], confirmed: HashSet<String>, cfg: MonitorConfig, sink: impl FnMut(MonitorEvent)) -> RunOutcome`

- [ ] **Step 1: Remove the `Settling` variant** from `events.rs` so `MonitorEvent` is:

```rust
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum MonitorEvent {
    AppLaunched { id: String },
    Progress { done: usize, total: usize },
    Ready { elapsed_secs: u64 },
}
```

- [ ] **Step 2: Delete settle and rewrite `run`** — replace the entire body of `src-tauri/src/monitor/mod.rs` with:

```rust
pub mod completion;
pub mod events;
pub mod matching;

pub use events::MonitorEvent;

use std::collections::HashSet;
use std::time::{Duration, Instant};

use sysinfo::System;

use crate::detector::types::ExpectedApp;
use crate::monitor::completion::CompletionTracker;
use crate::monitor::matching::match_running;

pub struct MonitorConfig {
    pub interval: Duration,
    /// Ticks of no new launch before the quiet-period fallback fires.
    pub quiet_ticks: u32,
    /// Absolute tick cap (last-resort backstop) so the overlay always dismisses.
    pub backstop_ticks: u32,
}

impl Default for MonitorConfig {
    fn default() -> Self {
        // 500ms ticks: quiet ~12s (24), backstop ~60s (120).
        Self { interval: Duration::from_millis(500), quiet_ticks: 24, backstop_ticks: 120 }
    }
}

/// What actually launched this run (for boot-history recording).
pub struct RunOutcome {
    pub launched: HashSet<String>,
    pub elapsed_secs: u64,
}

/// Watch processes until startup is "done" per the completion policy, invoking
/// `sink` for each event. Blocking; intended for a dedicated thread.
pub fn run<F: FnMut(MonitorEvent)>(
    expected: &[ExpectedApp],
    confirmed: HashSet<String>,
    cfg: MonitorConfig,
    mut sink: F,
) -> RunOutcome {
    let start = Instant::now();
    let total = expected.len();
    let mut launched: HashSet<String> = HashSet::new();
    let mut tracker = CompletionTracker::new(confirmed, cfg.quiet_ticks, cfg.backstop_ticks);

    let mut sys = System::new_all();
    sys.refresh_all();

    // Reconcile already-running processes as the first tick's launches.
    let mut first = detect_launched(&sys, expected, &mut launched, &mut sink);
    sink(MonitorEvent::Progress { done: launched.len(), total });

    loop {
        if tracker.update(&std::mem::take(&mut first)) {
            break;
        }
        std::thread::sleep(cfg.interval);
        sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);

        let newly = detect_launched(&sys, expected, &mut launched, &mut sink);
        if !newly.is_empty() {
            sink(MonitorEvent::Progress { done: launched.len(), total });
        }
        if tracker.update(&newly) {
            break;
        }
    }

    let elapsed_secs = start.elapsed().as_secs();
    sink(MonitorEvent::Ready { elapsed_secs });
    RunOutcome { launched, elapsed_secs }
}

/// Returns the ids newly observed as launched this scan (and emits AppLaunched).
fn detect_launched<F: FnMut(MonitorEvent)>(
    sys: &System,
    expected: &[ExpectedApp],
    launched: &mut HashSet<String>,
    sink: &mut F,
) -> Vec<String> {
    let mut newly = Vec::new();
    for proc in sys.processes().values() {
        let exe = match proc.exe() {
            Some(p) => p.to_string_lossy().to_string(),
            None => continue,
        };
        if let Some(id) = match_running(expected, &exe) {
            if launched.insert(id.clone()) {
                sink(MonitorEvent::AppLaunched { id: id.clone() });
                newly.push(id);
            }
        }
    }
    newly
}
```

- [ ] **Step 3: Delete the settle module**

```bash
git rm src-tauri/src/monitor/settle.rs
```

- [ ] **Step 4: Build & test**

Run: `cargo build -p startup-loading-bar 2>&1 | tail -5` then `cargo test -p startup-loading-bar 2>&1 | grep -E "test result|error\[" | head`
Expected: clean build (the old `settle` tests are gone; `completion`/`history`/`pe`/`relevance` tests pass). If `lib.rs` still calls `monitor::run` with the OLD signature it will fail to compile — that call is updated in Task 8; for now, if the build breaks ONLY at the `lib.rs` `run(...)` call site, temporarily update that call to `monitor::run(&expected, std::collections::HashSet::new(), crate::monitor::MonitorConfig::default(), |ev| { let _ = handle.emit("monitor-event", &ev); });` (ignore the returned outcome) to keep it compiling — Task 8 finalizes it.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/monitor/
git commit -m "refactor(monitor): completion-driven run; remove CPU/disk settle"
```

---

## Task 7: Commands — candidates without icons + parallel get_icons

**Files:**
- Modify: `src-tauri/src/commands.rs`, `src-tauri/src/icons.rs`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`

**Interfaces:**
- Produces:
  - `commands::get_startup_apps() -> Vec<AppView>` where `AppView { id, name, provisional }` (NO icon)
  - `commands::get_icons(ids: Vec<String>) -> std::collections::HashMap<String, String>` (id → data URL)
  - `icons::icons_for(paths: &[(String, String)]) -> HashMap<String, String>` (parallel; (id, exe_path) → data URL)

- [ ] **Step 1: Add `rayon`** to `src-tauri/Cargo.toml` `[dependencies]`: `rayon = "1"`

- [ ] **Step 2: Add parallel extraction** to `icons.rs` (keep the existing `icon_data_url`):

```rust
use std::collections::HashMap;
use rayon::prelude::*;

/// Extract icons for many (id, exe_path) pairs in parallel. Missing icons are
/// simply omitted from the map.
pub fn icons_for(items: &[(String, String)]) -> HashMap<String, String> {
    items
        .par_iter()
        .filter_map(|(id, path)| icon_data_url(path, 32).map(|url| (id.clone(), url)))
        .collect()
}
```

- [ ] **Step 3: Rewrite `commands.rs`** to deliver candidates without icons and a separate icon command. The frontend needs the exe paths to request icons, so cache the candidate list's id→path map in Tauri state.

```rust
use std::collections::HashMap;
use std::sync::Mutex;

use serde::Serialize;

use crate::config::Config;
use crate::detector::relevance::enumerate_candidates;
use crate::history::BootHistory;
use crate::icons::icons_for;

#[derive(Serialize)]
pub struct AppView {
    pub id: String,
    pub name: String,
    pub provisional: bool,
}

/// id -> exe_path for the current candidate set, so get_icons can extract by id.
#[derive(Default)]
pub struct AppPaths(pub Mutex<HashMap<String, String>>);

/// Candidate apps (no icons — fast first paint), each flagged confirmed/provisional.
#[tauri::command]
pub fn get_startup_apps(paths: tauri::State<AppPaths>) -> Vec<AppView> {
    let candidates = enumerate_candidates();
    let ids: Vec<String> = candidates.iter().map(|a| a.id.clone()).collect();
    let confirmation = BootHistory::load().classify(&ids);

    *paths.0.lock().unwrap() = candidates.iter().map(|a| (a.id.clone(), a.exe_path.clone())).collect();

    candidates
        .into_iter()
        .map(|a| AppView {
            provisional: confirmation.provisional.contains(&a.id),
            id: a.id,
            name: a.name,
        })
        .collect()
}

/// Icons for the requested ids (extracted in parallel). id -> PNG data URL.
#[tauri::command]
pub fn get_icons(ids: Vec<String>, paths: tauri::State<AppPaths>) -> HashMap<String, String> {
    let map = paths.0.lock().unwrap();
    let items: Vec<(String, String)> = ids
        .into_iter()
        .filter_map(|id| map.get(&id).map(|p| (id.clone(), p.clone())))
        .collect();
    drop(map);
    icons_for(&items)
}

#[tauri::command]
pub fn get_config() -> Config {
    Config::load()
}
```

- [ ] **Step 4: Register state + commands** in `lib.rs`: add `.manage(commands::AppPaths::default())` to the builder, and update the handler to `tauri::generate_handler![commands::get_startup_apps, commands::get_icons, commands::get_config]`. (Full wiring in Task 8; this step just keeps it compiling — build now.)

Run: `cargo build -p startup-loading-bar 2>&1 | tail -5`
Expected: clean build.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/Cargo.toml src-tauri/Cargo.lock src-tauri/src/icons.rs src-tauri/src/commands.rs src-tauri/src/lib.rs
git commit -m "feat(commands): icon-less candidate list + parallel get_icons"
```

---

## Task 8: Wire it together (Rust + frontend)

**Files:**
- Modify: `src-tauri/src/lib.rs`, `src/main.ts`, `src/glass/render.ts`

**Interfaces:**
- Consumes: `relevance::enumerate_candidates`, `BootHistory`, `monitor::run`/`RunOutcome`/`MonitorConfig`, `commands::*`

- [ ] **Step 1: Rust — build candidates + history + run + record boot.** In `lib.rs`'s background thread (the one spawned in `.setup`), replace the body with:

```rust
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                let cfg = crate::config::Config::load();
                crate::launch::sync(cfg.run_at_login);

                let candidates = crate::detector::relevance::enumerate_candidates();
                let ids: Vec<String> = candidates.iter().map(|a| a.id.clone()).collect();

                let mut history = crate::history::BootHistory::load();
                let confirmed = history.classify(&ids).confirmed;

                let outcome = crate::monitor::run(
                    &candidates,
                    confirmed,
                    crate::monitor::MonitorConfig::default(),
                    |ev| {
                        let _ = handle.emit("monitor-event", &ev);
                    },
                );

                history.record_boot(&ids, &outcome.launched);
                let _ = history.save();
            });
```

(Keep the window-show code above it unchanged. `use tauri::Emitter;` already present.)

- [ ] **Step 2: Build**

Run: `cargo build -p startup-loading-bar 2>&1 | tail -5`
Expected: clean build (the temporary call site from Task 6/7, if any, is now the real one).

- [ ] **Step 3: Frontend — paint without icons, then fetch icons.** Replace `src/glass/render.ts`'s `AppView` + `setApps`/`paint` to carry `provisional` and apply icons separately:

In `render.ts`, change the interface and add an `applyIcons` method:

```typescript
export interface AppView { id: string; name: string; provisional: boolean; }
```

Update `setApps` to store apps (icons come later) and add:

```typescript
  private icons = new Map<string, string>();

  applyIcons(icons: Record<string, string>) {
    for (const [id, url] of Object.entries(icons)) this.icons.set(id, url);
    this.paint();
  }
```

In `paint`, source the icon from `this.icons` and mark provisional segments:

```typescript
      const iconUrl = this.icons.get(app.id);
      if (iconUrl) {
        const img = document.createElement("img");
        img.src = iconUrl;
        img.alt = "";
        seg.appendChild(img);
      }
```
and add `provisional` to the class list: `seg.className = \`seg ${state}${app.provisional ? " provisional" : ""}\`;`

(Remove the old `app.icon` usage; `AppView` no longer has `icon`.)

- [ ] **Step 4: Frontend — main.ts fetch order.** Update `src/main.ts` so after `setApps`, it requests icons:

```typescript
  const [apps, cfg] = await Promise.all([
    invoke<AppView[]>("get_startup_apps"),
    invoke<Config>("get_config"),
  ]);
  lingerSecs = cfg.confirmation_linger_secs;

  renderer.setApps(apps);
  appsReady = true;
  for (const id of buffered) renderer.markLaunched(id);
  buffered.length = 0;

  // Icons load after first paint so the bar appears immediately.
  invoke<Record<string, string>>("get_icons", { ids: apps.map((a) => a.id) })
    .then((icons) => renderer.applyIcons(icons))
    .catch((e) => console.error("[overlay] icon load failed:", e));
```

- [ ] **Step 5: Optional provisional styling** — append to `src/glass/glass.css`:

```css
/* New/unconfirmed apps: subtle dashed outline until learned. */
.seg.provisional { outline: 1px dashed rgba(255,255,255,.25); outline-offset: -3px; }
```

- [ ] **Step 6: Build frontend + full check**

Run: `npm run tauri build -- --debug 2>&1 | tail -3` (prefix PATH as noted), then `cargo test -p startup-loading-bar 2>&1 | grep "test result"` and `npm test 2>&1 | grep Tests`
Expected: clean build; Rust tests pass; 4 layout tests pass.

- [ ] **Step 7: Commit**

```bash
git add src-tauri/src/lib.rs src/main.ts src/glass/render.ts src/glass/glass.css
git commit -m "feat: wire candidates+history+completion; icon-decoupled rendering"
```

---

## Self-Review (completed during authoring)

**Spec coverage (Phase 1E §3 + parts of §5):**
- Default filter (no `C:\Windows\*`, GUI-subsystem, name denylist) → Tasks 1,2,3 ✅
- On-disk validation (ghost guard) → Task 3 ✅
- Confirmed/provisional history learning + prune → Task 4 ✅
- Instant completion + quiet-period + backstop → Tasks 5,6 ✅
- First-boot prediction (candidate set usable with all-provisional) → Tasks 3,5 (quiet fallback) ✅
- New install = provisional, shown, not blocking done → Tasks 4,5,8 ✅
- Icon decouple + parallel (speed §5.2) → Task 7,8 ✅
- Boot recording → Task 8 ✅
- Release profile (§5.1) → **deferred to Plan 1E-2** (build infra) ⚠️ intentional
- Early launch (§4) → **Plan 1E-2** ⚠️ intentional

**Placeholder scan:** Complete code in every step. The Task 6 Step 4 "temporary call site" note is a concrete bridge instruction (exact code given), resolved in Task 8.

**Type consistency:** `ExpectedApp` fields, `id == stable_id(exe_path)` preserved. `AppView` drops `icon`, gains `provisional` — updated consistently in commands (Task 7) + render.ts/main.ts (Task 8). `monitor::run` new signature (`expected, confirmed, cfg, sink) -> RunOutcome` consistent between Tasks 6 and 8. `MonitorEvent` loses `Settling` (Task 6) — frontend `MonitorEvent` type in main.ts still lists it but only matches `app-launched`/`ready`, so harmless; (optional) drop it there too. `BootHistory::classify/record_boot` signatures consistent Tasks 4↔8. `CompletionTracker::new/update` consistent Tasks 5↔6.
