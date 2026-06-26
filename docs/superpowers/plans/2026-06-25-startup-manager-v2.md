# Startup Manager v2 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the Startup Manager friendly (icons, real names, clear toggle vs. hide, deliberate rename, Advanced override) and add per-app startup **time** and relative **impact**.

**Architecture:** Backend piggybacks per-app measurement on the existing readiness-monitor `sysinfo` scan (start time vs. boot time → "N s into boot"; CPU+disk → relative impact score), persists rolling windows in `EntryHistory`, and enriches `list_startup_entries`. The frontend section is rewritten as inline rows; impact bucketing (Low/Med/High) and sorting are pure client-side helpers. A persisted `manager_sort` config field remembers the sort.

**Tech Stack:** Rust + Tauri 2 (backend, `sysinfo` 0.32, `winreg`, `serde`), TypeScript + Vite + Vitest (frontend).

## Global Constraints

- **No new dependencies.** `sysinfo` 0.32, `dirs` 5, `winreg` 0.52 are already in `src-tauri/Cargo.toml`. (So no `Cargo.lock` change to commit.)
- **Id space:** every app id is `naming::stable_id(exe_path)` = trimmed-lowercased exe path. Manager rows and `BootHistory` entries share this id; never invent a second key.
- **Backward-compatible persistence:** every new `Config`/`EntryHistory` field is `#[serde(default)]`; old `config.toml` / `history.json` must still load.
- **Honest, relative impact:** impact is approximate, presented as a bar **plus** Low/Med/High, computed relative to the other rows. Never a precise absolute number.
- **Anti-cheat override stays session-only** (never persisted), defaults off — unchanged from v1.
- **Build hygiene (Windows):** a running resident instance locks the release exe. Kill it before `cargo build`/`tauri build`: `taskkill //F //IM "StartupLoadingBar.exe" 2>/dev/null || true`. Run Rust tests from `src-tauri/` with `cargo test`. Run frontend tests with `npx vitest run <file>` from the repo root.
- **Tauri command/state registration:** new commands and managed state must be added to the `invoke_handler!`/`.manage(...)` lists in `src-tauri/src/lib.rs` (around lines 36–53).

---

### Task 1: Friendly name resolution

Stop showing reverse-DNS registry value names (`io.wowupcf.jliddev`); prefer the exe's own name. Applies to both the overlay (`ExpectedApp.name`) and the manager (`ManagedEntry.detected_name`).

**Files:**
- Modify: `src-tauri/src/detector/naming.rs` (add `friendly_name`)
- Modify: `src-tauri/src/detector/registry.rs:86-95` and `:132-143` (use it)
- Test: `src-tauri/src/detector/naming.rs` (`#[cfg(test)]`)

**Interfaces:**
- Produces: `pub fn friendly_name(exe_path: &str, value_name: &str) -> String`

- [ ] **Step 1: Write the failing tests** — append to the `tests` module in `naming.rs`:

```rust
    #[test]
    fn friendly_prefers_exe_stem_over_reverse_dns_value_name() {
        // The reverse-DNS junk is the registry value name; the exe is the real app.
        assert_eq!(friendly_name(r"C:\Program Files\WowUp\WowUp.exe", "io.wowupcf.jliddev"), "WowUp");
    }

    #[test]
    fn friendly_falls_back_to_value_name_for_generic_exe() {
        // A generic launcher stem is worse than a human value name — keep the name.
        assert_eq!(friendly_name(r"C:\Apps\Acme\Update.exe", "Acme Updater"), "Acme Updater");
    }

    #[test]
    fn friendly_uses_value_name_when_no_exe() {
        assert_eq!(friendly_name("", "Some App"), "Some App");
    }

    #[test]
    fn friendly_uses_exe_stem_when_value_name_empty() {
        assert_eq!(friendly_name(r"C:\x\Spotify.exe", "   "), "Spotify");
    }
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cd src-tauri && cargo test friendly_`
Expected: FAIL — `cannot find function friendly_name`.

- [ ] **Step 3: Implement `friendly_name`** — add to `naming.rs` (after `display_name`):

```rust
/// Generic exe stems that are less informative than a human-written value name.
const GENERIC_STEMS: &[&str] = &[
    "update", "updater", "launcher", "launch", "setup", "install", "installer",
    "app", "application", "main", "start", "run", "bin", "client", "service",
];

/// Friendly display name for an autostart entry. Prefers the exe's own file
/// stem (so reverse-DNS registry value names like `io.wowupcf.jliddev` become
/// `WowUp`), but keeps a human-written value name when the exe stem is generic
/// (e.g. `Update.exe`) or there is no usable exe path.
pub fn friendly_name(exe_path: &str, value_name: &str) -> String {
    let value = value_name.trim();
    let stem = display_name(exe_path); // "Unknown" when the path is empty/odd
    let stem_is_usable =
        stem != "Unknown" && !GENERIC_STEMS.contains(&stem.to_lowercase().as_str());
    if stem_is_usable {
        stem
    } else if !value.is_empty() {
        value.to_string()
    } else {
        stem
    }
}
```

- [ ] **Step 4: Run tests to verify they pass**

Run: `cd src-tauri && cargo test friendly_`
Expected: PASS (4 tests).

- [ ] **Step 5: Wire both registry call sites** — in `registry.rs`, replace the two `name:` / `detected_name:` `if value_name.trim().is_empty() { display_name(&exe) } else { value_name.trim().to_string() }` blocks.

At `:86-95` (the `ExpectedApp` push), replace the `name:` field with:
```rust
                name: crate::detector::naming::friendly_name(&exe, &value_name),
```
At `:132-143` (the `ManagedEntry` push), replace the `detected_name:` field with:
```rust
                detected_name: crate::detector::naming::friendly_name(&exe, &value_name),
```
`display_name` may now be unused in `registry.rs`; if the compiler warns, drop it from the `use crate::detector::naming::{display_name, stable_id};` import (leave `stable_id`).

- [ ] **Step 6: Verify the crate builds and tests pass**

Run: `cd src-tauri && cargo test`
Expected: PASS, no warnings about unused `display_name`.

- [ ] **Step 7: Commit**

```bash
git add src-tauri/src/detector/naming.rs src-tauri/src/detector/registry.rs
git commit -m "feat(manager): friendly names from exe, not reverse-DNS value names"
```

---

### Task 2: Boot-history time/impact windows

Add rolling per-app windows for "seconds into boot" and "impact score", plus averages. A separate `record_measurements` keeps the existing `record_boot` (and its tests) untouched.

**Files:**
- Modify: `src-tauri/src/history.rs` (extend `EntryHistory`, add methods)
- Test: `src-tauri/src/history.rs` (`#[cfg(test)]`)

