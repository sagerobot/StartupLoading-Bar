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

/// Stable identity for dedup: trimmed, lowercased path, minus any Squirrel
/// `app-1.2.3` folder. That folder changes with every app update, which would
/// otherwise orphan the user's rename/hide choices and learned boot history.
pub fn stable_id(exe_path: &str) -> String {
    let lower = exe_path.trim().to_lowercase();
    if !lower.contains(r"\app-") {
        return lower;
    }
    lower
        .split('\\')
        .filter(|part| {
            !part
                .strip_prefix("app-")
                .is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit()))
        })
        .collect::<Vec<_>>()
        .join("\\")
}

/// Generic exe stems that are less informative than a human-written value name.
const GENERIC_STEMS: &[&str] = &[
    "update", "updater", "launcher", "launch", "setup", "install", "installer",
    "app", "application", "main", "start", "run", "bin", "client", "service",
    // Interpreters and web-app launchers: the exe says nothing about what runs.
    "python", "pythonw", "java", "javaw", "node", "chrome_proxy", "msedge_proxy",
];

/// Friendly display name for an autostart entry. Prefers the exe's own file
/// stem (so reverse-DNS registry value names like `io.wowupcf.jliddev` become
/// `WowUp`), but keeps a human-written value name when the exe stem is generic
/// (e.g. `Update.exe`) or there is no usable exe path.
pub fn friendly_name(exe_path: &str, value_name: &str) -> String {
    let value = value_name.trim();
    let stem = display_name(exe_path); // "Unknown" when the path is empty/odd
    let stem_is_usable =
        stem != "Unknown" && !GENERIC_STEMS.contains(&stem.to_lowercase().as_str());
    if stem_is_usable {
        stem
    } else if !value.is_empty() {
        value.to_string()
    } else {
        stem
    }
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

    #[test]
    fn id_survives_a_squirrel_app_update() {
        let id = stable_id(r"C:\L\Discord\app-1.0.9\Discord.exe");
        assert_eq!(id, stable_id(r"C:\L\Discord\app-1.0.10\Discord.exe"));
        assert_eq!(stable_id(&id), id);
        // Only version folders are dropped.
        assert_eq!(stable_id(r"C:\app-tools\x.exe"), r"c:\app-tools\x.exe");
    }

    #[test]
    fn friendly_prefers_exe_stem_over_reverse_dns_value_name() {
        // The reverse-DNS junk is the registry value name; the exe is the real app.
        assert_eq!(friendly_name(r"C:\Program Files\WowUp\WowUp.exe", "io.wowupcf.jliddev"), "WowUp");
    }

    #[test]
    fn friendly_falls_back_to_value_name_for_generic_exe() {
        // A generic launcher stem is worse than a human value name — keep the name.
        assert_eq!(friendly_name(r"C:\Apps\Acme\Update.exe", "Acme Updater"), "Acme Updater");
    }

    #[test]
    fn friendly_uses_value_name_when_no_exe() {
        assert_eq!(friendly_name("", "Some App"), "Some App");
    }

    #[test]
    fn friendly_uses_exe_stem_when_value_name_empty() {
        assert_eq!(friendly_name(r"C:\x\Spotify.exe", "   "), "Spotify");
    }
}
