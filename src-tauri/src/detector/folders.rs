use std::fs;
use std::path::{Path, PathBuf};

use crate::detector::cmdline::expand_env;
use crate::detector::naming::{friendly_name, stable_id};
use crate::detector::types::{ExpectedApp, StartupSource};

/// Per-user and common (all-users) startup folders.
fn startup_dirs() -> Vec<(PathBuf, bool)> {
    let mut dirs = Vec::new();
    let appdata = expand_env(r"%AppData%\Microsoft\Windows\Start Menu\Programs\Startup");
    dirs.push((PathBuf::from(appdata), false));
    let common = expand_env(r"%ProgramData%\Microsoft\Windows\Start Menu\Programs\Startup");
    dirs.push((PathBuf::from(common), true));
    dirs
}

/// Resolve a startup-folder entry to a target exe path, if it is one.
/// `.lnk` shortcuts are parsed; `.exe` files are used directly; anything
/// else is ignored.
fn resolve_entry(path: &Path) -> Option<String> {
    let ext = path.extension().and_then(|e| e.to_str())?.to_lowercase();
    match ext.as_str() {
        "exe" => Some(path.to_string_lossy().to_string()),
        "lnk" => resolve_lnk(path),
        _ => None,
    }
}

/// Parse a `.lnk` and return its target path if available.
///
/// API notes for lnk 0.5.1:
/// - `ShellLink::open` returns `Result<ShellLink, lnk::Error>`
/// - `link.link_info()` returns `&Option<LinkInfo>`
/// - `info.local_base_path()` returns `&Option<String>`
/// - `info.local_base_path_unicode()` returns `&Option<String>`
/// - `link.relative_path()` returns `&Option<String>`
fn resolve_lnk(path: &Path) -> Option<String> {
    let link = lnk::ShellLink::open(path).ok()?;

    // Prefer the Unicode local base path (most reliable on modern Windows),
    // then the ANSI local base path, then fall back to the relative path
    // stored in the .lnk string data section.
    if let Some(info) = link.link_info().as_ref() {
        if let Some(p) = info.local_base_path_unicode() {
            if !p.is_empty() {
                return Some(p.clone());
            }
        }
        if let Some(p) = info.local_base_path() {
            if !p.is_empty() {
                return Some(p.clone());
            }
        }
    }

    // The stored relative path is relative to the shortcut itself.
    let relative = path.parent()?.join(link.relative_path().as_ref()?);
    Some(std::path::absolute(relative).ok()?.to_string_lossy().into_owned())
}

/// Startup-folder entries (user + common) for the manager, with enabled state
/// from StartupApproved\StartupFolder (value name = the file name). Windows
/// records the per-user folder's state under HKCU and the common folder's under
/// HKLM.
pub fn read_startup_folder_entries() -> Vec<crate::detector::types::ManagedEntry> {
    let mut out = Vec::new();
    for (dir, common) in startup_dirs() {
        let disabled = crate::detector::registry::read_disabled_names(
            if common {
                winreg::enums::HKEY_LOCAL_MACHINE
            } else {
                winreg::enums::HKEY_CURRENT_USER
            },
            crate::detector::registry::SA_STARTUP_FOLDER,
        );
        out.extend(folder_entries(&dir, common, &disabled));
    }
    out
}

/// The `.exe`-resolving entries of one startup folder. `disabled` holds the
/// lowercased file names Windows has switched off.
fn folder_entries(
    dir: &Path,
    common: bool,
    disabled: &std::collections::HashSet<String>,
) -> Vec<crate::detector::types::ManagedEntry> {
    use crate::detector::types::ManagedEntry;
    let mut out = Vec::new();
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return out,
    };
    for entry in entries.flatten() {
        let p = entry.path();
        let file_name = match p.file_name().and_then(|s| s.to_str()) {
            Some(n) => n.to_string(),
            None => continue,
        };
        if let Some(exe) = resolve_entry(&p) {
            if !crate::detector::cmdline::path_is_exe(&exe) {
                continue;
            }
            let enabled = !disabled.contains(&file_name.to_ascii_lowercase());
            let shortcut = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            out.push(ManagedEntry {
                id: stable_id(&exe),
                detected_name: friendly_name(&exe, shortcut),
                exe_path: exe,
                source: StartupSource::StartupFolder { common },
                entry_key: Some(file_name),
                enabled,
            });
        }
    }
    out
}

