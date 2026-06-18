use winreg::enums::*;
use winreg::RegKey;

use crate::detector::cmdline::{exe_from_command, expand_env};
use crate::detector::naming::{display_name, stable_id};
use crate::detector::types::{ExpectedApp, StartupSource};

/// Read Run + RunOnce from HKCU and HKLM (including the WOW6432Node view).
pub fn read_run_keys() -> Vec<ExpectedApp> {
    let mut out = Vec::new();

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
}
