pub mod cmdline;
pub mod collate;
pub mod folders;
pub mod naming;
pub mod registry;
pub mod types;

pub use types::{ExpectedApp, StartupSource};

/// Enumerate all user-facing autostart apps from supported sources,
/// deduplicated and filtered. Implemented in Task 7.
pub fn enumerate_startup_apps() -> Vec<ExpectedApp> {
    let mut apps = registry::read_run_keys();
    apps.extend(folders::read_startup_folders());
    collate::dedup_and_filter(apps)
}
