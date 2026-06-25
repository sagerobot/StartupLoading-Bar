//! Startup Manager: a manageable view of autostart entries plus the reversible
//! StartupApproved enable/disable write. User-scope (HKCU) only; anti-cheat and
//! admin entries are classified locked.

use std::collections::HashMap;

use serde::Serialize;
use winreg::enums::HKEY_CURRENT_USER;

use crate::config::Config;
use crate::detector::types::{ManagedEntry, StartupSource};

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

/// One manager row (deduped by id; serialized to the Control Center).
#[derive(Debug, Clone, Serialize)]
pub struct StartupEntry {
    pub id: String,
    pub detected_name: String,
    pub override_name: Option<String>,
    pub exe_path: String,
    pub source_label: String,
    pub enabled: bool,
    pub toggle_class: String,
    pub hidden: bool,
}

fn source_label(s: &StartupSource) -> String {
    match s {
        StartupSource::RegistryRun { hive, .. } => format!("Run ({hive})"),
        StartupSource::RegistryRunOnce { hive, .. } => format!("RunOnce ({hive})"),
        StartupSource::StartupFolder { common: true } => "Startup folder (all users)".into(),
        StartupSource::StartupFolder { common: false } => "Startup folder".into(),
        StartupSource::ScheduledTaskLogon => "Scheduled task".into(),
    }
}

/// Merge raw entries into one row per id. enabled = any underlying entry enabled;
/// class = the most actionable across this id's entries (user > protected > admin).
pub(crate) fn merge_by_id(raws: Vec<ManagedEntry>, cfg: &Config) -> Vec<StartupEntry> {
    let mut order: Vec<String> = Vec::new();
    let mut by_id: HashMap<String, StartupEntry> = HashMap::new();
    for r in raws {
        let protected = is_protected(&r.detected_name, &r.exe_path);
        let class = toggle_class(&r.source, protected);
        let row = by_id.entry(r.id.clone()).or_insert_with(|| {
            order.push(r.id.clone());
            StartupEntry {
                id: r.id.clone(),
                detected_name: r.detected_name.clone(),
                override_name: cfg.name_overrides.get(&r.id).cloned(),
                exe_path: r.exe_path.clone(),
                source_label: source_label(&r.source),
                enabled: false,
                toggle_class: "admin".into(),
                hidden: cfg.hidden_apps.iter().any(|h| h == &r.id),
            }
        });
        row.enabled |= r.enabled;
        // Most actionable class wins.
        let rank = |c: &str| match c { "user" => 2, "protected" => 1, _ => 0 };
        if rank(class) > rank(&row.toggle_class) {
            row.toggle_class = class.to_string();
        }
    }
    order.into_iter().filter_map(|id| by_id.remove(&id)).collect()
}

/// Gather all manageable autostart entries (Run + Startup folders + scheduled
/// logon tasks), deduped by id, with overrides and toggle class applied.
#[tauri::command]
pub fn list_startup_entries() -> Vec<StartupEntry> {
    let cfg = Config::load();
    let mut raws = crate::detector::registry::read_run_entries();
    raws.extend(crate::detector::folders::read_startup_folder_entries());
    for app in crate::detector::scheduled::read_logon_scheduled_tasks() {
        raws.push(ManagedEntry {
            id: app.id,
            detected_name: app.name,
            exe_path: app.exe_path,
            source: app.source,
            entry_key: None,
            enabled: true,
        });
    }
    merge_by_id(raws, &cfg)
}

/// The HKCU StartupApproved subkey for a user-scope entry's source. None for
/// sources we don't toggle (admin/scheduled — guarded out before this is used).
fn sa_subkey(source: &StartupSource) -> Option<&'static str> {
    match source {
        StartupSource::RegistryRun { hive, wow64 } if hive == "HKCU" => {
            Some(if *wow64 { crate::detector::registry::SA_RUN32_PUB } else { crate::detector::registry::SA_RUN_PUB })
        }
        StartupSource::StartupFolder { common: false } => {
            Some(crate::detector::registry::SA_STARTUP_FOLDER)
        }
        _ => None,
    }
}

/// Enable/disable an autostart entry by id. Re-enumerates (never trusts the
/// client), applies the guard per matching user-scope entry, and writes the
/// StartupApproved flag. `force` lifts the protected lock only.
#[tauri::command]
pub fn set_startup_enabled(id: String, on: bool, force: bool) -> Result<(), String> {
    let mut raws = crate::detector::registry::read_run_entries();
    raws.extend(crate::detector::folders::read_startup_folder_entries());
    let matching: Vec<ManagedEntry> = raws.into_iter().filter(|r| r.id == id).collect();
    if matching.is_empty() {
        return Err(format!("no toggleable entry for id: {id}"));
    }

    let mut wrote = false;
    let mut last_refusal: Option<String> = None;
    for r in &matching {
        let protected = is_protected(&r.detected_name, &r.exe_path);
        let class = toggle_class(&r.source, protected);
        match decide_toggle(class, force) {
            Ok(()) => {
                let (subkey, key) = match (sa_subkey(&r.source), r.entry_key.as_deref()) {
                    (Some(sk), Some(k)) => (sk, k),
                    _ => continue, // not a writable user-scope entry
                };
                write_startup_approved(HKEY_CURRENT_USER, subkey, key, on)
                    .map_err(|e| e.to_string())?;
                wrote = true;
            }
            Err(e) => last_refusal = Some(e),
        }
    }

    if wrote {
        Ok(())
    } else {
        Err(last_refusal.unwrap_or_else(|| "nothing toggleable for this entry".into()))
    }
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

    #[test]
    fn merge_dedups_and_picks_user_class() {
        let raws = vec![
            ManagedEntry { id: "id1".into(), detected_name: "App".into(), exe_path: r"c:\a\app.exe".into(), source: StartupSource::RegistryRun { hive: "HKLM".into(), wow64: false }, entry_key: Some("App".into()), enabled: false },
            ManagedEntry { id: "id1".into(), detected_name: "App".into(), exe_path: r"c:\a\app.exe".into(), source: StartupSource::RegistryRun { hive: "HKCU".into(), wow64: false }, entry_key: Some("App".into()), enabled: true },
        ];
        let rows = merge_by_id(raws, &Config::default());
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].toggle_class, "user"); // HKCU beats HKLM
        assert!(rows[0].enabled); // any-enabled
    }
}
