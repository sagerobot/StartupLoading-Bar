use serde::Serialize;

/// Where an autostart entry was discovered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum StartupSource {
    /// HKCU/HKLM ...\Run  (wow64 = the WOW6432Node 32-bit view)
    RegistryRun { hive: String, wow64: bool },
    /// HKCU/HKLM ...\RunOnce
    RegistryRunOnce { hive: String, wow64: bool },
    /// Startup folder (common = all-users ProgramData folder)
    StartupFolder { common: bool },
    /// A Task Scheduler task with a logon trigger.
    ScheduledTaskLogon,
}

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

/// A program we expect to launch at login.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExpectedApp {
    /// Stable identity: normalized (lowercased) exe path.
    /// CONTRACT: must equal `naming::stable_id(exe_path)` — `monitor::match_running`
    /// relies on this to match a running process's path to an expected app.
    pub id: String,
    /// Human-friendly display name.
    pub name: String,
    /// Best-effort resolved absolute path to the target executable.
    pub exe_path: String,
    /// The source this entry came from.
    pub source: StartupSource,
}
