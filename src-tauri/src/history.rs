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
