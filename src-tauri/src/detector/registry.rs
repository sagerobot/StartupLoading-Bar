use std::collections::HashSet;

use winreg::enums::*;
use winreg::RegKey;

use crate::detector::cmdline::{exe_from_command, expand_env};
use crate::detector::naming::{display_name, stable_id};
use crate::detector::types::{ExpectedApp, StartupSource};

/// Where Task Manager / Settings > Startup Apps record per-entry enable/disable
/// state. Run32 mirrors the WOW6432Node Run key.
const SA_RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const SA_RUN32: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run32";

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
            let raw = regval.to_string();
            let expanded = expand_env(&raw);
            let exe = match exe_from_command(&expanded) {
                Some(p) => p,
                None => continue,
            };
            // Skip entries where the extracted path doesn't end in .exe.
            // This filters out unquoted paths with spaces where only the
            // first token (e.g. "C:\Program") was captured — those entries
            // are not reliably parseable and would poison the list.
            if !crate::detector::cmdline::path_is_exe(&exe) {
                continue;
            }
            let source = if run_once {
                StartupSource::RegistryRunOnce { hive: hive.to_string(), wow64 }
            } else {
                StartupSource::RegistryRun { hive: hive.to_string(), wow64 }
            };
            out.push(ExpectedApp {
                id: stable_id(&exe),
                name: if value_name.trim().is_empty() {
                    display_name(&exe)
                } else {
                    value_name.trim().to_string()
                },
                exe_path: exe,
                source,
            });
        }
    }
    out
}

/// A StartupApproved REG_BINARY value marks the entry disabled in its first
/// byte's low bit (even = enabled, odd = disabled). Empty/missing = enabled.
fn startup_approved_disabled(bytes: &[u8]) -> bool {
    bytes.first().map_or(false, |b| b & 1 == 1)
}

/// Lowercased value names disabled under a StartupApproved subkey (empty if the
/// subkey is absent — e.g. nothing has ever been toggled).
fn read_disabled_names(root: isize, subkey: &str) -> HashSet<String> {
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
}
