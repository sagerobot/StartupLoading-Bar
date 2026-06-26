pub mod completion;
pub mod events;
pub mod matching;
pub mod measure;

pub use events::MonitorEvent;

use std::collections::HashSet;
use std::time::{Duration, Instant};

use sysinfo::System;

use crate::detector::types::ExpectedApp;
use crate::monitor::completion::CompletionTracker;
use crate::monitor::matching::{match_running, match_running_by_name};

pub struct MonitorConfig {
    pub interval: Duration,
    /// Ticks of no new launch before the quiet-period fallback fires.
    pub quiet_ticks: u32,
    /// Absolute tick cap (last-resort backstop) so the overlay always dismisses.
    pub backstop_ticks: u32,
}

impl Default for MonitorConfig {
    fn default() -> Self {
        // 500ms ticks. The quiet-period and backstop are FALLBACKS; once boot
        // history is learned, instant-done fires accurately the moment all
        // confirmed apps are up. The quiet timer is suppressed while the
        // confirmed wave is still mostly pending (see CompletionTracker), so it
        // can't dismiss during the pre-storm gap. Because we now launch FIRST
        // (at logon, ahead of the desktop), the wave trails much further behind,
        // so the backstop must be generous — instant-done ends a normal boot far
        // sooner; the backstop only matters when a confirmed app never launches,
        // where erring long is better than cutting off a slow-but-legit boot.
        // Quiet ~20s (40), backstop ~150s (300).
        Self { interval: Duration::from_millis(500), quiet_ticks: 40, backstop_ticks: 300 }
    }
}

/// What actually launched this run (for boot-history recording).
pub struct RunOutcome {
    pub launched: HashSet<String>,
    pub order: Vec<String>,
    pub elapsed_secs: u64,
    /// id -> seconds after boot the process appeared.
    pub start_offsets: std::collections::HashMap<String, u32>,
    /// id -> relative startup impact score.
    pub impact_scores: std::collections::HashMap<String, f64>,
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
    let mut order: Vec<String> = Vec::new();
    let mut tracker = CompletionTracker::new(confirmed, cfg.quiet_ticks, cfg.backstop_ticks);

    let mut sys = System::new_all();
    sys.refresh_all();

    // CPU ms accumulator: each tick contributes cpu_usage% × interval_ms / 100
    // to each already-launched process's running total, yielding integrated CPU
    // time rather than a snapshot or wall-clock proxy.
    let mut cpu_ms_acc: std::collections::HashMap<String, f64> = std::collections::HashMap::new();
    let interval_ms = cfg.interval.as_millis() as f64;

    // Reconcile already-running processes as the first tick's launches.
    let mut first = detect_launched(&sys, expected, &mut launched, &mut order, &mut sink);
    // Accumulate after detect so the tick only counts for recognized processes.
    accumulate_cpu(&sys, expected, &launched, interval_ms, &mut cpu_ms_acc);
    sink(MonitorEvent::Progress { done: launched.len(), total });

    loop {
        if tracker.update(&std::mem::take(&mut first)) {
            break;
        }
        std::thread::sleep(cfg.interval);
        sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);

        let newly = detect_launched(&sys, expected, &mut launched, &mut order, &mut sink);
        // Accumulate after detect so newly-recognized processes start counting
        // from the tick they are first seen.
        accumulate_cpu(&sys, expected, &launched, interval_ms, &mut cpu_ms_acc);
        if !newly.is_empty() {
            sink(MonitorEvent::Progress { done: launched.len(), total });
        }
        if tracker.update(&newly) {
            break;
        }
    }

    let elapsed_secs = start.elapsed().as_secs();

    // Final pass: for every app we saw launch, read its process's creation time
    // and accumulated CPU + disk usage to derive start offset and impact. Apps
    // whose process is elevated (path hidden) or already exited are simply
    // absent from the maps — callers render those rows without time/impact.
    let mut start_offsets = std::collections::HashMap::new();
    let mut impact_scores = std::collections::HashMap::new();
    let boot_time = System::boot_time();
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
            // CPU ms = Σ (cpu_usage% × tick_interval_ms / 100) accumulated
            // across every monitor tick while the process was running. This
            // integrates the per-refresh percentage into real CPU time consumed,
            // giving a meaningful load signal rather than a wall-clock proxy.
            let cpu_ms = cpu_ms_acc.get(&id).copied().unwrap_or(0.0).round() as u64;
            impact_scores
                .entry(id)
                .or_insert_with(|| measure::impact_score(cpu_ms, disk));
        }
    }

    sink(MonitorEvent::Ready { elapsed_secs });
    RunOutcome { launched, order, elapsed_secs, start_offsets, impact_scores }
}

/// Add this tick's CPU contribution (cpu_usage% over interval_ms → CPU ms) to
/// each matched, already-launched process's running total.
fn accumulate_cpu(
    sys: &System,
    expected: &[ExpectedApp],
    launched: &HashSet<String>,
    interval_ms: f64,
    acc: &mut std::collections::HashMap<String, f64>,
) {
    for proc in sys.processes().values() {
        let id = match proc.exe() {
            Some(p) => match_running(expected, &p.to_string_lossy()),
            None => match_running_by_name(expected, &proc.name().to_string_lossy()),
        };
        if let Some(id) = id {
            if launched.contains(&id) {
                *acc.entry(id).or_insert(0.0) += proc.cpu_usage() as f64 * interval_ms / 100.0;
            }
        }
    }
}

/// Returns the ids newly observed as launched this scan (and emits AppLaunched).
fn detect_launched<F: FnMut(MonitorEvent)>(
    sys: &System,
    expected: &[ExpectedApp],
    launched: &mut HashSet<String>,
    order: &mut Vec<String>,
    sink: &mut F,
) -> Vec<String> {
    let mut newly = Vec::new();
    for proc in sys.processes().values() {
        // Prefer matching on the full exe path. Elevated processes hide their
        // path from a non-elevated app (exe() is None), so fall back to matching
        // by process name — otherwise elevated autostarts (e.g. Fan Control,
        // which runs at RunLevel=Highest) would never register as launched.
        let id = match proc.exe() {
            Some(p) => match_running(expected, &p.to_string_lossy()),
            None => match_running_by_name(expected, &proc.name().to_string_lossy()),
        };
        if let Some(id) = id {
            if launched.insert(id.clone()) {
                sink(MonitorEvent::AppLaunched { id: id.clone() });
                newly.push(id.clone());
                order.push(id);
            }
        }
    }
    newly
}