/// Startup-folder apps that will actually launch (disabled ones never do).
pub fn read_startup_folders() -> Vec<ExpectedApp> {
    read_startup_folder_entries()
        .into_iter()
        .filter(|e| e.enabled)
        .map(|e| ExpectedApp {
            id: e.id,
            name: e.detected_name,
            exe_path: e.exe_path,
            source: e.source,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::process::Command;

    #[test]
    fn read_startup_folders_returns_wellformed() {
        let apps = read_startup_folders();
        for a in &apps {
            assert!(!a.id.is_empty());
            assert!(a.exe_path.to_lowercase().ends_with(".exe"));
        }
    }

    #[test]
    fn disabled_folder_entries_are_reported_as_disabled() {
        let dir = std::env::temp_dir().join(format!("slb_sf_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("On.exe"), b"x").unwrap();
        fs::write(dir.join("Off.exe"), b"x").unwrap();
        let disabled = ["off.exe".to_string()].into_iter().collect();
        let entries = folder_entries(&dir, true, &disabled);
        let enabled = |n: &str| {
            entries.iter().find(|e| e.entry_key.as_deref() == Some(n)).unwrap().enabled
        };
        assert!(enabled("On.exe"));
        assert!(!enabled("Off.exe"));
        let _ = fs::remove_dir_all(&dir);
    }

    /// Integration test: create a real .lnk shortcut pointing to notepad.exe via
    /// PowerShell's WScript.Shell COM object, then assert resolve_entry resolves it.
    #[test]
    fn resolve_lnk_real_shortcut_points_to_notepad() {
        // Build a unique temp directory so parallel runs don't collide.
        let pid = std::process::id();
        let tmp_dir = std::env::temp_dir().join(format!("slb_lnk_test_{}", pid));
        let _ = fs::create_dir_all(&tmp_dir);

        let lnk_path = tmp_dir.join("notepad_test.lnk");
        let lnk_path_str = lnk_path.to_string_lossy().replace('\'', "''"); // escape for PS

        // Create the .lnk via WScript.Shell COM.
        let ps_cmd = format!(
            "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}'); \
             $s.TargetPath='C:\\Windows\\System32\\notepad.exe'; \
             $s.Save()",
            lnk_path_str
        );

        let status = Command::new("powershell")
            .args(["-NoProfile", "-Command", &ps_cmd])
            .status();

        // If PowerShell isn't available or failed, skip gracefully.
        let ok = match status {
            Ok(s) => s.success(),
            Err(_) => false,
        };
        if !ok || !lnk_path.exists() {
            // Clean up and skip — don't fail the test on a misconfigured machine.
            let _ = fs::remove_dir_all(&tmp_dir);
            return;
        }

        // Core assertion: resolve_entry must return Some(path ending in notepad.exe).
        let result = resolve_entry(&lnk_path);
        assert!(
            result.is_some(),
            "resolve_entry returned None for a valid .lnk pointing to notepad.exe"
        );
        let resolved = result.unwrap();
        assert!(
            resolved.to_lowercase().ends_with("notepad.exe"),
            "resolved path '{}' does not end with notepad.exe",
            resolved
        );

        // Best-effort cleanup.
        let _ = fs::remove_dir_all(&tmp_dir);
    }

    /// Unit test: resolve_entry must return None for non-.lnk/.exe extensions.
    #[test]
    fn resolve_entry_ignores_non_exe_non_lnk() {
        let pid = std::process::id();
        let tmp_dir = std::env::temp_dir().join(format!("slb_ext_test_{}", pid));
        let _ = fs::create_dir_all(&tmp_dir);

        let txt_path = tmp_dir.join("foo.txt");
        let _ = fs::write(&txt_path, b"irrelevant");

        let result = resolve_entry(&txt_path);
        assert!(
            result.is_none(),
            "resolve_entry should return None for a .txt file, got {:?}",
            result
        );

        let _ = fs::remove_dir_all(&tmp_dir);
    }
}
