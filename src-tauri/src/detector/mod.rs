pub mod cmdline;
pub mod collate;
pub mod folders;
pub mod naming;
pub mod registry;
pub mod types;

pub use types::{ExpectedApp, StartupSource};

/// Enumerate all user-facing autostart apps from supported sources,
/// deduplicated and filtered.
///
/// TEMP: stubbed so the crate compiles (and TDD unit tests for the pure
/// submodules can run) while `registry`/`folders`/`collate` are still being
/// implemented. The real body is restored in Task 9 once those exist:
///   let mut apps = registry::read_run_keys();
///   apps.extend(folders::read_startup_folders());
///   collate::dedup_and_filter(apps)
pub fn enumerate_startup_apps() -> Vec<ExpectedApp> {
    Vec::new()
}
