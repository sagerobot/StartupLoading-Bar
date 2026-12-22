//! Startup Manager: a manageable view of autostart entries plus the reversible
//! StartupApproved enable/disable write. User-scope (HKCU) only; anti-cheat and
//! admin entries are classified locked.

use std::collections::{HashMap, HashSet};

use serde::Serialize;
use winreg::enums::HKEY_CURRENT_USER;

use crate::config::Config;
use crate::detector::types::{ManagedEntry, StartupSource};

/// Anti-cheat / kernel-protected entries that must never be toggled without an
/// explicit, deliberate override (case-insensitive match on name+path, only at
/// the start of a word so "eac" doesn't lock Peace.exe and "riot" doesn't lock
/// Patriot software).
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
    PROTECTED_TOKENS.iter().any(|t| {
        hay.match_indices(t)
            .any(|(i, _)| !hay[..i].ends_with(|c: char| c.is_alphanumeric()))
    })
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
    /// Averaged "seconds into boot" this app appeared; None if never measured.
    pub avg_start_offset: Option<u32>,
    /// Recent raw start offsets (oldest first) for the hover tooltip.
    pub recent_start_offsets: Vec<u32>,
    /// Averaged relative impact score; None if never measured.
    pub avg_impact: Option<f64>,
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
/// class = the most actionable across this id's entries (user > protected > admin),
/// BUT if any source for the id is "admin"-class the whole row is locked to "admin".
///
/// Locking rule: toggling only the user-scope copy (HKCU Run / user StartupFolder)
/// would not stop an app that ALSO launches from an admin/system source (HKLM Run,
/// common StartupFolder, or a scheduled task). Showing a clickable toggle would be
/// deceptive — the checkbox would bounce back ON on the next read. Lock the row so
/// the UI honestly reflects that the entry requires elevated action to disable.
/// Rename/hide are not gated by class, so they still work on locked rows.
pub(crate) fn merge_by_id(raws: Vec<ManagedEntry>, cfg: &Config) -> Vec<StartupEntry> {
    let mut order: Vec<String> = Vec::new();
    let mut by_id: HashMap<String, StartupEntry> = HashMap::new();
    // Track which ids have at least one non-toggleable (admin/system/scheduled) source.
    // These must be locked regardless of what other, toggleable sources also exist.
    let mut has_admin_source: HashSet<String> = HashSet::new();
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
                avg_start_offset: None,
                recent_start_offsets: Vec::new(),
                avg_impact: None,
            }
        });
        // Different entries can share an exe (two pythonw scripts, two web apps)
        // and are switched together, so the row has to name all of them.
        if !row.detected_name.split(" + ").any(|n| n == r.detected_name) {
            row.detected_name = format!("{} + {}", row.detected_name, r.detected_name);
        }
        row.enabled |= r.enabled;
        if class == "admin" {
            // This source can't be toggled by user-scope writes; flag the id as locked.
            has_admin_source.insert(r.id.clone());
        } else {
            // Only non-admin sources participate in the most-actionable rank-up.
            let rank = |c: &str| match c { "user" => 2, "protected" => 1, _ => 0 };
            if rank(class) > rank(&row.toggle_class) {
                row.toggle_class = class.to_string();
            }
        }
    }
    // Force every id that has ANY admin-class source back to "admin" (locked).
    // A row with mixed sources is still only as controllable as its least-controllable
    // source: disabling HKCU Run does nothing if HKLM Run still fires the app.
    for id in &has_admin_source {
        if let Some(row) = by_id.get_mut(id) {
            row.toggle_class = "admin".to_string();
        }
    }
    order.into_iter().filter_map(|id| by_id.remove(&id)).collect()
}

/// Fill a row's time/impact fields from boot history (looked up by id). A row
/// with no history is cleared to empty so stale values never leak in.
pub(crate) fn attach_history(row: &mut StartupEntry, hist: &crate::history::BootHistory) {
    match hist.entries.get(&row.id) {
        Some(e) => {
            row.avg_start_offset = e.avg_start_offset();
            row.recent_start_offsets = e.start_offsets.clone();
            row.avg_impact = e.avg_impact();
        }
        None => {
            row.avg_start_offset = None;
            row.recent_start_offsets = Vec::new();
            row.avg_impact = None;
        }
    }
}

