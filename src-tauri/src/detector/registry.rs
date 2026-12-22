use std::collections::HashSet;
use std::path::{Path, PathBuf};

use winreg::enums::*;
use winreg::RegKey;

use crate::detector::cmdline::{exe_from_command, expand_env, process_start_target};
use crate::detector::naming::stable_id;
use crate::detector::types::{ExpectedApp, StartupSource};

/// Where Task Manager / Settings > Startup Apps record per-entry enable/disable
/// state. Run32 mirrors the WOW6432Node Run key.
const SA_RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const SA_RUN32: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run32";

pub(crate) const SA_RUN_PUB: &str = SA_RUN;
pub(crate) const SA_RUN32_PUB: &str = SA_RUN32;
pub(crate) const SA_STARTUP_FOLDER: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder";

/// Resolve a raw Run value's command string to a real exe path (env-expanded,
/// Squirrel-resolved, validated as .exe). None if not a usable exe entry.
pub(crate) fn resolve_run_value(raw: &str) -> Option<String> {
    let expanded = expand_env(raw);
    let exe = exe_from_command(&expanded)?;
    let exe = match process_start_target(&expanded) {
        Some(target) => resolve_squirrel_exe(&exe, &target).unwrap_or(exe),
        None => exe,
    };
    if crate::detector::cmdline::path_is_exe(&exe) { Some(exe) } else { None }
}

