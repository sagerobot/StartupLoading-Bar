use std::path::Path;

/// Human-friendly name: the file stem of the exe path.
pub fn display_name(exe_path: &str) -> String {
    let trimmed = exe_path.trim();
    if trimmed.is_empty() {
        return "Unknown".to_string();
    }
    Path::new(trimmed)
        .file_stem()
        .and_then(|s| s.to_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| "Unknown".to_string())
}

/// Stable identity for dedup: trimmed, lowercased path.
pub fn stable_id(exe_path: &str) -> String {
    exe_path.trim().to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_name_is_file_stem() {
        assert_eq!(display_name(r"C:\Program Files\Spotify\Spotify.exe"), "Spotify");
    }

    #[test]
    fn display_name_handles_no_extension() {
        assert_eq!(display_name(r"C:\tools\runner"), "runner");
    }

    #[test]
    fn display_name_empty_path_is_unknown() {
        assert_eq!(display_name(""), "Unknown");
    }

    #[test]
    fn id_is_lowercased_trimmed_path() {
        assert_eq!(
            stable_id(r"  C:\Apps\Foo.EXE  "),
            r"c:\apps\foo.exe"
        );
    }
}
