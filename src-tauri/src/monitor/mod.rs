pub mod completion;
pub mod events;
pub mod matching;
pub mod settle;

pub use events::MonitorEvent;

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
    /// Safety cap: emit `Ready` (and stop) after this long even if the system
    /// never formally settles, so the overlay always eventually dismisses
    /// (e.g. a perpetually busy machine where CPU never drops below threshold).
    pub max_wait: Duration,
}

impl Default for MonitorConfig {
    fn default() -> Self {
        Self {
            interval: Duration::from_millis(500),
            settle: SettleConfig::default(),
            max_wait: Duration::from_secs(120),
        }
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

    // `new_all` + an explicit `refresh_all` establishes the first CPU/disk
    // baseline; the in-loop refresh after the sleep is the second measurement,
    // which satisfies sysinfo's "call CPU refresh at least twice with a gap"
    // requirement, so the first in-loop sample is already accurate.
    let mut sys = System::new_all();
    sys.refresh_all();

    // Reconcile: anything already running counts as launched.
    detect_launched(&sys, expected, &mut launched, &mut sink);
    sink(MonitorEvent::Progress { done: launched.len(), total });

    // Runs until the system settles OR `max_wait` elapses (safety cap), so the
    // overlay always eventually dismisses even if the machine never goes idle.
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

        let settled = detector.observe(cpu, disk_bps);
        let timed_out = start.elapsed() >= cfg.max_wait;
        if settled || timed_out {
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
        // deltas since last refresh; saturating to avoid any theoretical overflow
        bytes = bytes.saturating_add(u.read_bytes.saturating_add(u.written_bytes));
    }
    let secs = interval.as_secs_f64().max(0.001);
    (bytes as f64 / secs) as u64
}
