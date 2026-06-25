# Startup Manager Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Startup Manager in the Control Center that lists detected autostart entries and lets you rename each (label in the loading bar), hide it from the bar, and enable/disable it in Windows — with anti-cheat and admin entries shown but locked behind a guarded override.

**Architecture:** Rename/hide are config overrides keyed by the app's stable id, applied in the bar's `get_startup_apps`. Enable/disable writes the reversible `StartupApproved` registry flag (the Task-Manager mechanism), HKCU/user-scope only, behind a server-side toggle-class guard (`user` always, `protected` only with `force`, `admin` never). A new `startup_manager` module assembles a manager view (including disabled entries) from the existing detector readers.

**Tech Stack:** Tauri v2 (Rust + WebView2), `winreg` (already a dep), vanilla TypeScript + Vite, Vitest + `cargo test`.

## Global Constraints

- **Manager ids must match the bar's ids.** Reuse the detector's id derivation (`naming::stable_id` of the resolved exe, including the Squirrel resolution in `registry.rs`) so a rename/hide keyed by id lines up with the same app on the bar.
- **Enable/disable = `StartupApproved` write, HKCU/user-scope only**, non-elevated, non-destructive (12-byte `REG_BINARY`, byte0 `0x02`=enabled/`0x03`=disabled). Never delete a Run value or move a `.lnk`.
- **Server-side guard is the real gate.** `set_startup_enabled` re-derives each entry's toggle class itself and allows `user` always, `protected` only with `force == true`, `admin` never. The UI lock is convenience only.
- **Anti-cheat protection is mandatory** (the user runs Vanguard). The protected denylist (`vanguard`, `vgtray`, `vgc`, `riot`, `easyanticheat`, `eac`, `battleye`, `beservice`, `faceit`) blocks toggling unless `force`; the override that sets `force` is session-only UI state (never persisted).
- **Registry-write tests use a scratch HKCU subkey** the test creates and deletes (e.g. `…\Explorer\StartupApproved\__slb_test__`). NEVER write to the real `…\StartupApproved\Run` in a test.
- `Config` has struct-level `#[serde(default)]`; the manual `impl Default` must initialize new fields, and old configs must still load.
- No new dependencies.
- Rust build/tests: `cargo build --manifest-path "src-tauri/Cargo.toml"` / `cargo test --manifest-path "src-tauri/Cargo.toml" --lib`. TS: `npm run build` / `npm test`.
- Release / final check: `npm run tauri build` — **kill any running resident instance first** (`taskkill /F /IM startup-loading-bar.exe`); it locks the exe. Don't pipe the build through `tail`.

---

### Task 1: Rename/hide config overrides + bar wiring

**Files:**
- Modify: `src-tauri/src/config.rs` (fields + Default + tests)
- Modify: `src-tauri/src/commands.rs` (pure `apply_overrides` + test, apply in `get_startup_apps`, two commands)
- Modify: `src-tauri/src/lib.rs` (register commands)

**Interfaces:**
- Produces: `Config.name_overrides: HashMap<String,String>`, `Config.hidden_apps: Vec<String>`; `set_startup_name(id, name)`, `set_startup_hidden(id, hidden)`; pure `apply_overrides`.

- [ ] **Step 1: Add config fields + tests (`config.rs`)**

Ensure `use std::collections::HashMap;` is present (it is, from Phase 2B). Add to the `Config` struct (after `theme_overrides`):

```rust
    /// Per-app loading-bar label overrides: stableId -> custom name.
    pub name_overrides: HashMap<String, String>,
    /// Stable ids hidden from the loading bar (still start in Windows).
    pub hidden_apps: Vec<String>,
```

Initialize both in `impl Default for Config` (after `theme_overrides`):

```rust
            name_overrides: HashMap::new(),
            hidden_apps: Vec::new(),
```

Add tests to the `tests` module:

```rust
    #[test]
    fn round_trips_name_and_hidden() {
        let mut c = Config::default();
        c.name_overrides.insert("c:\\a\\foo.exe".into(), "Foo".into());
        c.hidden_apps.push("c:\\a\\bar.exe".into());
        let s = toml::to_string(&c).unwrap();
        let back: Config = toml::from_str(&s).unwrap();
        assert_eq!(back, c);
    }

    #[test]
    fn old_config_loads_with_empty_name_and_hidden() {
        let back: Config = toml::from_str("theme = \"glass\"").unwrap();
        assert!(back.name_overrides.is_empty());
        assert!(back.hidden_apps.is_empty());
    }
```