**Interfaces:**
- Consumes: `WINDOW` (existing const = 5), `BootHistory.entries: HashMap<String, EntryHistory>`
- Produces:
  - `EntryHistory.start_offsets: Vec<u32>`, `EntryHistory.impact_scores: Vec<f64>`
  - `EntryHistory::avg_start_offset(&self) -> Option<u32>`
  - `EntryHistory::avg_impact(&self) -> Option<f64>`
  - `BootHistory::record_measurements(&mut self, start_offsets: &HashMap<String, u32>, impact_scores: &HashMap<String, f64>)`

- [ ] **Step 1: Write the failing tests** — append to the `tests` module in `history.rs`:

```rust
    #[test]
    fn record_measurements_pushes_and_caps_window() {
        let mut h = BootHistory::default();
        for i in 0..7u32 {
            let offs: HashMap<String, u32> = [("a".to_string(), 30 + i)].into_iter().collect();
            let imps: HashMap<String, f64> = [("a".to_string(), 100.0 + i as f64)].into_iter().collect();
            h.record_measurements(&offs, &imps);
        }
        let e = &h.entries["a"];
        assert!(e.start_offsets.len() <= 5);
        assert!(e.impact_scores.len() <= 5);
        // Kept the most recent 5 (32..=36 for offsets).
        assert_eq!(e.start_offsets, vec![32, 33, 34, 35, 36]);
    }

    #[test]
    fn record_measurements_only_touches_present_ids() {
        let mut h = BootHistory::default();
        let offs: HashMap<String, u32> = [("a".to_string(), 10)].into_iter().collect();
        let imps: HashMap<String, f64> = [("a".to_string(), 5.0)].into_iter().collect();
        h.record_measurements(&offs, &imps);
        assert!(h.entries.contains_key("a"));
        assert!(!h.entries.contains_key("b"));
    }

    #[test]
    fn averages_round_and_handle_empty() {
        let mut e = EntryHistory::default();
        assert_eq!(e.avg_start_offset(), None);
        assert_eq!(e.avg_impact(), None);
        e.start_offsets = vec![40, 36, 39]; // mean 38.33 -> 38
        e.impact_scores = vec![10.0, 20.0];  // mean 15.0
        assert_eq!(e.avg_start_offset(), Some(38));
        assert_eq!(e.avg_impact(), Some(15.0));
    }

    #[test]
    fn old_history_without_new_fields_loads() {
        // EntryHistory serialized before these fields existed must still deserialize.
        let json = r#"{"recent":[true],"last_present_boot":3}"#;
        let e: EntryHistory = serde_json::from_str(json).unwrap();
        assert!(e.start_offsets.is_empty());
        assert!(e.impact_scores.is_empty());
    }
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cd src-tauri && cargo test -p startup-loading-bar measurements averages old_history_without`
Expected: FAIL — missing fields/methods. (If the package name differs, plain `cargo test record_measurements` works.)

- [ ] **Step 3: Extend `EntryHistory`** — add two fields to the struct (after `launch_ranks`):

```rust
    /// Rolling window of "seconds after boot" this entry's process appeared.
    #[serde(default)]
    pub start_offsets: Vec<u32>,
    /// Rolling window of this entry's relative startup impact score.
    #[serde(default)]
    pub impact_scores: Vec<f64>,
```

- [ ] **Step 4: Add the average methods** — add an `impl EntryHistory` block (e.g. just below the struct):

```rust
impl EntryHistory {
    /// Mean "seconds into boot" over the window, rounded; None if no samples.
    pub fn avg_start_offset(&self) -> Option<u32> {
        if self.start_offsets.is_empty() {
            return None;
        }
        let sum: u64 = self.start_offsets.iter().map(|&v| v as u64).sum();
        Some(((sum as f64 / self.start_offsets.len() as f64).round()) as u32)
    }

    /// Mean impact score over the window; None if no samples.
    pub fn avg_impact(&self) -> Option<f64> {
        if self.impact_scores.is_empty() {
            return None;
        }
        Some(self.impact_scores.iter().sum::<f64>() / self.impact_scores.len() as f64)
    }
}
```

- [ ] **Step 5: Add `record_measurements`** — add to the existing `impl BootHistory` block (after `record_boot`):

```rust
    /// Append this boot's per-app measurements (seconds-into-boot and impact
    /// score) to each present id's rolling window, trimming to `WINDOW`. Only
    /// ids appearing in the maps are touched (mirrors `launch_ranks`: samples,
    /// not boots). Call after `record_boot`.
    pub fn record_measurements(
        &mut self,
        start_offsets: &HashMap<String, u32>,
        impact_scores: &HashMap<String, f64>,
    ) {
        fn push_cap<T: Copy>(buf: &mut Vec<T>, v: T) {
            buf.push(v);
            if buf.len() > WINDOW {
                let excess = buf.len() - WINDOW;
                buf.drain(0..excess);
            }
        }
        for (id, &off) in start_offsets {
            push_cap(&mut self.entries.entry(id.clone()).or_default().start_offsets, off);
        }
        for (id, &imp) in impact_scores {
            push_cap(&mut self.entries.entry(id.clone()).or_default().impact_scores, imp);
        }
    }
```

- [ ] **Step 6: Run tests to verify they pass**

Run: `cd src-tauri && cargo test`
Expected: PASS (new tests + all existing history tests).

- [ ] **Step 7: Commit**

```bash
git add src-tauri/src/history.rs
git commit -m "feat(history): rolling start-offset and impact windows + averages"
```

---

### Task 3: Monitor measurement capture

Compute each launched app's start offset and impact score from the monitor's `sysinfo` data and return them in `RunOutcome`; persist via `record_measurements`.

**Files:**
- Create: `src-tauri/src/monitor/measure.rs` (pure helpers)
- Modify: `src-tauri/src/monitor/mod.rs` (`RunOutcome`, `run`, module decl)
- Modify: `src-tauri/src/lib.rs:102-103` (call `record_measurements`)
- Test: `src-tauri/src/monitor/measure.rs` (`#[cfg(test)]`)

**Interfaces:**
- Consumes: `BootHistory::record_measurements` (Task 2); `RunOutcome` (existing)
- Produces:
  - `monitor::measure::start_offset(start_time: u64, boot_time: u64) -> u32`
  - `monitor::measure::impact_score(cpu_ms: u64, disk_bytes: u64) -> f64`
  - `RunOutcome.start_offsets: HashMap<String, u32>`, `RunOutcome.impact_scores: HashMap<String, f64>`

- [ ] **Step 1: Write the failing tests** — create `src-tauri/src/monitor/measure.rs`:

