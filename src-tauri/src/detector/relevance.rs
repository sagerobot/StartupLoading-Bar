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

/// File stem helper used by `enumerate_candidates` (Task 3).
pub fn file_name_of(path: &str) -> String {
    Path::new(path.trim())
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string()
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
}
