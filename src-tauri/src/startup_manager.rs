//! Startup Manager: a manageable view of autostart entries plus the reversible
//! StartupApproved enable/disable write. User-scope (HKCU) only; anti-cheat and
//! admin entries are classified locked.

use crate::detector::types::StartupSource;

/// Anti-cheat / kernel-protected entries that must never be toggled without an
/// explicit, deliberate override (case-insensitive substring match on name+path).
const PROTECTED_TOKENS: &[&str] = &[
    "vanguard", "vgtray", "vgc", "riot", "easyanticheat", "eac", "battleye",
    "beservice", "faceit",
];

/// 12-byte StartupApproved REG_BINARY: byte0 0x02 = enabled, 0x03 = disabled.
pub(crate) fn startup_approved_blob(on: bool) -> [u8; 12] {
    let mut b = [0u8; 12];
    b[0] = if on { 0x02 } else { 0x03 };
    b
}

/// True if the entry looks like an anti-cheat / kernel-protected component.
pub(crate) fn is_protected(name: &str, exe_path: &str) -> bool {
    let hay = format!("{} {}", name, exe_path).to_lowercase();
    PROTECTED_TOKENS.iter().any(|t| hay.contains(t))
}

/// Classify an entry. Precedence: admin (not user-scope → needs elevation) →
/// protected (user-scope anti-cheat) → user.
pub(crate) fn toggle_class(source: &StartupSource, protected: bool) -> &'static str {
    let user_scope = match source {
        StartupSource::RegistryRun { hive, .. } => hive == "HKCU",
        StartupSource::StartupFolder { common } => !common,
        // RunOnce isn't a managed startup entry; tasks always need elevation.
        StartupSource::RegistryRunOnce { .. } | StartupSource::ScheduledTaskLogon => false,
    };
    if !user_scope {
        "admin"
    } else if protected {
        "protected"
    } else {
        "user"
    }
}

/// The server-side toggle guard: user always, protected only with force, admin
/// never (the override lifts the safety lock, not the elevation requirement).
pub(crate) fn decide_toggle(class: &str, force: bool) -> Result<(), String> {
    match class {
        "user" => Ok(()),
        "protected" if force => Ok(()),
        "protected" => Err("protected entry — enable the override to toggle".into()),
        _ => Err("entry needs administrator rights to toggle".into()),
    }
}

/// Write the StartupApproved flag for one value under an HKCU subkey. Used only
/// for user-scope entries (callers guard via `decide_toggle` first).
pub(crate) fn write_startup_approved(
    root: isize,
    subkey: &str,
    value_name: &str,
    on: bool,
) -> std::io::Result<()> {
    use winreg::enums::REG_BINARY;
    use winreg::{RegKey, RegValue};
    let (key, _) = RegKey::predef(root).create_subkey(subkey)?;
    key.set_raw_value(
        value_name,
        &RegValue { bytes: startup_approved_blob(on).to_vec(), vtype: REG_BINARY },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blob_encodes_enabled_and_disabled() {
        assert_eq!(startup_approved_blob(true)[0], 0x02);
        assert_eq!(startup_approved_blob(false)[0], 0x03);
        assert_eq!(startup_approved_blob(true).len(), 12);
        // Round-trips through the detector's parser.
        assert!(!crate::detector::registry::startup_approved_disabled(&startup_approved_blob(true)));
        assert!(crate::detector::registry::startup_approved_disabled(&startup_approved_blob(false)));
    }

    #[test]
    fn protected_matches_anticheat_only() {
        assert!(is_protected("vgtray", r"C:\Riot Vanguard\vgtray.exe"));
        assert!(is_protected("BEService", r"C:\x\BEService.exe"));
        assert!(!is_protected("Spotify", r"C:\Spotify\Spotify.exe"));
        assert!(!is_protected("Discord", r"C:\Discord\Discord.exe"));
    }

    #[test]
    fn class_precedence_admin_then_protected_then_user() {
        let hkcu_run = StartupSource::RegistryRun { hive: "HKCU".into(), wow64: false };
        let hklm_run = StartupSource::RegistryRun { hive: "HKLM".into(), wow64: false };
        let user_folder = StartupSource::StartupFolder { common: false };
        let common_folder = StartupSource::StartupFolder { common: true };
        let task = StartupSource::ScheduledTaskLogon;
        assert_eq!(toggle_class(&hkcu_run, false), "user");
        assert_eq!(toggle_class(&hkcu_run, true), "protected"); // user-scope + anti-cheat
        assert_eq!(toggle_class(&hklm_run, true), "admin");     // admin wins over protected
        assert_eq!(toggle_class(&user_folder, false), "user");
        assert_eq!(toggle_class(&common_folder, false), "admin");
        assert_eq!(toggle_class(&task, false), "admin");
    }

    #[test]
    fn decide_toggle_enforces_the_guard() {
        assert!(decide_toggle("user", false).is_ok());
        assert!(decide_toggle("protected", false).is_err());
        assert!(decide_toggle("protected", true).is_ok());
        assert!(decide_toggle("admin", true).is_err()); // override can't grant elevation
    }

    #[test]
    fn write_startup_approved_round_trips_on_scratch_key() {
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;
        let subkey = format!(
            r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\__slb_test_{}",
            std::process::id()
        );
        let name = "scratch-entry";

        write_startup_approved(HKEY_CURRENT_USER, &subkey, name, false).unwrap();
        let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey(&subkey).unwrap();
        let v = key.get_raw_value(name).unwrap();
        assert!(crate::detector::registry::startup_approved_disabled(&v.bytes));

        write_startup_approved(HKEY_CURRENT_USER, &subkey, name, true).unwrap();
        let v = key.get_raw_value(name).unwrap();
        assert!(!crate::detector::registry::startup_approved_disabled(&v.bytes));

        // Clean up the scratch subkey entirely.
        let _ = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved")
            .and_then(|k| k.delete_subkey_all(format!("__slb_test_{}", std::process::id())));
    }
}
