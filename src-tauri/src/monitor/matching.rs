use std::path::Path;

use crate::detector::types::ExpectedApp;

fn file_name_lower(path: &str) -> Option<String> {
    Path::new(path.trim())
        .file_name()
        .and_then(|s| s.to_str())
        .map(|s| s.to_lowercase())
}

/// Match a running process's exe path against the expected apps.
/// Returns the matched app's id. Prefers full-path equality (case-insensitive),
/// falls back to file-name equality.
pub fn match_running(expected: &[ExpectedApp], running_exe: &str) -> Option<String> {
    let running_norm = running_exe.trim().to_lowercase();
    // Full path first.
    if let Some(a) = expected.iter().find(|a| a.id == running_norm) {
        return Some(a.id.clone());
    }
    // File-name fallback.
    let running_name = file_name_lower(running_exe)?;
    expected
        .iter()
        .find(|a| file_name_lower(&a.exe_path).as_deref() == Some(running_name.as_str()))
        .map(|a| a.id.clone())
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
}