```rust
//! Pure helpers for per-app startup measurement (kept testable; the sysinfo
//! plumbing that feeds them lives in the monitor loop).

/// Bytes of disk I/O treated as equivalent to one millisecond of CPU time when
/// combining into a single impact magnitude. Rough by design — impact is shown
/// relative to other apps, so the exact constant only sets the CPU/disk balance.
pub const DISK_BYTES_PER_MS: f64 = 1_048_576.0; // 1 MiB ≈ 1 "ms" of weight

/// Seconds after system boot that a process appeared. Both inputs are seconds
/// since the UNIX epoch (sysinfo `Process::start_time` and `System::boot_time`).
/// Clock skew that would make this negative clamps to 0.
pub fn start_offset(start_time: u64, boot_time: u64) -> u32 {
    start_time.saturating_sub(boot_time).min(u32::MAX as u64) as u32
}

/// One scalar impact magnitude from CPU milliseconds and total disk bytes.
pub fn impact_score(cpu_ms: u64, disk_bytes: u64) -> f64 {
    cpu_ms as f64 + (disk_bytes as f64 / DISK_BYTES_PER_MS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_offset_subtracts_boot_time() {
        assert_eq!(start_offset(1_000_042, 1_000_000), 42);
    }

    #[test]
    fn start_offset_clamps_negative_to_zero() {
        assert_eq!(start_offset(1_000_000, 1_000_050), 0);
    }

    #[test]
    fn impact_combines_cpu_and_disk() {
        // 50ms CPU + 1 MiB disk = 50 + 1 = 51.0
        assert_eq!(impact_score(50, 1_048_576), 51.0);
    }

    #[test]
    fn impact_zero_when_no_activity() {
        assert_eq!(impact_score(0, 0), 0.0);
    }
}
```

- [ ] **Step 2: Declare the module and run tests to verify they fail** — add to the top of `monitor/mod.rs` (with the other `pub mod` lines):

```rust
pub mod measure;
```

