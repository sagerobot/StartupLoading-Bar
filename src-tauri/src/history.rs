use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const WINDOW: usize = 5;
/// Startups needed before "usual" means anything.
const MIN_READY_SAMPLES: usize = 3;

/// Append to a rolling window of the last `WINDOW` values.
fn push_capped<T>(buf: &mut Vec<T>, v: T) {
    buf.push(v);
    if buf.len() > WINDOW {
        buf.drain(0..buf.len() - WINDOW);
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct EntryHistory {
    /// Rolling window of recent boots (oldest first): did this entry launch?
    pub recent: Vec<bool>,
    pub last_present_boot: u64,
    /// Rolling window of this entry's launch RANK (0-based position in the
    /// boot's launch order), for boots in which it launched. Used to predict
    /// startup order so the bar starts apps near their eventual positions.
    #[serde(default)]
    pub launch_ranks: Vec<u32>,
    /// Rolling window of "seconds after sign-in" this entry's process appeared.
    #[serde(default)]
    pub start_offsets: Vec<u32>,
    /// Rolling window of this entry's relative startup impact score.
    #[serde(default)]
    pub impact_scores: Vec<f64>,
}

impl EntryHistory {
    /// Mean seconds after sign-in over the window, rounded; None if no samples.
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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BootHistory {
    pub boot_counter: u64,
    pub entries: HashMap<String, EntryHistory>,
    /// Rolling window of how long the bar took to reach Ready, in seconds.
    #[serde(default)]
    pub ready_secs: Vec<u32>,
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
        let mut history: Self = match std::fs::read_to_string(path) {
            Ok(s) => serde_json::from_str(&s).unwrap_or_default(),
            Err(_) => Self::default(),
        };
        // Ids saved by an older version may include a versioned folder.
        history.entries = history
            .entries
            .into_iter()
            .map(|(id, e)| (crate::detector::naming::stable_id(&id), e))
            .collect();
        history
    }

    /// Record how long this startup took to reach Ready.
    pub fn record_ready(&mut self, secs: u32) {
        push_capped(&mut self.ready_secs, secs);
    }

    /// Median time to Ready over recent startups; None until a few are recorded.
    pub fn usual_ready_secs(&self) -> Option<u32> {
        if self.ready_secs.len() < MIN_READY_SAMPLES {
            return None;
        }
        let mut sorted = self.ready_secs.clone();
        sorted.sort_unstable();
        Some(sorted[sorted.len() / 2])
    }

    pub fn save(&self) -> std::io::Result<()> {
        self.save_to(&Self::history_path())
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        let s = serde_json::to_string_pretty(self).expect("history serializes");
        crate::config::write_atomic(path, &s)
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
    /// `order` is the launched ids in first-seen sequence; an app's rank is its
    /// index in `order`.
    pub fn record_boot(&mut self, candidate_ids: &[String], order: &[String]) {
        self.boot_counter += 1;
        let rank_of: HashMap<&String, u32> =
            order.iter().enumerate().map(|(i, id)| (id, i as u32)).collect();
        let present: HashSet<&String> = candidate_ids.iter().collect();
        for id in candidate_ids {
            let e = self.entries.entry(id.clone()).or_default();
            push_capped(&mut e.recent, rank_of.contains_key(id));
            if let Some(&r) = rank_of.get(id) {
                push_capped(&mut e.launch_ranks, r);
            }
            e.last_present_boot = self.boot_counter;
        }
        // Prune entries no longer among the candidates (uninstalled/filtered).
        self.entries.retain(|id, _| present.contains(id));
    }

    /// Append this boot's per-app measurements (seconds after sign-in and impact
    /// score) to each present id's rolling window, trimming to `WINDOW`. Only
    /// ids appearing in the maps are touched (mirrors `launch_ranks`: samples,
    /// not boots). Call after `record_boot`.
    pub fn record_measurements(
        &mut self,
        start_offsets: &HashMap<String, u32>,
        impact_scores: &HashMap<String, f64>,
    ) {
        for (id, &off) in start_offsets {
            push_capped(&mut self.entries.entry(id.clone()).or_default().start_offsets, off);
        }
        for (id, &imp) in impact_scores {
            push_capped(&mut self.entries.entry(id.clone()).or_default().impact_scores, imp);
        }
    }

    /// Candidate ids sorted by predicted launch order: apps with launch-rank
    /// history come first (by ascending average rank), then apps with no history
    /// in their input order. Ties keep input order (stable).
    pub fn predicted_order(&self, candidate_ids: &[String]) -> Vec<String> {
        let mut with_history: Vec<(f64, usize, String)> = Vec::new();
        let mut without: Vec<String> = Vec::new();
        for (i, id) in candidate_ids.iter().enumerate() {
            match self.entries.get(id) {
                Some(e) if !e.launch_ranks.is_empty() => {
                    let sum: u32 = e.launch_ranks.iter().sum();
                    let avg = sum as f64 / e.launch_ranks.len() as f64;
                    with_history.push((avg, i, id.clone()));
                }
                _ => without.push(id.clone()),
            }
        }
        with_history.sort_by(|a, b| {
            a.0.partial_cmp(&b.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.1.cmp(&b.1))
        });
        let mut out: Vec<String> = with_history.into_iter().map(|(_, _, id)| id).collect();
        out.extend(without);
        out
    }
}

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
        h.record_boot(&ids(&["a", "b"]), &ids(&["a"])); // a launched, b didn't
        let c = h.classify(&ids(&["a", "b"]));
        assert!(c.confirmed.contains("a"));
        assert!(c.provisional.contains("b")); // b present but never launched -> not confirmed
    }

    #[test]
    fn confirmed_if_two_of_last_five() {
        let mut h = BootHistory::default();
        // a launches in boots 1 and 3 only
        h.record_boot(&ids(&["a"]), &ids(&["a"]));
        h.record_boot(&ids(&["a"]), &ids(&[]));
        h.record_boot(&ids(&["a"]), &ids(&["a"]));
        h.record_boot(&ids(&["a"]), &ids(&[]));
        let c = h.classify(&ids(&["a"]));
        assert!(c.confirmed.contains("a")); // 2 of last <=5
    }

    #[test]
    fn record_boot_prunes_absent_entries_and_caps_window() {
        let mut h = BootHistory::default();
        for _ in 0..7 { h.record_boot(&ids(&["a"]), &ids(&["a"])); }
        assert!(h.entries["a"].recent.len() <= 5); // window capped
        h.record_boot(&ids(&["b"]), &ids(&["b"])); // "a" no longer a candidate
        assert!(!h.entries.contains_key("a"), "a should be pruned");
        assert!(h.entries.contains_key("b"));
    }

    #[test]
    fn save_load_round_trip() {
        let dir = std::env::temp_dir().join(format!("slb_hist_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("history.json");
        let mut h = BootHistory::default();
        h.record_boot(&ids(&["a"]), &ids(&["a"]));
        h.save_to(&path).unwrap();
        let back = BootHistory::load_from(&path);
        assert_eq!(back.boot_counter, h.boot_counter);
        assert!(back.entries.contains_key("a"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn usual_ready_time_needs_samples_and_shrugs_off_one_slow_startup() {
        let mut h = BootHistory::default();
        h.record_ready(40);
        h.record_ready(150); // Windows Update day
        assert_eq!(h.usual_ready_secs(), None);
        h.record_ready(44);
        assert_eq!(h.usual_ready_secs(), Some(44));
        for _ in 0..5 { h.record_ready(20); }
        assert_eq!(h.usual_ready_secs(), Some(20));
    }

    #[test]
    fn record_boot_stores_launch_rank() {
        let mut h = BootHistory::default();
        // order [c, a]: c rank 0, a rank 1, b never launched
        h.record_boot(&ids(&["a", "b", "c"]), &ids(&["c", "a"]));
        assert_eq!(h.entries["c"].launch_ranks, vec![0]);
        assert_eq!(h.entries["a"].launch_ranks, vec![1]);
        assert!(h.entries["b"].launch_ranks.is_empty());
    }

    #[test]
    fn launch_ranks_window_caps_at_five() {
        let mut h = BootHistory::default();
        for _ in 0..7 {
            h.record_boot(&ids(&["a"]), &ids(&["a"]));
        }
        assert!(h.entries["a"].launch_ranks.len() <= 5);
    }

    #[test]
    fn predicted_order_sorts_by_average_launch_rank() {
        let mut h = BootHistory::default();
        h.record_boot(&ids(&["a", "b"]), &ids(&["b", "a"])); // b rank0, a rank1
        assert_eq!(h.predicted_order(&ids(&["a", "b"])), ids(&["b", "a"]));
    }

    #[test]
    fn predicted_order_puts_no_history_apps_last_in_input_order() {
        let mut h = BootHistory::default();
        h.record_boot(&ids(&["a", "b"]), &ids(&["a"])); // only a launched
        // a has history -> first; b has none -> after, keeping input order
        assert_eq!(h.predicted_order(&ids(&["b", "a"])), ids(&["a", "b"]));
    }

    #[test]
    fn load_missing_is_default() {
        let p = std::env::temp_dir().join("slb_nope_history_does_not_exist.json");
        let _ = std::fs::remove_file(&p);
        let h = BootHistory::load_from(&p);
        assert_eq!(h.boot_counter, 0);
        assert!(h.entries.is_empty());
    }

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
}
