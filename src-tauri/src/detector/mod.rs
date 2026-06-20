pub mod cmdline;
pub mod collate;
pub mod folders;
pub mod naming;
pub mod pe;
pub mod registry;
pub mod relevance;
pub mod scheduled;
pub mod types;

pub use types::{ExpectedApp, StartupSource};

/// Enumerate all user-facing autostart apps from supported sources,
/// deduplicated and filtered.
pub fn enumerate_startup_apps() -> Vec<ExpectedApp> {
    let mut apps = registry::read_run_keys();
    apps.extend(folders::read_startup_folders());
    apps.extend(scheduled::read_logon_scheduled_tasks());
    collate::dedup_and_filter(apps)
}
