pub mod completion;
pub mod events;
pub mod matching;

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

    // Reconcile already-running processes as the first tick's launches.
    let mut first = detect_launched(&sys, expected, &mut launched, &mut order, &mut sink);
    sink(MonitorEvent::Progress { done: launched.len(), total });

    loop {
        if tracker.update(&std::mem::take(&mut first)) {
            break;
        }
        std::thread::sleep(cfg.interval);
        sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);

        let newly = detect_launched(&sys, expected, &mut launched, &mut order, &mut sink);
        if !newly.is_empty() {
            sink(MonitorEvent::Progress { done: launched.len(), total });
        }
        if tracker.update(&newly) {
            break;
        }
    }

    let elapsed_secs = start.elapsed().as_secs();
    sink(MonitorEvent::Ready { elapsed_secs });
    RunOutcome { launched, order, elapsed_secs }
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
