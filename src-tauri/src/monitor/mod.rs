pub mod completion;
pub mod events;
pub mod matching;
pub mod measure;

pub use events::MonitorEvent;

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use sysinfo::{ProcessesToUpdate, System};

use crate::detector::types::ExpectedApp;
use crate::monitor::completion::CompletionTracker;
use crate::monitor::matching::{match_running, match_running_by_name};

/// Poll interval once the bar is gone and we only watch for late launches.
const TAIL_INTERVAL: Duration = Duration::from_secs(2);

pub struct MonitorConfig {
    pub interval: Duration,
    /// Ticks of no new launch before the quiet-period fallback fires.
    pub quiet_ticks: u32,
    /// Absolute tick cap (last-resort backstop) so the overlay always dismisses.
    pub backstop_ticks: u32,
    /// Typical time to Ready, passed through to the Ready event.
    pub usual_secs: Option<u32>,
    /// After Ready, keep watching for late apps until the backstop so history
    /// learns to wait for them. Only useful if the outcome will be recorded.
    pub watch_late: bool,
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
        Self {
            interval: Duration::from_millis(500),
            quiet_ticks: 40,
            backstop_ticks: 300,
            usual_secs: None,
            watch_late: false,
        }
    }
}

/// What actually launched this run (for boot-history recording).
pub struct RunOutcome {
    /// Launched ids in the order they appeared.
    pub order: Vec<String>,
    pub elapsed_secs: u64,
    /// id -> seconds after sign-in the app's first process appeared.
    pub start_offsets: HashMap<String, u32>,
    /// id -> relative startup impact score.
    pub impact_scores: HashMap<String, f64>,
}

/// What has been observed so far, updated once per process scan.
struct Watch<'a> {
    expected: &'a [ExpectedApp],
    logon_time: u64,
    launched: HashSet<String>,
    order: Vec<String>,
    start_offsets: HashMap<String, u32>,
    /// Integrated CPU time per app: each scan adds cpu_usage% over the time since
    /// the previous scan, across all of the app's processes.
    cpu_ms: HashMap<String, f64>,
    last_scan: Instant,
}

impl Watch<'_> {
    /// Fold one process scan in; returns the ids seen for the first time, oldest
    /// process first.
    fn scan(&mut self, sys: &System) -> Vec<String> {
        let dt_ms = self.last_scan.elapsed().as_secs_f64() * 1000.0;
        self.last_scan = Instant::now();
        let mut newly: Vec<(u64, String)> = Vec::new();
        for proc in sys.processes().values() {
            let Some(id) = match_process(self.expected, proc) else { continue };
            let started = proc.start_time();
            let offset = measure::start_offset(started, self.logon_time);
            self.start_offsets
                .entry(id.clone())
                .and_modify(|o| *o = (*o).min(offset))
                .or_insert(offset);
            *self.cpu_ms.entry(id.clone()).or_insert(0.0) +=
                proc.cpu_usage() as f64 * dt_ms / 100.0;
            if self.launched.insert(id.clone()) {
                newly.push((started, id));
            }
        }
        newly.sort();
        let newly: Vec<String> = newly.into_iter().map(|(_, id)| id).collect();
        self.order.extend(newly.iter().cloned());
        newly
    }
}

/// Prefer matching on the full exe path. Elevated processes hide their path from
/// a non-elevated app (exe() is None), so fall back to matching by process name —
/// otherwise elevated autostarts (e.g. Fan Control, which runs at
/// RunLevel=Highest) would never register as launched.
fn match_process(expected: &[ExpectedApp], proc: &sysinfo::Process) -> Option<String> {
    match proc.exe() {
        Some(p) => match_running(expected, &p.to_string_lossy()),
        None => match_running_by_name(expected, &proc.name().to_string_lossy()),
    }
}