Run: `cd src-tauri && cargo test -p startup-loading-bar start_offset impact_`
Expected: PASS for the pure helpers (they're self-contained). If the module decl is missing they won't compile — add it first.

- [ ] **Step 3: Add fields to `RunOutcome`** — in `monitor/mod.rs`, extend the struct:

```rust
pub struct RunOutcome {
    pub launched: HashSet<String>,
    pub order: Vec<String>,
    pub elapsed_secs: u64,
    /// id -> seconds after boot the process appeared.
    pub start_offsets: std::collections::HashMap<String, u32>,
    /// id -> relative startup impact score.
    pub impact_scores: std::collections::HashMap<String, f64>,
}
```

- [ ] **Step 4: Capture measurements in `run`** — in `monitor/mod.rs::run`, capture boot time once near the top (after `let start = Instant::now();`):

```rust
    let boot_time = System::boot_time();
```

Then, replace the tail of `run` (the block from `let elapsed_secs = ...` through `RunOutcome { ... }`) with a final measurement pass:

```rust
    let elapsed_secs = start.elapsed().as_secs();

    // Final pass: for every app we saw launch, read its process's creation time
    // and accumulated CPU + disk usage to derive start offset and impact. Apps
    // whose process is elevated (path hidden) or already exited are simply
    // absent from the maps — callers render those rows without time/impact.
    let mut start_offsets = std::collections::HashMap::new();
    let mut impact_scores = std::collections::HashMap::new();
    for proc in sys.processes().values() {
        let id = match proc.exe() {
            Some(p) => match_running(expected, &p.to_string_lossy()),
            None => match_running_by_name(expected, &proc.name().to_string_lossy()),
        };
        if let Some(id) = id {
            if !launched.contains(&id) {
                continue;
            }
            start_offsets
                .entry(id.clone())
                .or_insert_with(|| measure::start_offset(proc.start_time(), boot_time));
            let du = proc.disk_usage();
            let disk = du.total_read_bytes.saturating_add(du.total_written_bytes);
            let cpu_ms = proc.accumulated_cpu_time();
            impact_scores
                .entry(id)
                .or_insert_with(|| measure::impact_score(cpu_ms, disk));
        }
    }

    sink(MonitorEvent::Ready { elapsed_secs });
    RunOutcome { launched, order, elapsed_secs, start_offsets, impact_scores }
```

Note: `accumulated_cpu_time()` and `DiskUsage::total_read_bytes`/`total_written_bytes` are sysinfo 0.32 APIs. If a method name differs on the pinned build, the compiler error will name it; the only valid substitutes are the cumulative-CPU-time accessor (ms) and the lifetime read/written byte totals — do not switch to per-refresh deltas (`written_bytes`/`read_bytes`), which would undercount.

- [ ] **Step 5: Persist from the boot thread** — in `lib.rs`, replace lines 102-103:

```rust
                history.record_boot(&ids, &outcome.order);
                history.record_measurements(&outcome.start_offsets, &outcome.impact_scores);
                let _ = history.save();
```

- [ ] **Step 6: Build and test the whole crate**

Run: `cd src-tauri && cargo test`
Expected: PASS, crate compiles.

- [ ] **Step 7: Commit**

```bash
git add src-tauri/src/monitor/measure.rs src-tauri/src/monitor/mod.rs src-tauri/src/lib.rs
git commit -m "feat(monitor): capture per-app start offset + impact, persist to history"
```

---

### Task 4: Enrich `list_startup_entries`

Attach averaged time + impact to each manager row.

**Files:**
- Modify: `src-tauri/src/startup_manager.rs` (`StartupEntry`, `list_startup_entries`)
- Test: `src-tauri/src/startup_manager.rs` (`#[cfg(test)]`)

**Interfaces:**
- Consumes: `BootHistory::load`, `EntryHistory::{avg_start_offset, avg_impact}`, `EntryHistory.start_offsets`
- Produces: `StartupEntry.avg_start_offset: Option<u32>`, `StartupEntry.recent_start_offsets: Vec<u32>`, `StartupEntry.avg_impact: Option<f64>`

- [ ] **Step 1: Write the failing test** — add a helper + test to `startup_manager.rs`. First, factor the history lookup into a pure function so it's testable without registry I/O. Add this test to the `tests` module:

```rust
    #[test]
    fn attach_history_fills_time_and_impact_by_id() {
        let mut hist = crate::history::BootHistory::default();
        let e = hist.entries.entry("id1".to_string()).or_default();
        e.start_offsets = vec![40, 36, 38];
        e.impact_scores = vec![10.0, 20.0];
        let mut row = StartupEntry {
            id: "id1".into(), detected_name: "App".into(), override_name: None,
            exe_path: r"c:\a\app.exe".into(), source_label: "Run (HKCU)".into(),
            enabled: true, toggle_class: "user".into(), hidden: false,
            avg_start_offset: None, recent_start_offsets: vec![], avg_impact: None,
        };
        attach_history(&mut row, &hist);
        assert_eq!(row.avg_start_offset, Some(38));
        assert_eq!(row.recent_start_offsets, vec![40, 36, 38]);
        assert_eq!(row.avg_impact, Some(15.0));

        // An id with no history leaves the fields empty.
        let mut row2 = StartupEntry {
            id: "missing".into(), detected_name: "X".into(), override_name: None,
            exe_path: r"c:\x.exe".into(), source_label: "Run (HKCU)".into(),
            enabled: true, toggle_class: "user".into(), hidden: false,
            avg_start_offset: Some(1), recent_start_offsets: vec![9], avg_impact: Some(1.0),
        };
        attach_history(&mut row2, &hist);
        assert_eq!(row2.avg_start_offset, None);
        assert_eq!(row2.recent_start_offsets, Vec::<u32>::new());
        assert_eq!(row2.avg_impact, None);
    }
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cd src-tauri && cargo test attach_history_fills`
Expected: FAIL — missing fields and `attach_history`.

- [ ] **Step 3: Add the fields to `StartupEntry`** — extend the struct (after `hidden`):

```rust
    /// Averaged "seconds into boot" this app appeared; None if never measured.
    pub avg_start_offset: Option<u32>,
    /// Recent raw start offsets (oldest first) for the hover tooltip.
    pub recent_start_offsets: Vec<u32>,
    /// Averaged relative impact score; None if never measured.
    pub avg_impact: Option<f64>,
```

This makes `merge_by_id`'s `StartupEntry { ... }` literal incomplete — add the three fields to that constructor (in `merge_by_id`, the `or_insert_with` closure) initialized empty:

```rust
                avg_start_offset: None,
                recent_start_offsets: Vec::new(),
                avg_impact: None,
```

- [ ] **Step 4: Implement `attach_history`** — add near `merge_by_id`:

```rust
/// Fill a row's time/impact fields from boot history (looked up by id). A row
/// with no history is cleared to empty so stale values never leak in.
pub(crate) fn attach_history(row: &mut StartupEntry, hist: &crate::history::BootHistory) {
    match hist.entries.get(&row.id) {
        Some(e) => {
            row.avg_start_offset = e.avg_start_offset();
            row.recent_start_offsets = e.start_offsets.clone();
            row.avg_impact = e.avg_impact();
        }
        None => {
            row.avg_start_offset = None;
            row.recent_start_offsets = Vec::new();
            row.avg_impact = None;
        }
    }
}
```

- [ ] **Step 5: Call it in `list_startup_entries`** — change the tail of `list_startup_entries` from `merge_by_id(raws, &cfg)` to:

```rust
    let mut rows = merge_by_id(raws, &cfg);
    let hist = crate::history::BootHistory::load();
    for row in &mut rows {
        attach_history(row, &hist);
    }
    rows
```

- [ ] **Step 6: Run tests to verify they pass**

Run: `cd src-tauri && cargo test`
Expected: PASS.

- [ ] **Step 7: Commit**

```bash
git add src-tauri/src/startup_manager.rs
git commit -m "feat(manager): attach averaged startup time + impact to rows"
```

---

### Task 5: Persisted sort preference

Add `manager_sort` to config with a setter command.

**Files:**
- Modify: `src-tauri/src/config.rs` (field + default)
- Modify: `src-tauri/src/commands.rs` (`set_manager_sort`)
- Modify: `src-tauri/src/lib.rs:37-53` (register command)
- Test: `src-tauri/src/config.rs` and `src-tauri/src/commands.rs`

**Interfaces:**
- Produces: `Config.manager_sort: String` (default `"name"`); `commands::set_manager_sort(sort: String) -> Result<(), String>`; pure `commands::norm_sort(&str) -> String`

- [ ] **Step 1: Write the failing config tests** — add to `config.rs` tests:

```rust
    #[test]
    fn manager_sort_defaults_to_name() {
        assert_eq!(Config::default().manager_sort, "name");
    }

    #[test]
    fn old_config_loads_with_manager_sort_default() {
        let back: Config = toml::from_str("theme = \"glass\"").unwrap();
        assert_eq!(back.manager_sort, "name");
    }
```

- [ ] **Step 2: Run to verify they fail**

Run: `cd src-tauri && cargo test manager_sort`
Expected: FAIL — no field `manager_sort`.

- [ ] **Step 3: Add the field** — in `config.rs`, add to the struct (after `fill_feel`):

```rust
    /// Startup Manager sort: "name" | "time" | "impact".
    pub manager_sort: String,
```

and to `Default` (after `fill_feel: "balanced".to_string(),`):

```rust
            manager_sort: "name".to_string(),
```

- [ ] **Step 4: Run config tests to verify they pass**

Run: `cd src-tauri && cargo test manager_sort`
Expected: PASS.

- [ ] **Step 5: Write the failing command test** — add to `commands.rs` tests:

```rust
    #[test]
    fn norm_sort_accepts_known_and_defaults_unknown() {
        assert_eq!(norm_sort("time"), "time");
        assert_eq!(norm_sort("impact"), "impact");
        assert_eq!(norm_sort("name"), "name");
        assert_eq!(norm_sort("bogus"), "name");
    }
```

- [ ] **Step 6: Run to verify it fails**

Run: `cd src-tauri && cargo test norm_sort`
Expected: FAIL — `norm_sort` not found.

- [ ] **Step 7: Implement the command** — add to `commands.rs` (near `set_fill_feel`):

```rust
/// Normalize a manager-sort key; unknown values fall back to "name".
pub(crate) fn norm_sort(sort: &str) -> String {
    match sort {
        "time" | "impact" | "name" => sort.to_string(),
        _ => "name".to_string(),
    }
}

/// Persist the Startup Manager's sort choice so it's restored next open.
#[tauri::command]
pub fn set_manager_sort(sort: String) -> Result<(), String> {
    let mut cfg = Config::load();
    cfg.manager_sort = norm_sort(&sort);
    cfg.save().map_err(|e| e.to_string())
}
```

- [ ] **Step 8: Register the command** — in `lib.rs`, add to the `generate_handler!` list (after `commands::set_fill_feel,`):

```rust
            commands::set_manager_sort,
```

- [ ] **Step 9: Build and test**

Run: `cd src-tauri && cargo test`
Expected: PASS.

- [ ] **Step 10: Commit**

```bash
git add src-tauri/src/config.rs src-tauri/src/commands.rs src-tauri/src/lib.rs
git commit -m "feat(manager): persist sort preference (manager_sort config)"
```

---

### Task 6: Manager icons command

Give the manager per-row icons without blocking the row list, reusing `icons_for`. The manager's entry set (which includes disabled apps) isn't in the overlay's `AppPaths`, so use a dedicated state populated by `list_startup_entries`.

**Files:**
- Modify: `src-tauri/src/commands.rs` (new `ManagerPaths` state + `get_manager_icons`)
- Modify: `src-tauri/src/startup_manager.rs` (populate the state in `list_startup_entries`)
- Modify: `src-tauri/src/lib.rs` (`.manage` + register command + state access)
- Test: `src-tauri/src/commands.rs`

**Interfaces:**
- Produces: `commands::ManagerPaths(pub Mutex<HashMap<String, String>>)`; `commands::get_manager_icons(ids: Vec<String>, paths: State<ManagerPaths>) -> HashMap<String, String>`; `commands::collect_icon_items(ids, map) -> Vec<(String, String)>`
- Consumes: `icons::icons_for`; `startup_manager::list_startup_entries` writes id→exe_path into `ManagerPaths`

- [ ] **Step 1: Write the failing test** — the icon extraction itself isn't unit-testable headlessly, so test the pure id→path join. Add to `commands.rs` tests:

```rust
    #[test]
    fn collect_icon_items_joins_ids_to_paths() {
        let mut map = HashMap::new();
        map.insert("id1".to_string(), r"c:\a\one.exe".to_string());
        map.insert("id2".to_string(), r"c:\b\two.exe".to_string());
        let items = collect_icon_items(vec!["id2".into(), "missing".into()], &map);
        // Only known ids map through; unknown ids are dropped.
        assert_eq!(items, vec![("id2".to_string(), r"c:\b\two.exe".to_string())]);
    }
```

- [ ] **Step 2: Run to verify it fails**

Run: `cd src-tauri && cargo test collect_icon_items`
Expected: FAIL — `collect_icon_items` not found.

- [ ] **Step 3: Implement state + command** — add to `commands.rs` (near `AppPaths`/`get_icons`):

```rust
/// id -> exe_path for the Startup Manager's entries (includes disabled apps,
/// which the overlay's AppPaths never sees). Populated by list_startup_entries.
#[derive(Default)]
pub struct ManagerPaths(pub Mutex<HashMap<String, String>>);

/// Pure join of requested ids against a id→path map (known ids only).
pub(crate) fn collect_icon_items(
    ids: Vec<String>,
    map: &HashMap<String, String>,
) -> Vec<(String, String)> {
    ids.into_iter()
        .filter_map(|id| map.get(&id).map(|p| (id.clone(), p.clone())))
        .collect()
}

/// Icons for manager rows by id (parallel extraction). id -> PNG data URL.
#[tauri::command]
pub fn get_manager_icons(
    ids: Vec<String>,
    paths: tauri::State<ManagerPaths>,
) -> HashMap<String, String> {
    let items = {
        let map = paths.0.lock().unwrap();
        collect_icon_items(ids, &map)
    };
    icons_for(&items)
}
```

- [ ] **Step 4: Populate the state in `list_startup_entries`** — `list_startup_entries` must take the state and fill it. Change its signature and body. Replace the function signature line:

```rust
#[tauri::command]
pub fn list_startup_entries(
    manager_paths: tauri::State<crate::commands::ManagerPaths>,
) -> Vec<StartupEntry> {
```

and just before `return rows`/the final expression, add:

```rust
    *manager_paths.0.lock().unwrap() =
        rows.iter().map(|r| (r.id.clone(), r.exe_path.clone())).collect();
```

(Place it after the `attach_history` loop, before returning `rows`.)

- [ ] **Step 5: Register state + command** — in `lib.rs`: add the state next to `.manage(commands::AppPaths::default())`:

```rust
        .manage(commands::ManagerPaths::default())
```

and add to `generate_handler!` (after `commands::get_icons,`):

```rust
            commands::get_manager_icons,
```

- [ ] **Step 6: Build and test**

Run: `cd src-tauri && cargo test`
Expected: PASS. (The `list_startup_entries` Tauri command now resolves `ManagerPaths` from managed state.)

- [ ] **Step 7: Commit**

```bash
git add src-tauri/src/commands.rs src-tauri/src/startup_manager.rs src-tauri/src/lib.rs
git commit -m "feat(manager): per-row icons via dedicated ManagerPaths state"
```

---

### Task 7: Frontend redesign

Rewrite the manager section: inline rows with icon + friendly name + time (avg, last-5 tooltip) + impact (relative bar + Low/Med/High) + eye (show-on-bar) + switch (starts-with-Windows), hover pencil rename, persisted sort chips, and an Advanced reveal for the override. Logic lives in pure, tested helpers; the DOM module consumes them.

**Files:**
- Create: `src/control/sections/startup-manager-util.ts` (pure helpers)
- Create: `src/control/sections/startup-manager-util.test.ts` (Vitest)
- Modify: `src/control/sections/startup-manager.ts` (rewrite `mount`)
- Modify: `src/control/control.css` (row styles)

**Interfaces:**
- Consumes (from backend): `list_startup_entries` rows now include `avg_start_offset: number | null`, `recent_start_offsets: number[]`, `avg_impact: number | null`; commands `get_manager_icons`, `set_manager_sort`; `get_config` returns `manager_sort`.
- Produces: `formatOffset(secs: number): string`; `type ImpactBucket = { fraction: number; label: "low" | "med" | "high" } | null`; `bucketImpacts(scores: (number | null)[]): ImpactBucket[]`; `type SortMode = "name" | "time" | "impact"`; `sortEntries<T>(entries: T[], mode: SortMode, key): T[]`.

- [ ] **Step 1: Write the failing helper tests** — create `src/control/sections/startup-manager-util.test.ts`:

```ts
import { describe, it, expect } from "vitest";
import { formatOffset, bucketImpacts, sortEntries } from "./startup-manager-util";

describe("formatOffset", () => {
  it("formats seconds as m:ss", () => {
    expect(formatOffset(38)).toBe("0:38");
    expect(formatOffset(72)).toBe("1:12");
    expect(formatOffset(5)).toBe("0:05");
  });
});

describe("bucketImpacts", () => {
  it("buckets relative to the max, thirds = low/med/high", () => {
    const out = bucketImpacts([10, 50, 90]); // max 90 -> .11/.56/1.0
    expect(out[0]).toEqual({ fraction: 10 / 90, label: "low" });
    expect(out[1]).toEqual({ fraction: 50 / 90, label: "med" });
    expect(out[2]).toEqual({ fraction: 1, label: "high" });
  });
  it("nulls stay null and don't affect the max", () => {
    const out = bucketImpacts([null, 20]);
    expect(out[0]).toBeNull();
    expect(out[1]).toEqual({ fraction: 1, label: "high" });
  });
  it("all-null or all-zero yields all null", () => {
    expect(bucketImpacts([null, null])).toEqual([null, null]);
    expect(bucketImpacts([0, 0])).toEqual([null, null]);
  });
});

describe("sortEntries", () => {
  const rows = [
    { name: "Beta", time: 50, impact: 10 },
    { name: "alpha", time: 10, impact: 90 },
    { name: "Gamma", time: null as number | null, impact: null as number | null },
  ];
  const key = (r: typeof rows[0]) => ({ name: r.name, time: r.time, impact: r.impact });

  it("name sorts case-insensitively A-Z", () => {
    expect(sortEntries(rows, "name", key).map((r) => r.name)).toEqual(["alpha", "Beta", "Gamma"]);
  });
  it("time sorts ascending, nulls last", () => {
    expect(sortEntries(rows, "time", key).map((r) => r.name)).toEqual(["alpha", "Beta", "Gamma"]);
  });
  it("impact sorts heaviest first, nulls last", () => {
    expect(sortEntries(rows, "impact", key).map((r) => r.name)).toEqual(["alpha", "Beta", "Gamma"]);
  });
});
```

- [ ] **Step 2: Run to verify they fail**

Run: `npx vitest run src/control/sections/startup-manager-util.test.ts`
Expected: FAIL — module not found.

- [ ] **Step 3: Implement the helpers** — create `src/control/sections/startup-manager-util.ts`:

```ts
export type SortMode = "name" | "time" | "impact";
export type ImpactBucket = { fraction: number; label: "low" | "med" | "high" } | null;

/** Seconds → "m:ss" (e.g. 72 → "1:12"). */
export function formatOffset(secs: number): string {
  const m = Math.floor(secs / 60);
  const s = secs % 60;
  return `${m}:${s.toString().padStart(2, "0")}`;
}

/** Bucket impact scores relative to the largest in the set. null/zero → null. */
export function bucketImpacts(scores: (number | null)[]): ImpactBucket[] {
  const max = scores.reduce((m, v) => (v != null && v > m ? v : m), 0);
  if (max <= 0) return scores.map(() => null);
  return scores.map((v) => {
    if (v == null || v <= 0) return null;
    const fraction = v / max;
    const label = fraction < 1 / 3 ? "low" : fraction < 2 / 3 ? "med" : "high";
    return { fraction, label };
  });
}

/** Sort a copy of `entries` by mode. Missing time/impact sort last. */
export function sortEntries<T>(
  entries: T[],
  mode: SortMode,
  key: (e: T) => { name: string; time: number | null; impact: number | null },
): T[] {
  const out = [...entries];
  if (mode === "name") {
    out.sort((a, b) => key(a).name.toLowerCase().localeCompare(key(b).name.toLowerCase()));
  } else if (mode === "time") {
    out.sort((a, b) => nullsLast(key(a).time, key(b).time, (x, y) => x - y));
  } else {
    out.sort((a, b) => nullsLast(key(a).impact, key(b).impact, (x, y) => y - x));
  }
  return out;
}

function nullsLast(a: number | null, b: number | null, cmp: (x: number, y: number) => number): number {
  if (a == null && b == null) return 0;
  if (a == null) return 1;
  if (b == null) return -1;
  return cmp(a, b);
}
```

- [ ] **Step 4: Run helper tests to verify they pass**

Run: `npx vitest run src/control/sections/startup-manager-util.test.ts`
Expected: PASS.

- [ ] **Step 5: Rewrite the section** — replace the entire contents of `src/control/sections/startup-manager.ts`:

```ts
import { invoke } from "@tauri-apps/api/core";
import { bucketImpacts, formatOffset, sortEntries, type SortMode } from "./startup-manager-util";

interface StartupEntry {
  id: string;
  detected_name: string;
  override_name: string | null;
  exe_path: string;
  source_label: string;
  enabled: boolean;
  toggle_class: "user" | "protected" | "admin";
  hidden: boolean;
  avg_start_offset: number | null;
  recent_start_offsets: number[];
  avg_impact: number | null;
}

const SORTS: { mode: SortMode; label: string }[] = [
  { mode: "name", label: "Name (A–Z)" },
  { mode: "time", label: "Startup time" },
  { mode: "impact", label: "Impact (heaviest first)" },
];

export function mount(panel: HTMLElement) {
  panel.innerHTML = `
    <h2>Startup Manager</h2>
    <p class="muted">Clean up what launches with Windows, and tidy what shows on your loading bar.</p>
    <div class="sm-sort" id="sm-sort"></div>
    <div id="sm-list" class="sm-list"></div>
    <div class="sm-advanced">
      <button type="button" class="sm-adv-toggle" id="sm-adv-toggle" aria-expanded="false">▸ Advanced</button>
      <div class="sm-adv-body" id="sm-adv-body" hidden>
        <label class="sm-override">
          <input type="checkbox" id="sm-allow-protected" />
          <span><b>Let me change protected apps</b><br/>
          Anti-cheat helpers (like Riot Vanguard) are locked by default. Turning these off can
          stop games launching — or get you banned. Only flip this if you know what you're doing.</span>
        </label>
      </div>
    </div>`;

  const smList = document.getElementById("sm-list")!;
  const smSort = document.getElementById("sm-sort")!;
  const smAllowProtected = document.getElementById("sm-allow-protected") as HTMLInputElement;
  smAllowProtected.checked = false; // session-only, never persisted

  const advToggle = document.getElementById("sm-adv-toggle")!;
  const advBody = document.getElementById("sm-adv-body")!;
  advToggle.addEventListener("click", () => {
    const open = advBody.hasAttribute("hidden");
    if (open) advBody.removeAttribute("hidden");
    else advBody.setAttribute("hidden", "");
    advToggle.textContent = (open ? "▾" : "▸") + " Advanced";
    advToggle.setAttribute("aria-expanded", String(open));
  });

  let sortMode: SortMode = "name";
  let entries: StartupEntry[] = [];

  function reasonFor(cls: StartupEntry["toggle_class"]): string {
    return cls === "admin" ? "needs admin" : cls === "protected" ? "protected" : "";
  }
  const nameOf = (e: StartupEntry) => e.override_name ?? e.detected_name;

  function renderSortChips() {
    smSort.innerHTML = `<span class="sm-sort-label">Sort by</span>`;
    for (const s of SORTS) {
      const chip = document.createElement("button");
      chip.type = "button";
      chip.className = "sm-chip" + (s.mode === sortMode ? " sel" : "");
      chip.textContent = s.label;
      chip.addEventListener("click", () => {
        if (sortMode === s.mode) return;
        sortMode = s.mode;
        invoke("set_manager_sort", { sort: sortMode }).catch((err) =>
          console.error("[control] set_manager_sort failed:", err),
        );
        renderSortChips();
        renderList();
      });
      smSort.appendChild(chip);
    }
  }

  function renderList() {
    const sorted = sortEntries(entries, sortMode, (e) => ({
      name: nameOf(e),
      time: e.avg_start_offset,
      impact: e.avg_impact,
    }));
    const buckets = bucketImpacts(sorted.map((e) => e.avg_impact));
    smList.innerHTML = "";
    sorted.forEach((e, i) => smList.appendChild(renderRow(e, buckets[i])));
    loadIcons();
  }

  async function loadIcons() {
    try {
      const icons = await invoke<Record<string, string>>("get_manager_icons", {
        ids: entries.map((e) => e.id),
      });
      for (const [id, url] of Object.entries(icons)) {
        const img = smList.querySelector<HTMLImageElement>(`img.sm-icon[data-id="${cssEscape(id)}"]`);
        if (img) img.src = url;
      }
    } catch (err) {
      console.error("[control] get_manager_icons failed:", err);
    }
  }

  function renderRow(e: StartupEntry, bucket: ReturnType<typeof bucketImpacts>[number]): HTMLElement {
    const row = document.createElement("div");
    row.className = "sm-row";
    if (e.hidden) row.classList.add("sm-hidden");

    const icon = document.createElement("img");
    icon.className = "sm-icon";
    icon.dataset.id = e.id;
    icon.alt = "";

    // Name + hover pencil (rename is a deliberate action).
    const nameWrap = document.createElement("div");
    nameWrap.className = "sm-namewrap";
    const nameText = document.createElement("span");
    nameText.className = "sm-name";
    nameText.textContent = nameOf(e);
    const pencil = document.createElement("button");
    pencil.type = "button";
    pencil.className = "sm-pencil";
    pencil.title = "Rename";
    pencil.textContent = "✏️";
    pencil.addEventListener("click", () => beginRename(e, nameWrap));
    nameWrap.append(nameText, pencil);

    // Startup time (avg) with last-5 tooltip.
    const time = document.createElement("span");
    time.className = "sm-time";
    if (e.avg_start_offset != null) {
      time.textContent = formatOffset(e.avg_start_offset);
      if (e.recent_start_offsets.length) {
        time.title = "Recent: " + e.recent_start_offsets.map((s) => `${s}s`).join(" · ");
      }
    }

    // Impact bar + label.
    const imp = document.createElement("span");
    imp.className = "sm-impact";
    if (bucket) {
      imp.title = "Estimated from CPU + disk activity during startup, relative to your other startup apps.";
      const bar = document.createElement("span");
      bar.className = "sm-bar";
      const fill = document.createElement("span");
      fill.className = `sm-fill ${bucket.label}`;
      fill.style.width = `${Math.round(bucket.fraction * 100)}%`;
      bar.appendChild(fill);
      const lab = document.createElement("span");
      lab.className = `sm-lab ${bucket.label}`;
      lab.textContent = bucket.label === "med" ? "MED" : bucket.label.toUpperCase();
      imp.append(bar, lab);
    }

    // Eye = show on bar (cosmetic). Works on every row.
    const eyeCell = document.createElement("div");
    eyeCell.className = "sm-cell";
    const eye = document.createElement("button");
    eye.type = "button";
    eye.className = "sm-eye" + (e.hidden ? " hidden" : "");
    eye.textContent = e.hidden ? "🚫" : "👁";
    eye.title = e.hidden ? "Hidden from the loading bar" : "Shown on the loading bar";
    eye.addEventListener("click", () => {
      invoke("set_startup_hidden", { id: e.id, hidden: !e.hidden })
        .then(reload)
        .catch((err) => console.error("[control] set_startup_hidden failed:", err));
    });
    const eyeCap = document.createElement("span");
    eyeCap.className = "sm-cap";
    eyeCap.textContent = e.hidden ? "hidden" : "on bar";
    eyeCell.append(eye, eyeCap);

    // Switch = starts with Windows (the real one).
    const swCell = document.createElement("div");
    swCell.className = "sm-cell";
    const locked = e.toggle_class === "admin" || (e.toggle_class === "protected" && !smAllowProtected.checked);
    const sw = document.createElement("button");
    sw.type = "button";
    sw.className = "sm-switch" + (e.enabled ? " on" : "") + (locked ? " lock" : "");
    sw.disabled = locked;
    sw.setAttribute("role", "switch");
    sw.setAttribute("aria-checked", String(e.enabled));
    sw.title = locked ? reasonFor(e.toggle_class) : "";
    sw.addEventListener("click", () => { if (!locked) toggleEntry(e); });
    const swCap = document.createElement("span");
    swCap.className = "sm-cap" + (locked ? " lockc" : "");
    swCap.textContent = locked ? `🔒 ${reasonFor(e.toggle_class)}` : "at startup";
    swCell.append(sw, swCap);

    row.append(icon, nameWrap, time, imp, eyeCell, swCell);
    return row;
  }

  function beginRename(e: StartupEntry, nameWrap: HTMLElement) {
    nameWrap.innerHTML = "";
    const input = document.createElement("input");
    input.className = "sm-name-input";
    input.value = nameOf(e);
    const ok = document.createElement("button");
    ok.type = "button";
    ok.className = "sm-ok";
    ok.textContent = "✓";
    const commit = () => {
      const value = input.value.trim() === e.detected_name ? "" : input.value.trim();
      invoke("set_startup_name", { id: e.id, name: value })
        .then(reload)
        .catch((err) => console.error("[control] set_startup_name failed:", err));
    };
    ok.addEventListener("click", commit);
    input.addEventListener("keydown", (ev) => {
      if (ev.key === "Enter") commit();
      if (ev.key === "Escape") reload();
    });
    nameWrap.append(input, ok);
    input.focus();
    input.select();
  }

  async function toggleEntry(e: StartupEntry) {
    const turningOff = e.enabled;
    const force = e.toggle_class === "protected";
    if (force && turningOff) {
      const okConfirm = window.confirm(
        `"${nameOf(e)}" looks like an anti-cheat entry. Disabling it may stop games launching ` +
        `and could risk a ban. Disable anyway?`,
      );
      if (!okConfirm) return;
    }
    try {
      await invoke("set_startup_enabled", { id: e.id, on: !e.enabled, force });
    } catch (err) {
      console.error("[control] set_startup_enabled failed:", err);
    }
    reload();
  }

  async function reload() {
    try {
      entries = await invoke<StartupEntry[]>("list_startup_entries");
    } catch (e) {
      console.error("[control] list_startup_entries failed:", e);
      return;
    }
    renderList();
  }

  smAllowProtected.addEventListener("change", renderList);

  // Initial load: restore the saved sort, then fetch rows.
  invoke<{ manager_sort?: string }>("get_config")
    .then((cfg) => {
      if (cfg.manager_sort === "time" || cfg.manager_sort === "impact" || cfg.manager_sort === "name") {
        sortMode = cfg.manager_sort;
      }
    })
    .catch(() => {})
    .finally(() => {
      renderSortChips();
      reload();
    });
}

/** Minimal CSS.escape fallback for attribute selectors (ids are file paths). */
function cssEscape(s: string): string {
  return (window.CSS && CSS.escape) ? CSS.escape(s) : s.replace(/["\\]/g, "\\$&");
}
```

- [ ] **Step 6: Add the row styles** — append to `src/control/control.css`:

```css
/* ---- Startup Manager v2 ---- */
.sm-sort { display: flex; align-items: center; gap: 8px; margin: 4px 0 10px; flex-wrap: wrap; }
.sm-sort-label { font-size: 12px; color: var(--muted, #8b90a0); }
.sm-chip { font-size: 12px; padding: 4px 11px; border-radius: 20px; background: #1b1d23;
  border: 1px solid #2c2f37; color: #aeb3c2; cursor: pointer; }
.sm-chip.sel { background: #26408a; border-color: #3858e0; color: #fff; }

.sm-row { display: flex; align-items: center; gap: 11px; padding: 11px 6px;
  border-bottom: 1px solid #23262e; }
.sm-row:last-child { border-bottom: 0; }
.sm-row.sm-hidden .sm-name { opacity: 0.55; }
.sm-icon { width: 34px; height: 34px; border-radius: 8px; flex: 0 0 auto; background: #23262e; }
.sm-namewrap { flex: 1 1 auto; min-width: 0; display: flex; align-items: center; gap: 7px; }
.sm-name { font-weight: 600; color: #e8eaf0; font-size: 15px; white-space: nowrap;
  overflow: hidden; text-overflow: ellipsis; }
.sm-pencil { opacity: 0; border: 0; background: transparent; cursor: pointer; font-size: 13px;
  transition: opacity 0.1s; }
.sm-row:hover .sm-pencil { opacity: 0.8; }
.sm-name-input { background: #0f1014; border: 1px solid #3858e0; border-radius: 6px; color: #fff;
  font-size: 14px; padding: 3px 7px; }
.sm-ok { width: 24px; height: 24px; border-radius: 6px; background: #3858e0; color: #fff;
  border: 0; cursor: pointer; }
.sm-time { font-size: 13px; color: #aeb3c2; font-variant-numeric: tabular-nums; flex: 0 0 auto;
  min-width: 34px; text-align: right; }
.sm-impact { display: flex; align-items: center; gap: 8px; flex: 0 0 auto; min-width: 96px; }
.sm-bar { width: 60px; height: 7px; border-radius: 4px; background: #2c2f37; overflow: hidden; }
.sm-fill { display: block; height: 100%; border-radius: 4px; }
.sm-fill.low { background: #5fd08a; } .sm-fill.med { background: #e8c84a; } .sm-fill.high { background: #f08a8a; }
.sm-lab { font-size: 11px; font-weight: 700; padding: 2px 7px; border-radius: 6px; }
.sm-lab.low { background: #14321f; color: #5fd08a; }
.sm-lab.med { background: #3a3410; color: #e8c84a; }
.sm-lab.high { background: #3d1717; color: #f08a8a; }
.sm-cell { display: flex; flex-direction: column; align-items: center; gap: 3px; flex: 0 0 auto; }
.sm-cap { font-size: 10px; letter-spacing: 0.03em; color: #7d8294; text-transform: uppercase; }
.sm-cap.lockc { color: #c08a4a; }
.sm-eye { width: 30px; height: 30px; border-radius: 8px; display: grid; place-items: center;
  font-size: 15px; background: #23262e; border: 1px solid #2c2f37; color: #cfd3df; cursor: pointer; }
.sm-eye.hidden { color: #6b7080; background: #191b20; }
.sm-switch { width: 40px; height: 23px; border-radius: 13px; background: #3a3d46; border: 0;
  position: relative; cursor: pointer; padding: 0; }
.sm-switch.on { background: #3aa76d; }
.sm-switch::after { content: ""; position: absolute; top: 2px; left: 2px; width: 19px; height: 19px;
  border-radius: 50%; background: #fff; transition: left 0.1s; }
.sm-switch.on::after { left: 19px; }
.sm-switch.lock { background: #2c2f37; cursor: not-allowed; }
.sm-switch.lock::after { background: #6b7080; }
.sm-advanced { margin-top: 14px; border-top: 1px solid #23262e; padding-top: 10px; }
.sm-adv-toggle { background: transparent; border: 0; color: #aeb3c2; font-size: 13px; cursor: pointer; }
.sm-adv-body { margin: 8px 0 0 6px; }
.sm-override { display: flex; gap: 9px; align-items: flex-start; font-size: 12.5px; color: #8b90a0; }
.sm-override b { color: #cfd3df; }
```

- [ ] **Step 7: Run the full frontend test suite to verify nothing broke**

Run: `npx vitest run`
Expected: PASS (existing suites + the new `startup-manager-util.test.ts`).

- [ ] **Step 8: Build the app to confirm the section compiles + types line up**

Run: `taskkill //F //IM "StartupLoadingBar.exe" 2>/dev/null || true` then `npm run build` (TypeScript + Vite).
Expected: build succeeds with no type errors in the manager section.

- [ ] **Step 9: Commit**

```bash
git add src/control/sections/startup-manager.ts src/control/sections/startup-manager-util.ts src/control/sections/startup-manager-util.test.ts src/control/control.css
git commit -m "feat(manager): friendly v2 UI — icons, eye/switch, rename, time, impact, sort"
```

---

## Manual verification (after Task 7)

Run the dashboard and exercise the manager hands-on (per the project's launch-for-testing habit):

```bash
taskkill //F //IM "StartupLoadingBar.exe" 2>/dev/null || true
cd src-tauri && cargo run -- --control
```

Confirm:
- Rows show icons + friendly names (no `io.wowupcf.jliddev`-style junk).
- After a real boot or two, time ("0:38") and impact (bar + Low/Med/High) appear; hovering time shows recent seconds. (Fresh installs show rows with no time/impact — still usable.)
- The **eye** toggles bar visibility (caption flips on bar/hidden); the **switch** toggles startup; they read as clearly different actions.
- Hover reveals the ✏️ pencil; rename commits and persists.
- **Advanced** reveals the reworded override; flipping it unlocks protected rows (with the existing confirm dialog); it resets to off on reopen.
- Sort chips reorder rows and the choice survives closing/reopening the dashboard.

---

## Self-Review

**Spec coverage:**
- Friendly names → Task 1. Icons → Task 6 + Task 7. Hide-jargon (drop source_label from row) → Task 7 (row markup omits it). Deliberate rename (pencil) → Task 7. Advanced override reveal + rewording → Task 7. Disambiguate the two actions (eye vs switch + captions) → Task 7. Per-app TIME (measure/persist/average/display + tooltip) → Tasks 3, 2, 4, 7. Per-app IMPACT (sample/persist/average + relative bar+label) → Tasks 3, 2, 4, 7. Config `manager_sort` default name + persisted → Task 5 + Task 7. Honest "estimate" tooltip → Task 7. Error handling (unprobeable → no chips; clamp negative; serde defaults) → Tasks 3, 2, 4, 7. All spec sections map to tasks.
- Sequencing matches the spec (names → history → monitor → enrich → config → icons → UI).

**Placeholder scan:** No TBD/TODO; every code/test step has concrete content; no "similar to Task N" references; commands and expected outputs are explicit.

**Type consistency:** `start_offsets`/`impact_scores` (`HashMap<String,u32>` / `HashMap<String,f64>`) are consistent across `RunOutcome` (Task 3), `record_measurements` (Task 2), and the `lib.rs` call (Task 3). `StartupEntry`'s `avg_start_offset: Option<u32>` / `recent_start_offsets: Vec<u32>` / `avg_impact: Option<f64>` (Task 4) match the TS `number | null` / `number[]` / `number | null` (Task 7). `set_manager_sort` arg name `sort` (Task 5) matches the `invoke("set_manager_sort", { sort })` call (Task 7). `get_manager_icons` arg `ids` (Task 6) matches the `invoke(..., { ids })` call (Task 7). `manager_sort` values `name|time|impact` are consistent in Rust `norm_sort`, config default, and the TS `SortMode`.
