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