- [ ] **Step 2: Run the config tests**

Run: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib config`
Expected: PASS (compiles with the new fields; both tests pass).

- [ ] **Step 3: Add the pure `apply_overrides` helper + test (`commands.rs`)**

Add above the `#[cfg(test)]` module:

```rust
/// Apply per-app loading-bar overrides: rename via `names`, drop entries whose
/// id is in `hidden`. Pure. Order is preserved.
fn apply_overrides(
    apps: Vec<AppView>,
    names: &HashMap<String, String>,
    hidden: &[String],
) -> Vec<AppView> {
    apps.into_iter()
        .filter(|a| !hidden.iter().any(|h| h == &a.id))
        .map(|mut a| {
            if let Some(n) = names.get(&a.id) {
                a.name = n.clone();
            }
            a
        })
        .collect()
}
```

Add a test in the `tests` module:

```rust
    #[test]
    fn apply_overrides_renames_and_hides() {
        let apps = vec![
            AppView { id: "id1".into(), name: "Detected One".into(), provisional: false },
            AppView { id: "id2".into(), name: "Two".into(), provisional: false },
        ];
        let mut names = HashMap::new();
        names.insert("id1".to_string(), "Clean Name".to_string());
        let hidden = vec!["id2".to_string()];
        let out = apply_overrides(apps, &names, &hidden);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].id, "id1");
        assert_eq!(out[0].name, "Clean Name");
    }
```

- [ ] **Step 4: Apply overrides in `get_startup_apps`**

In `commands.rs`, `get_startup_apps` currently returns the predicted-order `Vec<AppView>`. Capture that into a local and pass it through `apply_overrides` with config before returning. Change the final `.collect()` chain so the function ends:

```rust
    let apps: Vec<AppView> = predicted
        .into_iter()
        .filter_map(|id| {
            by_id.remove(&id).map(|a| AppView {
                provisional: confirmation.provisional.contains(&a.id),
                id: a.id,
                name: a.name,
            })
        })
        .collect();

    let cfg = Config::load();
    apply_overrides(apps, &cfg.name_overrides, &cfg.hidden_apps)
```

(`Config` is already imported in `commands.rs`.)

- [ ] **Step 5: Add the rename/hide commands (`commands.rs`)**

```rust
/// Set (or clear, when `name` is empty/whitespace) a per-app loading-bar label.
#[tauri::command]
pub fn set_startup_name(id: String, name: String) -> Result<(), String> {
    let mut cfg = Config::load();
    if name.trim().is_empty() {
        cfg.name_overrides.remove(&id);
    } else {
        cfg.name_overrides.insert(id, name.trim().to_string());
    }
    cfg.save().map_err(|e| e.to_string())
}

/// Hide or show an app on the loading bar (it still starts in Windows).
#[tauri::command]
pub fn set_startup_hidden(id: String, hidden: bool) -> Result<(), String> {
    let mut cfg = Config::load();
    cfg.hidden_apps.retain(|x| x != &id);
    if hidden {
        cfg.hidden_apps.push(id);
    }
    cfg.save().map_err(|e| e.to_string())
}
```

- [ ] **Step 6: Register the commands (`lib.rs`)**

Add to `generate_handler!` (after `commands::set_theme_overrides,`):

```rust
            commands::set_startup_name,
            commands::set_startup_hidden,
```

- [ ] **Step 7: Build + test**

Run: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib` → all pass (config + apply_overrides). `cargo build --manifest-path "src-tauri/Cargo.toml"` → clean.

- [ ] **Step 8: Commit**

```bash
git add src-tauri/src/config.rs src-tauri/src/commands.rs src-tauri/src/lib.rs
git commit -m "feat(startup): rename/hide config overrides applied to the bar"
```

---

### Task 2: Toggle primitives + guarded `StartupApproved` write (TDD)

**Files:**
- Create: `src-tauri/src/startup_manager.rs`
- Modify: `src-tauri/src/lib.rs` (`pub mod startup_manager;`)
- Modify: `src-tauri/src/detector/registry.rs` (make `startup_approved_disabled` + `read_disabled_names` `pub(crate)`)

**Interfaces:**
- Produces: pure `startup_approved_blob(on) -> [u8;12]`, `is_protected(name, exe_path) -> bool`, `toggle_class(&StartupSource, protected) -> &'static str`, `decide_toggle(class, force) -> Result<(),String>`; `write_startup_approved(root, subkey, value_name, on) -> std::io::Result<()>`.

