use std::collections::HashSet;

use crate::detector::types::ExpectedApp;

/// Keep only displayable apps (target resolves to a `.exe`) and remove
/// duplicate ids, preserving first-seen order.
pub fn dedup_and_filter(apps: Vec<ExpectedApp>) -> Vec<ExpectedApp> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<ExpectedApp> = Vec::new();
    for app in apps {
        if !is_displayable(&app) {
            continue;
        }
        if seen.insert(app.id.clone()) {
            out.push(app);
        }
    }
    out
}

/// Phase 1A heuristic: show entries whose target is a `.exe`.
pub fn is_displayable(app: &ExpectedApp) -> bool {
    app.exe_path.to_lowercase().trim_end().ends_with(".exe")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detector::types::{ExpectedApp, StartupSource};

    fn app(id: &str, exe: &str) -> ExpectedApp {
        ExpectedApp {
            id: id.to_string(),
            name: "n".to_string(),
            exe_path: exe.to_string(),
            source: StartupSource::StartupFolder { common: false },
        }
    }

    #[test]
    fn dedup_keeps_first_of_duplicate_ids() {
        let input = vec![
            app(r"c:\a\foo.exe", r"C:\a\foo.exe"),
            app(r"c:\a\foo.exe", r"C:\a\foo.exe"),
            app(r"c:\b\bar.exe", r"C:\b\bar.exe"),
        ];
        let out = dedup_and_filter(input);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].id, r"c:\a\foo.exe");
        assert_eq!(out[1].id, r"c:\b\bar.exe");
    }

    #[test]
    fn filter_drops_non_exe_targets() {
        let input = vec![
            app(r"c:\a\foo.exe", r"C:\a\foo.exe"),
            app(r"c:\a\note.txt", r"C:\a\note.txt"),
            app("", ""),
        ];
        let out = dedup_and_filter(input);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].id, r"c:\a\foo.exe");
    }
}
