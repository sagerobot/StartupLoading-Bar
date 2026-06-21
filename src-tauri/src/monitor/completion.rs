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