- [ ] **Step 1: Expose the existing parser/reader (`registry.rs`)**

Change `fn startup_approved_disabled` → `pub(crate) fn startup_approved_disabled` and `fn read_disabled_names` → `pub(crate) fn read_disabled_names`. Add the StartupFolder subkey constant near `SA_RUN`:

```rust
pub(crate) const SA_RUN_PUB: &str = SA_RUN;
pub(crate) const SA_RUN32_PUB: &str = SA_RUN32;
pub(crate) const SA_STARTUP_FOLDER: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder";
```

- [ ] **Step 2: Create `startup_manager.rs` with the failing tests**

```rust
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
}
```

- [ ] **Step 3: Run the tests to verify they fail**

Run: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib startup_manager`
Expected: FAIL — `startup_approved_blob`/`is_protected`/`toggle_class`/`decide_toggle` not defined.

- [ ] **Step 4: Implement the primitives (`startup_manager.rs`, above the tests)**

```rust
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
```

Add the module to `lib.rs`: `pub mod startup_manager;` (near the other `pub mod` lines).

- [ ] **Step 5: Run the tests to verify they pass**

Run: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib startup_manager`
Expected: PASS (4 tests).

- [ ] **Step 6: Add the scratch-subkey write round-trip test**

Add to the `tests` module (writes to a dedicated test subkey, never the real Run):

```rust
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
```

Run: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib startup_manager` → PASS (5 tests).

- [ ] **Step 7: Commit**

```bash
git add src-tauri/src/startup_manager.rs src-tauri/src/lib.rs src-tauri/src/detector/registry.rs
git commit -m "feat(startup): toggle primitives + guarded StartupApproved write (scratch-tested)"
```

---

### Task 3: Manager enumeration → `list_startup_entries`

**Files:**
- Modify: `src-tauri/src/detector/types.rs` (`ManagedEntry`)
- Modify: `src-tauri/src/detector/registry.rs` (extract `resolve_run_value`; add `read_run_entries`)
- Modify: `src-tauri/src/detector/folders.rs` (add `read_startup_folder_entries` with StartupApproved state)
- Modify: `src-tauri/src/startup_manager.rs` (`StartupEntry`, `merge_by_id`, `list_startup_entries`)
- Modify: `src-tauri/src/lib.rs` (register `list_startup_entries`)

**Interfaces:**
- Consumes: `read_run_entries`, `read_startup_folder_entries`, `scheduled::read_logon_scheduled_tasks`, `toggle_class`/`is_protected` (Task 2), `Config` overrides (Task 1).
- Produces: `#[tauri::command] list_startup_entries() -> Vec<StartupEntry>`.

- [ ] **Step 1: Add `ManagedEntry` to `detector/types.rs`**

```rust
/// A manageable autostart entry (richer than ExpectedApp): keeps the registry/
/// folder key and live enable state the Startup Manager needs. Includes disabled
/// entries (unlike the bar's enumeration).
#[derive(Debug, Clone)]
pub struct ManagedEntry {
    pub id: String,
    pub detected_name: String,
    pub exe_path: String,
    pub source: StartupSource,
    /// Run value name / `.lnk` filename; None for scheduled tasks.
    pub entry_key: Option<String>,
    pub enabled: bool,
}
```

- [ ] **Step 2: Extract `resolve_run_value` + add `read_run_entries` (`registry.rs`)**

Extract the shared exe resolution (so `read_run_keys` and the new reader agree). Add:

```rust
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
```

(Optionally refactor `read_run_keys`'s inline block to call `resolve_run_value` — same behavior. Not required, but preferred since you're here.)

Add the manager reader (includes disabled; only Run/Run32, not RunOnce):

```rust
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
                detected_name: if value_name.trim().is_empty() {
                    display_name(&exe)
                } else {
                    value_name.trim().to_string()
                },
                exe_path: exe,
                source: StartupSource::RegistryRun { hive: hive.to_string(), wow64 },
                entry_key: Some(value_name),
                enabled,
            });
        }
    }
    out
}
```

- [ ] **Step 3: Add `read_startup_folder_entries` (`folders.rs`)**