/// Read Run + RunOnce from HKCU and HKLM (including the WOW6432Node view).
pub fn read_run_keys() -> Vec<ExpectedApp> {
    let mut out = Vec::new();

    // Live enable/disable state from Task Manager / Settings. A disabled entry
    // never launches, so excluding it keeps it out of the "confirmed" set and
    // stops it from stalling startup-completion. Read once up front.
    let sa_hkcu = read_disabled_names(HKEY_CURRENT_USER, SA_RUN);
    let sa_hklm = read_disabled_names(HKEY_LOCAL_MACHINE, SA_RUN);
    let sa_hklm32 = read_disabled_names(HKEY_LOCAL_MACHINE, SA_RUN32);

    // (root, hive label, subkey, wow64, is_run_once)
    let targets: &[(isize, &str, &str, bool, bool)] = &[
        (HKEY_CURRENT_USER, "HKCU", r"Software\Microsoft\Windows\CurrentVersion\Run", false, false),
        (HKEY_CURRENT_USER, "HKCU", r"Software\Microsoft\Windows\CurrentVersion\RunOnce", false, true),
        (HKEY_LOCAL_MACHINE, "HKLM", r"Software\Microsoft\Windows\CurrentVersion\Run", false, false),
        (HKEY_LOCAL_MACHINE, "HKLM", r"Software\Microsoft\Windows\CurrentVersion\RunOnce", false, true),
        (HKEY_LOCAL_MACHINE, "HKLM", r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run", true, false),
        (HKEY_LOCAL_MACHINE, "HKLM", r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\RunOnce", true, true),
    ];

    for &(root, hive, subkey, wow64, run_once) in targets {
        let hkey = RegKey::predef(root);
        let key = match hkey.open_subkey(subkey) {
            Ok(k) => k,
            Err(_) => continue, // missing key (e.g. no WOW6432Node) is fine
        };
        for value in key.enum_values().flatten() {
            let (value_name, regval) = value;
            // Skip entries the user disabled in Task Manager / Settings. RunOnce
            // has no StartupApproved counterpart, so only Run entries are checked.
            if !run_once {
                let disabled = match (root, wow64) {
                    (HKEY_LOCAL_MACHINE, false) => &sa_hklm,
                    (HKEY_LOCAL_MACHINE, true) => &sa_hklm32,
                    _ => &sa_hkcu,
                };
                if disabled.contains(&value_name.to_ascii_lowercase()) {
                    continue;
                }
            }
            // Checked here because only the raw value name marks these as noise;
            // the friendly name below is taken from the (legitimate) exe.
            if crate::detector::relevance::is_denylisted_display_name(&value_name) {
                continue;
            }
            // Shared with the Startup Manager's read_run_entries so the bar and
            // the manager derive the SAME id for an app (rename/hide line up):
            // env-expand, Squirrel-resolve, and require a real .exe.
            let exe = match resolve_run_value(&regval.to_string()) {
                Some(e) => e,
                None => continue,
            };
            let source = if run_once {
                StartupSource::RegistryRunOnce { hive: hive.to_string(), wow64 }
            } else {
                StartupSource::RegistryRun { hive: hive.to_string(), wow64 }
            };
            out.push(ExpectedApp {
                id: stable_id(&exe),
                name: crate::detector::naming::friendly_name(&exe, &value_name),
                exe_path: exe,
                source,
            });
        }
    }
    out
}

/// Run + Run32 (HKCU + HKLM) entries for the Startup Manager — INCLUDING disabled
/// ones, each with its value name and live enabled state.
pub fn read_run_entries() -> Vec<crate::detector::types::ManagedEntry> {
    use crate::detector::types::ManagedEntry;
    let sa_hkcu = read_disabled_names(HKEY_CURRENT_USER, SA_RUN);
    let sa_hklm = read_disabled_names(HKEY_LOCAL_MACHINE, SA_RUN);
    let sa_hklm32 = read_disabled_names(HKEY_LOCAL_MACHINE, SA_RUN32);

    let targets: &[(isize, &str, &str, bool)] = &[
        (HKEY_CURRENT_USER, "HKCU", r"Software\Microsoft\Windows\CurrentVersion\Run", false),
        (HKEY_LOCAL_MACHINE, "HKLM", r"Software\Microsoft\Windows\CurrentVersion\Run", false),
        (HKEY_LOCAL_MACHINE, "HKLM", r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run", true),
    ];

    let mut out = Vec::new();
    for &(root, hive, subkey, wow64) in targets {
        let key = match RegKey::predef(root).open_subkey(subkey) {
            Ok(k) => k,
            Err(_) => continue,
        };
        for (value_name, regval) in key.enum_values().flatten() {
            let exe = match resolve_run_value(&regval.to_string()) {
                Some(e) => e,
                None => continue,
            };
            let disabled_set = match (root, wow64) {
                (HKEY_LOCAL_MACHINE, false) => &sa_hklm,
                (HKEY_LOCAL_MACHINE, true) => &sa_hklm32,
                _ => &sa_hkcu,
            };
            let enabled = !disabled_set.contains(&value_name.to_ascii_lowercase());
            out.push(ManagedEntry {
                id: stable_id(&exe),
                detected_name: crate::detector::naming::friendly_name(&exe, &value_name),
                exe_path: exe,
                source: StartupSource::RegistryRun { hive: hive.to_string(), wow64 },
                entry_key: Some(value_name),
                enabled,
            });
        }
    }
    out
}

/// A StartupApproved REG_BINARY value marks the entry disabled in its first
/// byte's low bit (even = enabled, odd = disabled). Empty/missing = enabled.
pub(crate) fn startup_approved_disabled(bytes: &[u8]) -> bool {
    bytes.first().map_or(false, |b| b & 1 == 1)
}

/// Resolve a Squirrel launcher (`<dir>\Update.exe`) plus a target file name to
/// the real installed exe: prefer `<dir>\<target>`, else the newest existing
/// `<dir>\app-*\<target>` (Squirrel installs the app in a versioned subfolder).
/// Returns None if no such file exists, so the caller falls back to the launcher.
fn resolve_squirrel_exe(launcher: &str, target: &str) -> Option<String> {
    let dir = Path::new(launcher).parent()?;
    let direct = dir.join(target);
    if direct.is_file() {
        return Some(direct.to_string_lossy().into_owned());
    }
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_dir()
                && p.file_name()
                    .and_then(|s| s.to_str())
                    .map(|n| n.to_lowercase().starts_with("app-"))
                    .unwrap_or(false)
        })
        .map(|p| p.join(target))
        .filter(|p| p.is_file())
        .collect();
    found.sort_by_key(|p| app_version(p));
    found.pop().map(|p| p.to_string_lossy().into_owned())
}

/// Numeric version of a `...\app-1.0.10\App.exe` path, so 1.0.10 beats 1.0.9.
fn app_version(exe: &Path) -> Vec<u64> {
    exe.parent()
        .and_then(|d| d.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|n| n.parse().ok())
        .collect()
}

/// Lowercased value names disabled under a StartupApproved subkey (empty if the
/// subkey is absent — e.g. nothing has ever been toggled).
pub(crate) fn read_disabled_names(root: isize, subkey: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    if let Ok(key) = RegKey::predef(root).open_subkey(subkey) {
        for (name, val) in key.enum_values().flatten() {
            if startup_approved_disabled(&val.bytes) {
                out.insert(name.to_ascii_lowercase());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_run_keys_does_not_panic_and_returns_wellformed() {
        // Integration: contents vary per machine, but every returned entry
        // must have a non-empty id and an .exe path.
        let apps = read_run_keys();
        for a in &apps {
            assert!(!a.id.is_empty());
            assert!(a.exe_path.to_lowercase().ends_with(".exe"));
            assert!(!a.name.trim().is_empty());
        }
    }

    #[test]
    fn startup_approved_flag_parses_enabled_and_disabled() {
        // Task Manager / Settings > Startup Apps store a REG_BINARY under
        // ...\Explorer\StartupApproved\Run whose first byte's low bit marks the
        // entry disabled (even = enabled, odd = disabled).
        assert!(!startup_approved_disabled(&[0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])); // enabled
        assert!(startup_approved_disabled(&[0x03, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])); // disabled
        assert!(!startup_approved_disabled(&[0x06, 0, 0, 0])); // enabled (seen value)
        assert!(startup_approved_disabled(&[0x07, 0, 0, 0])); // disabled (seen value)
        assert!(!startup_approved_disabled(&[])); // unknown/empty -> treat as enabled
    }

    #[test]
    fn resolve_squirrel_exe_finds_versioned_app_folder() {
        let base = std::env::temp_dir().join(format!("slb_sq_{}", std::process::id()));
        let appdir = base.join("Discord").join("app-1.0.9");
        std::fs::create_dir_all(&appdir).unwrap();
        let launcher = base.join("Discord").join("Update.exe");
        std::fs::write(&launcher, b"x").unwrap();
        let real = appdir.join("Discord.exe");
        std::fs::write(&real, b"x").unwrap();

        let got = resolve_squirrel_exe(&launcher.to_string_lossy(), "Discord.exe");
        assert_eq!(got, Some(real.to_string_lossy().into_owned()));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn resolve_squirrel_exe_picks_the_newest_version_numerically() {
        let base = std::env::temp_dir().join(format!("slb_sq3_{}", std::process::id()));
        for v in ["app-1.0.9", "app-1.0.10"] {
            std::fs::create_dir_all(base.join(v)).unwrap();
            std::fs::write(base.join(v).join("App.exe"), b"x").unwrap();
        }
        let got = resolve_squirrel_exe(&base.join("Update.exe").to_string_lossy(), "App.exe");
        assert_eq!(got, Some(base.join("app-1.0.10").join("App.exe").to_string_lossy().into_owned()));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn resolve_squirrel_exe_none_when_target_missing() {
        let base = std::env::temp_dir().join(format!("slb_sq2_{}", std::process::id()));
        let dir = base.join("App");
        std::fs::create_dir_all(&dir).unwrap();
        let launcher = dir.join("Update.exe");
        std::fs::write(&launcher, b"x").unwrap();

        assert_eq!(resolve_squirrel_exe(&launcher.to_string_lossy(), "Nope.exe"), None);
        let _ = std::fs::remove_dir_all(&base);
    }
}
