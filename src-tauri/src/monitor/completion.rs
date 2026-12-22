use std::collections::HashSet;

/// Share of confirmed apps that must be up before the quiet-period fallback may
/// fire. Below this we treat the boot as still mid-wave and keep waiting (the
/// early-launch case: launching FIRST means a long gap before the app storm, and
/// the quiet timer would otherwise dismiss the overlay with almost nothing up).
const QUIET_CONFIRMED_FRACTION: f64 = 0.8;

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
        // 2. Quiet-period: launch wave ended. Require at least one launch so we
        //    don't fire before the wave starts, AND that we're not still clearly
        //    mid-wave (most confirmed apps still pending) — otherwise launching
        //    FIRST lets the quiet timer expire during the pre-storm gap and
        //    dismisses the overlay with almost nothing up.
        if !self.launched.is_empty()
            && self.ticks_since_new >= self.quiet_ticks
            && self.confirmed_wave_satisfied()
        {
            return true;
        }
        // 3. Backstop: never hang.
        self.total_ticks >= self.backstop_ticks
    }

    /// True when we're not still waiting on the confirmed launch wave: either
    /// there is no learned history (confirmed empty), at least
    /// `QUIET_CONFIRMED_FRACTION` of the confirmed apps have launched, or only
    /// one of three or more is missing (80% of 3 or 4 apps is all of them, so a
    /// single broken app would otherwise hold the bar until the backstop).
    fn confirmed_wave_satisfied(&self) -> bool {
        if self.confirmed.is_empty() {
            return true;
        }
        let launched_confirmed = self.confirmed.intersection(&self.launched).count();
        let total = self.confirmed.len();
        launched_confirmed as f64 >= total as f64 * QUIET_CONFIRMED_FRACTION
            || (total >= 3 && launched_confirmed + 1 >= total)
    }
}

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
    fn early_launch_does_not_dismiss_during_pre_storm_gap() {
        // The early-launch bug: the overlay starts FIRST, sees a couple of fast
        // early-starters, then the quiet timer expires during the long gap
        // before the heavy app storm -> it dismissed with almost nothing up.
        // It must keep waiting while most confirmed apps are still pending.
        let confirmed = set(&["a", "b", "c", "d", "e"]); // 5 reliable apps
        let mut t = CompletionTracker::new(confirmed, 40, 1_000);
        t.update(&ids(&["a"])); // one fast early-starter (20% of confirmed)
        for _ in 0..200 {
            assert!(!t.update(&[]), "must not dismiss while confirmed apps pending");
        }
        // The rest of the storm finally arrives.
        t.update(&ids(&["b", "c", "d"]));
        assert!(t.update(&ids(&["e"])), "all confirmed up -> done");
    }

    #[test]
    fn quiet_dismisses_once_most_confirmed_are_up_even_if_one_lags() {
        // A clear majority (>=80%) of confirmed apps are up and the wave goes
        // quiet: dismiss rather than hang for a single laggard.
        let mut t = CompletionTracker::new(set(&["a", "b", "c", "d", "e"]), 3, 1_000);
        t.update(&ids(&["a", "b", "c", "d"])); // 4/5 = 80%
        assert!(!t.update(&[])); // quiet 1
        assert!(!t.update(&[])); // quiet 2
        assert!(t.update(&[])); // quiet 3 -> done despite "e" missing
    }

    #[test]
    fn one_broken_app_does_not_hold_a_short_startup_list() {
        // 2 of 3 is under 80%, but only one app is missing.
        let mut t = CompletionTracker::new(set(&["a", "b", "c"]), 3, 1_000);
        t.update(&ids(&["a", "b"]));
        assert!(!t.update(&[]));
        assert!(!t.update(&[]));
        assert!(t.update(&[]));
    }

    #[test]
    fn a_minority_of_confirmed_up_waits_for_the_backstop() {
        // Only a small share of confirmed launched and the rest never do. We
        // must NOT dismiss early via the quiet timer (that was the bug); the
        // backstop is the safety net.
        let mut t = CompletionTracker::new(set(&["a", "b", "c", "d", "e"]), 3, 6);
        t.update(&ids(&["a"])); // total=1, 1/5 = 20% (< threshold)
        assert!(!t.update(&[])); // total=2
        assert!(!t.update(&[])); // total=3
        assert!(!t.update(&[])); // total=4: quiet elapsed but suppressed (mid-wave)
        assert!(!t.update(&[])); // total=5
        assert!(t.update(&[])); // total=6 -> backstop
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
    fn cold_start_quiet_window_waits_out_a_gap_before_a_late_app() {
        // Mirrors a real cold boot (no learned history): an early app launches,
        // then a long gap, then a late app. A short quiet window would declare
        // "done" during the gap and drop the late app; a ~20s window (40 ticks)
        // must wait it out. The late launch resets the quiet counter.
        let mut t = CompletionTracker::new(set(&[]), 40, 180);
        t.update(&ids(&["early"])); // first provisional launch
        for _ in 0..39 {
            assert!(!t.update(&[]), "must not fire during a sub-quiet gap");
        }
        assert!(!t.update(&ids(&["late"])), "late launch resets the counter");
        for _ in 0..39 {
            assert!(!t.update(&[]), "must not fire during the second gap");
        }
        assert!(t.update(&[]), "fires once the wave is truly quiet");
    }

    #[test]
    fn backstop_fires_eventually() {
        let mut t = CompletionTracker::new(set(&["a"]), 100, 3);
        assert!(!t.update(&[]));                  // tick 1
        assert!(!t.update(&[]));                  // tick 2
        assert!(t.update(&[]));                   // tick 3 -> backstop
    }
}