At the top add the StartupApproved read for folder entries (value name = the file name). Add:

```rust
/// Startup-folder entries (user + common) for the manager, with enabled state
/// from StartupApproved\StartupFolder (value name = the file name).
pub fn read_startup_folder_entries() -> Vec<crate::detector::types::ManagedEntry> {
    use crate::detector::types::ManagedEntry;
    let disabled = crate::detector::registry::read_disabled_names(
        winreg::enums::HKEY_CURRENT_USER,
        crate::detector::registry::SA_STARTUP_FOLDER,
    );
    let mut out = Vec::new();
    for (dir, common) in startup_dirs() {
        let entries = match fs::read_dir(&dir) {
            Ok(e) => e,
            Err(_) => continue,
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
                out.push(ManagedEntry {
                    id: stable_id(&exe),
                    detected_name: display_name(&exe),
                    exe_path: exe,
                    source: StartupSource::StartupFolder { common },
                    entry_key: Some(file_name),
                    enabled,
                });
            }
        }
    }
    out
}
```

Add `use winreg;` is unnecessary (use the full path as written). Ensure `fs`, `resolve_entry`, `startup_dirs`, `display_name`, `stable_id` are in scope (they are).

- [ ] **Step 4: Add `StartupEntry` + `merge_by_id` + `list_startup_entries` (`startup_manager.rs`)**

```rust
use std::collections::HashMap;
use serde::Serialize;
use crate::config::Config;
use crate::detector::types::ManagedEntry;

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
```

Add a `merge_by_id` test in the `tests` module:

```rust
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
```

- [ ] **Step 5: Register the command (`lib.rs`)**

Add `startup_manager::list_startup_entries,` to `generate_handler!`.

- [ ] **Step 6: Build + test**

Run: `cargo build --manifest-path "src-tauri/Cargo.toml"` → clean.
Run: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib` → all pass (incl. the new merge test).

- [ ] **Step 7: Commit**

```bash
git add src-tauri/src/detector/types.rs src-tauri/src/detector/registry.rs src-tauri/src/detector/folders.rs src-tauri/src/startup_manager.rs src-tauri/src/lib.rs
git commit -m "feat(startup): manager enumeration (list_startup_entries, includes disabled)"
```

---

### Task 4: Guarded `set_startup_enabled` command

**Files:**
- Modify: `src-tauri/src/startup_manager.rs` (`set_startup_enabled` + SA-subkey mapping)
- Modify: `src-tauri/src/lib.rs` (register)

**Interfaces:**
- Consumes: `read_run_entries`/`read_startup_folder_entries` (Task 3), `toggle_class`/`decide_toggle`/`write_startup_approved` (Task 2).
- Produces: `#[tauri::command] set_startup_enabled(id, on, force) -> Result<(), String>`.

- [ ] **Step 1: Add the SA-subkey mapping + command (`startup_manager.rs`)**

```rust
use winreg::enums::HKEY_CURRENT_USER;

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
```

- [ ] **Step 2: Register the command (`lib.rs`)**

Add `startup_manager::set_startup_enabled,` to `generate_handler!`.

- [ ] **Step 3: Build + test**

Run: `cargo build --manifest-path "src-tauri/Cargo.toml"` → clean.
Run: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib` → all pass (no new unit test — the guard logic is covered by `decide_toggle`/`toggle_class` tests in Task 2 and the write by the scratch test; the command is integration, verified in Task 5).

- [ ] **Step 4: Commit**

```bash
git add src-tauri/src/startup_manager.rs src-tauri/src/lib.rs
git commit -m "feat(startup): guarded set_startup_enabled (StartupApproved toggle)"
```

---

### Task 5: Startup Manager UI + end-to-end

**Files:**
- Modify: `control.html` (Startup Manager card)
- Modify: `src/control/control.ts` (render + wire)
- Modify: `src/control/control.css` (rows)

**Interfaces:**
- Consumes: `list_startup_entries`, `set_startup_name`, `set_startup_hidden`, `set_startup_enabled`.

- [ ] **Step 1: Add the Startup Manager card to `control.html`**

After the existing Startup `<section class="card">` (the deep-link buttons), add:

```html
      <section class="card">
        <h2>Startup Manager</h2>
        <p class="muted">Rename or hide entries on the loading bar, or enable/disable them in Windows.</p>
        <label class="sm-override"><input type="checkbox" id="sm-allow-protected" /> Allow toggling protected (anti-cheat) entries</label>
        <div id="sm-list" class="sm-list"></div>
      </section>
