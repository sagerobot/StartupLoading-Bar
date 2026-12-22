use std::path::Path;

use crate::detector::types::ExpectedApp;

fn file_name_lower(path: &str) -> Option<String> {
    Path::new(path.trim())
        .file_name()
        .and_then(|s| s.to_str())
        .map(|s| s.to_lowercase())
}

fn parent_dir_lower(path: &str) -> Option<String> {
    Path::new(path.trim())
        .parent()
        .and_then(|p| p.to_str())
        .map(|s| s.to_lowercase())
}

/// Shared/system directories where many unrelated processes live. The
/// directory-subtree match (below) is skipped for these to avoid matching an
/// expected app to any random process that happens to share the folder.
fn is_shared_or_system_dir(dir: &str) -> bool {
    let d = dir.trim_end_matches('\\');
    d.is_empty()
        || d.contains(r"\windows\system32")
        || d.contains(r"\windows\syswow64")
        || d.ends_with(r"\windows")
}

/// Match a running process's exe path against the expected apps, returning the
/// matched app's id. Tries, in order:
///   1. exact full-path equality (case-insensitive),
///   2. same file name from a different path,
///   3. directory-subtree: the process runs from inside the expected entry's
///      folder (handles launcher/updater stubs like Discord's `Update.exe`
///      whose real process runs from a versioned subfolder of the same dir).
pub fn match_running(expected: &[ExpectedApp], running_exe: &str) -> Option<String> {
    let running_norm = running_exe.trim().to_lowercase();

    // 1) Exact full-path match.
    let running_id = crate::detector::naming::stable_id(running_exe);
    if let Some(a) = expected.iter().find(|a| a.id == running_id) {
        return Some(a.id.clone());
    }

    // 2) File-name match (same exe name, different path).
    if let Some(running_name) = file_name_lower(running_exe) {
        if let Some(a) = expected
            .iter()
            .find(|a| file_name_lower(&a.exe_path).as_deref() == Some(running_name.as_str()))
        {
            return Some(a.id.clone());
        }
    }

    // 3) Directory-subtree match (skipped for shared/system dirs).
    expected
        .iter()
        .find(|a| match parent_dir_lower(&a.exe_path) {
            Some(dir) if !is_shared_or_system_dir(&dir) => {
                running_norm.starts_with(&format!("{dir}\\"))
            }
            _ => false,
        })
        .map(|a| a.id.clone())
}

/// Match a running process by its NAME only (no path). Used as a fallback for
/// elevated processes, whose exe path a non-elevated app cannot read. Compares
/// the process name to each expected app's exe file name, tolerating a `.exe`
/// suffix on either side. Looser than `match_running`, so only use when the path
/// is unavailable.
pub fn match_running_by_name(expected: &[ExpectedApp], proc_name: &str) -> Option<String> {
    let target = strip_exe(&proc_name.trim().to_lowercase());
    if target.is_empty() {
        return None;
    }
    expected
        .iter()
        .find(|a| file_name_lower(&a.exe_path).map(|f| strip_exe(&f)) == Some(target.clone()))
        .map(|a| a.id.clone())
}

fn strip_exe(name: &str) -> String {
    name.strip_suffix(".exe").unwrap_or(name).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detector::types::{ExpectedApp, StartupSource};

    fn app(id: &str, exe: &str) -> ExpectedApp {
        ExpectedApp {
            id: id.to_string(),
            name: "n".into(),
            exe_path: exe.into(),
            source: StartupSource::StartupFolder { common: false },
        }
    }

    #[test]
    fn matches_on_full_path_case_insensitive() {
        let apps = vec![app(r"c:\a\foo.exe", r"C:\A\Foo.exe")];
        assert_eq!(
            match_running(&apps, r"c:\a\foo.exe"),
            Some(r"c:\a\foo.exe".to_string())
        );
    }

    #[test]
    fn matches_on_file_name_when_paths_differ() {
        let apps = vec![app(r"c:\a\foo.exe", r"C:\A\Foo.exe")];
        // Running process reported from a different path but same exe name.
        assert_eq!(
            match_running(&apps, r"D:\relocated\Foo.exe"),
            Some(r"c:\a\foo.exe".to_string())
        );
    }

    #[test]
    fn no_match_returns_none() {
        let apps = vec![app(r"c:\a\foo.exe", r"C:\A\Foo.exe")];
        assert_eq!(match_running(&apps, r"C:\x\bar.exe"), None);
    }

    #[test]
    fn matches_stub_when_process_runs_from_same_app_dir() {
        // Discord-style: autostart entry is Update.exe, real process is a
        // versioned subfolder exe under the same app directory.
        let apps = vec![app(
            r"c:\users\u\appdata\local\discord\update.exe",
            r"C:\Users\u\AppData\Local\Discord\Update.exe",
        )];
        assert_eq!(
            match_running(&apps, r"C:\Users\u\AppData\Local\Discord\app-1.0.9\Discord.exe"),
            Some(r"c:\users\u\appdata\local\discord\update.exe".to_string())
        );
    }

    #[test]
    fn subtree_match_skips_system_dirs() {
        // Two unrelated System32 exes must NOT match via the directory fallback.
        let apps = vec![app(
            r"c:\windows\system32\foo.exe",
            r"C:\Windows\System32\Foo.exe",
        )];
        assert_eq!(match_running(&apps, r"C:\Windows\System32\bar.exe"), None);
    }

    #[test]
    fn subtree_match_requires_being_inside_the_dir() {
        let apps = vec![app(r"c:\apps\discord\update.exe", r"C:\Apps\Discord\Update.exe")];
        // Sibling folder, not inside Discord's directory.
        assert_eq!(match_running(&apps, r"C:\Apps\Other\thing.exe"), None);
    }

    #[test]
    fn name_match_handles_exe_suffix_both_ways() {
        // Elevated processes expose only a name (exe path unreadable). Match on
        // the exe file name, tolerating the ".exe" suffix on either side.
        let apps = vec![app(
            r"c:\program files (x86)\fancontrol\fancontrol.exe",
            r"C:\Program Files (x86)\FanControl\FanControl.exe",
        )];
        assert_eq!(
            match_running_by_name(&apps, "FanControl.exe"),
            Some(r"c:\program files (x86)\fancontrol\fancontrol.exe".to_string())
        );
        assert_eq!(
            match_running_by_name(&apps, "FanControl"),
            Some(r"c:\program files (x86)\fancontrol\fancontrol.exe".to_string())
        );
    }

    #[test]
    fn name_match_none_for_unrelated_or_empty() {
        let apps = vec![app(r"c:\a\foo.exe", r"C:\A\Foo.exe")];
        assert_eq!(match_running_by_name(&apps, "bar.exe"), None);
        assert_eq!(match_running_by_name(&apps, ""), None);
    }
}