/// Gather all manageable autostart entries (Run + Startup folders + scheduled
/// logon tasks), deduped by id, with overrides and toggle class applied.
#[tauri::command(async)]
pub fn list_startup_entries(
    manager_paths: tauri::State<crate::commands::ManagerPaths>,
) -> Vec<StartupEntry> {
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
    // Our own entry is managed by Behavior > Start with Windows.
    raws.retain(|r| !crate::detector::relevance::is_self(&r.exe_path));
    let mut rows = merge_by_id(raws, &cfg);
    let hist = crate::history::BootHistory::load();
    for row in &mut rows {
        attach_history(row, &hist);
    }
    *manager_paths.0.lock().unwrap() =
        rows.iter().map(|r| (r.id.clone(), r.exe_path.clone())).collect();
    rows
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
    fn protected_tokens_only_match_at_word_starts() {
        assert!(!is_protected("Peace", r"C:\Program Files\EqualizerAPO\config\Peace.exe"));
        assert!(!is_protected("Viper", r"C:\Program Files\Patriot\Viper RGB\Viper.exe"));
        assert!(is_protected("RiotClientServices", r"C:\Riot Games\Riot Client\RiotClientServices.exe"));
        assert!(is_protected("EACLauncher", r"C:\Game\EACLauncher.exe"));
    }

    #[test]
    fn merge_names_every_entry_a_shared_exe_row_would_toggle() {
        let entry = |name: &str| ManagedEntry {
            id: r"c:\py\pythonw.exe".into(),
            detected_name: name.into(),
            exe_path: r"C:\Py\pythonw.exe".into(),
            source: StartupSource::RegistryRun { hive: "HKCU".into(), wow64: false },
            entry_key: Some(name.into()),
            enabled: true,
        };
        let rows = merge_by_id(vec![entry("Backup"), entry("Logger"), entry("Backup")], &Config::default());
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].detected_name, "Backup + Logger");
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
    fn merge_locks_when_app_also_launches_from_admin_source() {
        // An app present in BOTH HKLM Run (admin, not user-toggleable) AND HKCU Run
        // (user, toggleable) must be LOCKED to "admin". Disabling only the HKCU copy
        // would not stop the app — HKLM still fires it — so the toggle would visually
        // bounce back ON. The row must be locked to reflect the honest state.
        let raws = vec![
            ManagedEntry { id: "id1".into(), detected_name: "App".into(), exe_path: r"c:\a\app.exe".into(), source: StartupSource::RegistryRun { hive: "HKLM".into(), wow64: false }, entry_key: Some("App".into()), enabled: false },
            ManagedEntry { id: "id1".into(), detected_name: "App".into(), exe_path: r"c:\a\app.exe".into(), source: StartupSource::RegistryRun { hive: "HKCU".into(), wow64: false }, entry_key: Some("App".into()), enabled: true },
        ];
        let rows = merge_by_id(raws, &Config::default());
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].toggle_class, "admin"); // locked: admin source present
        assert!(rows[0].enabled); // any-enabled still applies
    }

    #[test]
    fn merge_keeps_user_class_when_all_sources_toggleable() {
        // An app present in multiple user-scope sources (HKCU Run + user StartupFolder)
        // must remain toggleable ("user") because both sources can be written by the
        // user-scope StartupApproved mechanism. No locking should occur.
        let raws = vec![
            ManagedEntry { id: "id2".into(), detected_name: "App2".into(), exe_path: r"c:\b\app2.exe".into(), source: StartupSource::RegistryRun { hive: "HKCU".into(), wow64: false }, entry_key: Some("App2".into()), enabled: false },
            ManagedEntry { id: "id2".into(), detected_name: "App2".into(), exe_path: r"c:\b\app2.exe".into(), source: StartupSource::StartupFolder { common: false }, entry_key: None, enabled: true },
        ];
        let rows = merge_by_id(raws, &Config::default());
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].toggle_class, "user"); // all sources toggleable, no lock
        assert!(rows[0].enabled); // any-enabled
    }

    #[test]
    fn attach_history_fills_time_and_impact_by_id() {
        let mut hist = crate::history::BootHistory::default();
        let e = hist.entries.entry("id1".to_string()).or_default();
        e.start_offsets = vec![40, 36, 38];
        e.impact_scores = vec![10.0, 20.0];
        let mut row = StartupEntry {
            id: "id1".into(), detected_name: "App".into(), override_name: None,
            exe_path: r"c:\a\app.exe".into(), source_label: "Run (HKCU)".into(),
            enabled: true, toggle_class: "user".into(), hidden: false,
            avg_start_offset: None, recent_start_offsets: vec![], avg_impact: None,
        };
        attach_history(&mut row, &hist);
        assert_eq!(row.avg_start_offset, Some(38));
        assert_eq!(row.recent_start_offsets, vec![40, 36, 38]);
        assert_eq!(row.avg_impact, Some(15.0));

        // An id with no history leaves the fields empty.
        let mut row2 = StartupEntry {
            id: "missing".into(), detected_name: "X".into(), override_name: None,
            exe_path: r"c:\x.exe".into(), source_label: "Run (HKCU)".into(),
            enabled: true, toggle_class: "user".into(), hidden: false,
            avg_start_offset: Some(1), recent_start_offsets: vec![9], avg_impact: Some(1.0),
        };
        attach_history(&mut row2, &hist);
        assert_eq!(row2.avg_start_offset, None);
        assert_eq!(row2.recent_start_offsets, Vec::<u32>::new());
        assert_eq!(row2.avg_impact, None);
    }
}