```

- [ ] **Step 2: Render + wire the list in `src/control/control.ts`**

Add this block at the end of the file:

```typescript
// ---- Startup Manager ----------------------------------------------------
interface StartupEntry {
  id: string;
  detected_name: string;
  override_name: string | null;
  exe_path: string;
  source_label: string;
  enabled: boolean;
  toggle_class: "user" | "protected" | "admin";
  hidden: boolean;
}

const smList = document.getElementById("sm-list")!;
const smAllowProtected = document.getElementById("sm-allow-protected") as HTMLInputElement;
// Session-only: always starts off (never persisted).
smAllowProtected.checked = false;

async function loadStartupEntries() {
  let entries: StartupEntry[];
  try {
    entries = await invoke<StartupEntry[]>("list_startup_entries");
  } catch (e) {
    console.error("[control] list_startup_entries failed:", e);
    return;
  }
  smList.innerHTML = "";
  for (const e of entries) smList.appendChild(renderEntry(e));
}

function reasonFor(cls: StartupEntry["toggle_class"]): string {
  return cls === "admin" ? "needs admin" : cls === "protected" ? "protected" : "";
}

function renderEntry(e: StartupEntry): HTMLElement {
  const row = document.createElement("div");
  row.className = "sm-row";

  const enable = document.createElement("input");
  enable.type = "checkbox";
  enable.checked = e.enabled;
  const locked = e.toggle_class === "admin" || (e.toggle_class === "protected" && !smAllowProtected.checked);
  enable.disabled = locked;
  enable.title = locked ? reasonFor(e.toggle_class) : "";
  enable.addEventListener("change", () => toggleEntry(e, enable));

  const name = document.createElement("input");
  name.type = "text";
  name.className = "sm-name";
  name.value = e.override_name ?? e.detected_name;
  const commitName = () => {
    const value = name.value === e.detected_name ? "" : name.value;
    invoke("set_startup_name", { id: e.id, name: value }).catch((err) =>
      console.error("[control] set_startup_name failed:", err)
    );
  };
  name.addEventListener("blur", commitName);
  name.addEventListener("keydown", (ev) => { if (ev.key === "Enter") name.blur(); });

  const meta = document.createElement("span");
  meta.className = "sm-meta";
  meta.textContent = locked ? `${e.source_label} · ${reasonFor(e.toggle_class)}` : e.source_label;

  const hide = document.createElement("button");
  hide.className = "sm-hide";
  hide.textContent = e.hidden ? "Show" : "Hide";
  hide.addEventListener("click", () => {
    invoke("set_startup_hidden", { id: e.id, hidden: !e.hidden })
      .then(loadStartupEntries)
      .catch((err) => console.error("[control] set_startup_hidden failed:", err));
  });

  row.append(enable, name, meta, hide);
  if (e.hidden) row.classList.add("sm-hidden");
  return row;
}

async function toggleEntry(e: StartupEntry, checkbox: HTMLInputElement) {
  const turningOff = !checkbox.checked;
  const force = e.toggle_class === "protected";
  if (force && turningOff) {
    const ok = window.confirm(
      `"${e.override_name ?? e.detected_name}" looks like an anti-cheat entry. ` +
      `Disabling it may stop games launching and could risk a ban. Disable anyway?`
    );
    if (!ok) { checkbox.checked = true; return; }
  }
  try {
    await invoke("set_startup_enabled", { id: e.id, on: checkbox.checked, force });
  } catch (err) {
    console.error("[control] set_startup_enabled failed:", err);
  }
  // Re-read so the checkbox reflects the real registry state.
  loadStartupEntries();
}

// Re-render when the protected override flips (locks/unlocks checkboxes).
smAllowProtected.addEventListener("change", loadStartupEntries);

