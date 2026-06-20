use std::path::Path;

/// True if `path` is inside directory `dir` (case-insensitive, boundary-safe).
pub fn is_under_dir(path: &str, dir: &str) -> bool {
    let p = path.trim().to_lowercase().replace('/', "\\");
    let mut d = dir.trim().to_lowercase().replace('/', "\\");
    if !d.ends_with('\\') {
        d.push('\\');
    }
    p.starts_with(&d)
}

/// Conservative denylist of obvious background-helper exe names. Kept small to
/// avoid hiding real apps; precise curation is the Phase 2 toggle list.
pub fn is_denylisted_name(file_name: &str) -> bool {
    let n = file_name.to_lowercase();
    const NEEDLES: &[&str] = &["update", "crashhandler", "crashpad", "elevation_service"];
    NEEDLES.iter().any(|needle| n.contains(needle))
}

/// Denylist by the entry's display (registry value) name. Catches background
/// helpers that share a real app's exe — e.g. `MicrosoftEdgeAutoLaunch_<GUID>`
/// and `msedge_cleanup_{GUID}` both point at the legitimate `msedge.exe`, so
/// only the value name distinguishes them as noise.
pub fn is_denylisted_display_name(name: &str) -> bool {
    let n = name.to_lowercase();
    const NEEDLES: &[&str] = &["autolaunch", "cleanup"];
    NEEDLES.iter().any(|needle| n.contains(needle))
}

/// File stem helper used by `enumerate_candidates` (Task 3).
pub fn file_name_of(path: &str) -> String {
    Path::new(path.trim())
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string()
}

use crate::detector::pe::is_gui_subsystem;
use crate::detector::types::ExpectedApp;

/// The per-boot candidate set: currently-registered autostart apps that are
/// user-facing and actually installed. Ghost-free (validates on-disk) and
/// noise-filtered (drops `%SystemRoot%` + non-GUI-subsystem + denylisted).
pub fn enumerate_candidates() -> Vec<ExpectedApp> {
    let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
    crate::detector::enumerate_startup_apps()
        .into_iter()
        .filter(|a| {
            // 1. not OS plumbing
            if is_under_dir(&a.exe_path, &system_root) {
                return false;
            }
            // 2. not an obvious helper by exe name or by registry value name
            if is_denylisted_name(&file_name_of(&a.exe_path))
                || is_denylisted_display_name(&a.name)
            {
                return false;
            }
            // 3. exists on disk (ghost guard)
            if !std::path::Path::new(&a.exe_path).exists() {
                return false;
            }
            // 4. user-facing (GUI subsystem). Fail-open: if the PE can't be read
            //    but the file exists, keep it rather than hide a real app.
            is_gui_subsystem(&a.exe_path) || std::fs::metadata(&a.exe_path).is_err()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_paths_under_a_dir_case_insensitively() {
        assert!(is_under_dir(r"C:\Windows\System32\foo.exe", r"C:\Windows"));
        assert!(is_under_dir(r"c:\windows\system32\foo.exe", r"C:\Windows"));
        assert!(!is_under_dir(r"C:\Program Files\App\foo.exe", r"C:\Windows"));
        // not fooled by a sibling prefix
        assert!(!is_under_dir(r"C:\WindowsApps\foo.exe", r"C:\Windows"));
    }

    #[test]
    fn denylists_known_helper_names() {
        assert!(is_denylisted_name("SomethingUpdate.exe"));
        assert!(is_denylisted_name("crashhandler64.exe"));
        assert!(!is_denylisted_name("Spotify.exe"));
        assert!(!is_denylisted_name("Discord.exe"));
    }

    #[test]
    fn denylists_helper_display_names() {
        // Edge helpers share msedge.exe; only the value name marks them as noise.
        assert!(is_denylisted_display_name("MicrosoftEdgeAutoLaunch_505A1B2C"));
        assert!(is_denylisted_display_name("msedge_cleanup_{1234-5678}"));
        assert!(!is_denylisted_display_name("Spotify"));
        assert!(!is_denylisted_display_name("Discord"));
    }

    #[test]
    fn candidates_are_wellformed_filtered_and_on_disk() {
        let apps = crate::detector::relevance::enumerate_candidates();
        let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        for a in &apps {
            assert!(!a.id.is_empty());
            assert!(a.exe_path.to_lowercase().ends_with(".exe"));
            assert!(std::path::Path::new(&a.exe_path).exists(), "ghost: {}", a.exe_path);
            assert!(!is_under_dir(&a.exe_path, &system_root), "system: {}", a.exe_path);
        }
    }
}