/// Watch processes until startup is "done" per the completion policy, invoking
/// `sink` for each event. Blocking; intended for a dedicated thread. With
/// `watch_late` it returns only at the backstop, well after emitting Ready.
pub fn run<F: FnMut(MonitorEvent)>(
    expected: &[ExpectedApp],
    confirmed: HashSet<String>,
    cfg: MonitorConfig,
    mut sink: F,
) -> RunOutcome {
    let start = Instant::now();
    let total = expected.len();
    let mut tracker = CompletionTracker::new(confirmed, cfg.quiet_ticks, cfg.backstop_ticks);
    let mut watch = Watch {
        expected,
        logon_time: measure::session_logon_time().unwrap_or_else(System::boot_time),
        launched: HashSet::new(),
        order: Vec::new(),
        start_offsets: HashMap::new(),
        cpu_ms: HashMap::new(),
        last_scan: start,
    };
    let mut sys = System::new();

    // With nothing to wait for there is no launch to end the wait either.
    if !expected.is_empty() {
        // The first scan reconciles apps that are already running.
        loop {
            sys.refresh_processes(ProcessesToUpdate::All, true);
            let newly = watch.scan(&sys);
            for id in &newly {
                sink(MonitorEvent::AppLaunched { id: id.clone() });
            }
            if !newly.is_empty() {
                sink(MonitorEvent::Progress { done: watch.launched.len(), total });
            }
            if tracker.update(&newly) {
                break;
            }
            std::thread::sleep(cfg.interval);
        }
    }

    let elapsed_secs = start.elapsed().as_secs();
    sink(MonitorEvent::Ready { elapsed_secs, usual_secs: cfg.usual_secs });

    // An app that starts just after Ready still launched this boot. Without this
    // it would be recorded as a no-show, drop out of the confirmed set, and make
    // the next Ready come even earlier.
    if cfg.watch_late {
        let backstop = cfg.interval * cfg.backstop_ticks;
        while start.elapsed() < backstop && watch.launched.len() < total {
            std::thread::sleep(TAIL_INTERVAL);
            sys.refresh_processes(ProcessesToUpdate::All, true);
            watch.scan(&sys);
        }
    }

    // Disk totals are cumulative per process, so read them once at the end. Apps
    // that already exited contribute only the CPU time we saw.
    let mut disk_bytes: HashMap<String, u64> = HashMap::new();
    for proc in sys.processes().values() {
        if let Some(id) = match_process(expected, proc) {
            let du = proc.disk_usage();
            let total = disk_bytes.entry(id).or_insert(0);
            *total = total
                .saturating_add(du.total_read_bytes)
                .saturating_add(du.total_written_bytes);
        }
    }
    let impact_scores = watch
        .cpu_ms
        .iter()
        .map(|(id, cpu)| {
            let disk = disk_bytes.get(id).copied().unwrap_or(0);
            (id.clone(), measure::impact_score(cpu.round() as u64, disk))
        })
        .collect();

    RunOutcome {
        order: watch.order,
        elapsed_secs,
        start_offsets: watch.start_offsets,
        impact_scores,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detector::types::StartupSource;

    fn app(exe: &str) -> ExpectedApp {
        ExpectedApp {
            id: crate::detector::naming::stable_id(exe),
            name: "n".into(),
            exe_path: exe.into(),
            source: StartupSource::ScheduledTaskLogon,
        }
    }

    #[test]
    fn no_startup_apps_is_ready_at_once() {
        // Default config: the only other way out is the 150-second backstop.
        let start = Instant::now();
        let mut events = Vec::new();
        run(&[], HashSet::new(), MonitorConfig::default(), |e| events.push(e));
        assert!(matches!(events[..], [MonitorEvent::Ready { .. }]));
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn an_app_that_starts_after_ready_is_still_recorded() {
        // This test process is the "confirmed" app; the late one is a ping we
        // start from the Ready event.
        let me = std::env::current_exe().unwrap().to_string_lossy().into_owned();
        let late = app(r"C:\Windows\System32\ping.exe");
        let expected = [app(&me), late.clone()];
        let cfg = MonitorConfig {
            interval: Duration::from_millis(100),
            backstop_ticks: 60,
            watch_late: true,
            ..MonitorConfig::default()
        };
        let mut child = None;
        let outcome = run(&expected, HashSet::from([expected[0].id.clone()]), cfg, |e| {
            if let MonitorEvent::Ready { .. } = e {
                child = std::process::Command::new(&late.exe_path)
                    .args(["-n", "8", "127.0.0.1"])
                    .stdout(std::process::Stdio::null())
                    .spawn()
                    .ok();
            }
        });
        let _ = child.expect("Ready fired").kill();
        assert_eq!(outcome.order, vec![expected[0].id.clone(), late.id]);
    }
}