loadStartupEntries();
```

- [ ] **Step 3: Style the rows in `src/control/control.css`**

```css
.sm-override { display: flex; align-items: center; gap: 8px; color: var(--cc-muted); font-size: 13px; margin: 4px 0 12px; }
.sm-list { display: flex; flex-direction: column; gap: 6px; max-height: 320px; overflow-y: auto; }
.sm-row { display: flex; align-items: center; gap: 10px; padding: 6px 8px; border: 1px solid var(--cc-border); border-radius: 8px; }
.sm-row.sm-hidden { opacity: 0.55; }
.sm-name { flex: 1 1 auto; min-width: 0; background: #232b37; color: var(--cc-text); border: 1px solid var(--cc-border); border-radius: 6px; padding: 6px 8px; font: 600 13px "Segoe UI", system-ui, sans-serif; }
.sm-meta { flex: 0 0 auto; color: var(--cc-muted); font-size: 12px; }
.sm-hide { flex: 0 0 auto; }
.sm-row input[type="checkbox"]:disabled { opacity: 0.5; }
```

- [ ] **Step 4: Build**

Run: `npm run build` → tsc + vite clean. `npm test` → green. `cargo test --manifest-path "src-tauri/Cargo.toml" --lib` → green.

- [ ] **Step 5: Release build**

Kill any running resident instance first, then `npm run tauri build` → exit 0; exe produced.

- [ ] **Step 6: Manual end-to-end verification**

Launch `& "src-tauri/target/release/startup-loading-bar.exe" --control` and confirm:
- The **Startup Manager** card lists your real autostart entries with source labels.
- **Rename** an entry (type + Enter/blur) → reboot (or open the demo Preview) shows the custom label on the bar.
- **Hide** an entry → it disappears from the bar; **Show** restores it.
- **Disable** a benign user app → Windows **Task Manager → Startup** shows it disabled; re-enable restores it.
- **Admin** and **protected** rows show a disabled checkbox with the reason; renaming/hiding still works on them.
- Flip **Allow toggling protected** → a protected row's checkbox enables; unchecking it pops the ban-risk confirm; cancel leaves it enabled. Reopen the Control Center → the override is back off.

- [ ] **Step 7: Commit**

```bash
git add control.html src/control/control.ts src/control/control.css
git commit -m "feat(control): Startup Manager UI (rename/hide/enable-disable + protected override)"
```

---

## Self-Review

**Spec coverage (against `2026-06-24-startup-manager-design.md`):**
- Rename (bar label override) + hide → Task 1 (config + `apply_overrides` in `get_startup_apps`) + Task 5 (UI).
- Enable/disable via `StartupApproved` write → Task 2 (`write_startup_approved`, scratch-tested) + Task 4 (command).
- Toggle classes + precedence (admin→protected→user) → Task 2 (`toggle_class` + test).
- Server-side guard (user always / protected with force / admin never) → Task 2 (`decide_toggle`) + Task 4 (re-enumerate + apply).
- Anti-cheat denylist → Task 2 (`is_protected` + test).
- Session-only override + ban-risk confirm → Task 5 (`sm-allow-protected`, `window.confirm`).
- Manager enumeration incl. disabled entries, ids matching the bar → Task 3 (`read_run_entries`/`read_startup_folder_entries` reuse `resolve_run_value`/`stable_id`; merge by id).
- Scratch-subkey registry test (never the real Run) → Task 2 Step 6.
- Out-of-scope (add/remove, reorder, admin/scheduled toggling) → not present. Correct.

**Placeholder scan:** none — every step has concrete code/commands.

**Type consistency:** `ManagedEntry` (types.rs, Task 3) is produced by `read_run_entries`/`read_startup_folder_entries` and consumed by `merge_by_id`/`set_startup_enabled` with identical fields. `StartupEntry` (Task 3) fields match the TS `StartupEntry` interface (Task 5) one-to-one (`id`, `detected_name`, `override_name`, `exe_path`, `source_label`, `enabled`, `toggle_class`, `hidden`). `toggle_class(&StartupSource, bool) -> &'static str`, `is_protected(&str,&str)`, `decide_toggle(&str,bool)`, `startup_approved_blob(bool)`, `write_startup_approved(isize,&str,&str,bool)` signatures are identical between their Task 2 definitions/tests and their Task 3/4 call sites. Command names match between `generate_handler!` and the `invoke(...)` call sites: `set_startup_name`/`set_startup_hidden` (Tasks 1/5), `list_startup_entries` (Tasks 3/5), `set_startup_enabled` (Tasks 4/5). `SA_RUN_PUB`/`SA_RUN32_PUB`/`SA_STARTUP_FOLDER` defined in Task 2 (registry.rs) are used by Task 3 (folders.rs) and Task 4 (`sa_subkey`).
