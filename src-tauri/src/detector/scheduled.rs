use windows::core::{Interface, BSTR, VARIANT};
use windows::Win32::Foundation::{S_OK, VARIANT_BOOL, VARIANT_TRUE};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::TaskScheduler::{
    IActionCollection, IExecAction, IRegisteredTask, ITaskFolder, ITaskService, ITriggerCollection,
    TaskScheduler, TASK_ACTION_EXEC, TASK_TRIGGER_LOGON,
};

use crate::detector::cmdline::{exe_from_command, expand_env, path_is_exe};
use crate::detector::naming::{friendly_name, stable_id};
use crate::detector::types::{ExpectedApp, StartupSource};

/// Enumerate enabled tasks that have a logon trigger and an exec action,
/// returning them as `ExpectedApp` entries. Any COM failure degrades
/// gracefully: a failure during setup yields an empty list, and a failure
/// while walking an individual folder/task is skipped so collection
/// continues. This function never panics.
pub fn read_logon_scheduled_tasks() -> Vec<ExpectedApp> {
    let mut out = Vec::new();
    let _ = with_root_folder(|root| unsafe { walk_folder(root, &mut out) });
    out
}

/// Run `f` with the Task Scheduler's root folder, handling COM init/teardown.
pub(crate) fn with_root_folder<R>(f: impl FnOnce(&ITaskFolder) -> R) -> windows::core::Result<R> {
    unsafe {
        // Initialize COM. S_OK means we actually initialized it on this thread
        // and must pair it with CoUninitialize. S_FALSE / RPC_E_CHANGED_MODE mean
        // it was already initialized (e.g. by Tauri) and we must NOT uninit it.
        // ITaskService is free-threaded, so the apartment model doesn't affect
        // correctness. NOTE for Phase 1C: call this off the WebView2/main thread
        // (WRY initializes that thread as STA) — `enumerate_startup_apps` already
        // runs before/within the monitor's background thread, which is safe.
        let we_initialized = CoInitializeEx(None, COINIT_MULTITHREADED) == S_OK;

        let setup = (|| -> windows::core::Result<ITaskFolder> {
            let service: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_ALL)?;
            // Connect to the local Task Scheduler service as the current user:
            // empty/default VARIANTs select localhost + current user.
            service.Connect(
                &VARIANT::default(),
                &VARIANT::default(),
                &VARIANT::default(),
                &VARIANT::default(),
            )?;
            service.GetFolder(&BSTR::from("\\"))
        })();

        let result = setup.map(|root| f(&root)); // drops the folder before uninit

        // Only release COM if we were the ones who initialized it here.
        if we_initialized {
            CoUninitialize();
        }
        result
    }
}

/// Recursively walk a folder, appending logon-exec apps. Errors at any level
/// are swallowed so a single inaccessible folder/task does not abort the walk.
unsafe fn walk_folder(folder: &ITaskFolder, out: &mut Vec<ExpectedApp>) {
    // Tasks in this folder. Pass 0 (no flags) — we only care about enabled,
    // visible registered tasks. get_Item is 1-based.
    if let Ok(tasks) = folder.GetTasks(0) {
        if let Ok(count) = tasks.Count() {
            for i in 1..=count {
                if let Ok(task) = tasks.get_Item(&VARIANT::from(i)) {
                    if let Some(app) = extract_logon_exec(&task) {
                        out.push(app);
                    }
                }
            }
        }
    }

    // Subfolders (recurse). get_Item is 1-based.
    if let Ok(subfolders) = folder.GetFolders(0) {
        if let Ok(fcount) = subfolders.Count() {
            for i in 1..=fcount {
                if let Ok(sub) = subfolders.get_Item(&VARIANT::from(i)) {
                    walk_folder(&sub, out);
                }
            }
        }
    }
}

/// If the task is enabled, has at least one logon trigger, and has an exec
/// action whose path resolves to a `.exe`, return the corresponding app.
/// Returns `None` on any missing field or COM error.
unsafe fn extract_logon_exec(task: &IRegisteredTask) -> Option<ExpectedApp> {
    if task.Enabled().ok()? != VARIANT_TRUE {
        return None;
    }

    let def = task.Definition().ok()?;

    if !has_logon_trigger(&def.Triggers().ok()?) {
        return None;
    }

    let task_name = task.Name().map(|n| n.to_string()).unwrap_or_default();
    first_exec_app(&def.Actions().ok()?, &task_name)
}

/// True if any trigger in the collection is an enabled logon trigger.
unsafe fn has_logon_trigger(triggers: &ITriggerCollection) -> bool {
    let mut count = 0i32;
    if triggers.Count(&mut count).is_err() {
        return false;
    }
    for i in 1..=count {
        let trg = match triggers.get_Item(i) {
            Ok(t) => t,
            Err(_) => continue,
        };
        let mut ty = Default::default();
        let mut enabled = VARIANT_BOOL::default();
        if trg.Type(&mut ty).is_ok()
            && ty == TASK_TRIGGER_LOGON
            && trg.Enabled(&mut enabled).is_ok()
            && enabled == VARIANT_TRUE
        {
            return true;
        }
    }
    false
}

/// Find the first EXEC action with a `.exe` path and build an `ExpectedApp`.
unsafe fn first_exec_app(actions: &IActionCollection, task_name: &str) -> Option<ExpectedApp> {
    let mut count = 0i32;
    actions.Count(&mut count).ok()?;
    for i in 1..=count {
        let act = match actions.get_Item(i) {
            Ok(a) => a,
            Err(_) => continue,
        };
        let mut ty = Default::default();
        if act.Type(&mut ty).is_err() || ty != TASK_ACTION_EXEC {
            continue;
        }
        let exec: IExecAction = match act.cast() {
            Ok(e) => e,
            Err(_) => continue,
        };
        let mut path = BSTR::default();
        if exec.Path(&mut path).is_err() {
            continue;
        }
        // A task may register a bare/relative exe and rely on its working
        // directory for the real location (e.g. Fan Control's `FanControl.exe`).
        let mut wd = BSTR::default();
        let _ = exec.WorkingDirectory(&mut wd);
        let expanded = expand_env(&path.to_string());
        if let Some(exe) = exe_from_command(&expanded) {
            let exe = resolve_task_exe(&exe, &expand_env(&wd.to_string()));
            if path_is_exe(&exe) {
                return Some(ExpectedApp {
                    id: stable_id(&exe),
                    name: friendly_name(&exe, task_name),
                    exe_path: exe,
                    source: StartupSource::ScheduledTaskLogon,
                });
            }
        }
    }
    None
}

/// Resolve a task action's executable against its working directory. Tasks like
/// Fan Control register a bare/relative exe (e.g. `FanControl.exe`) and rely on
/// the action's WorkingDirectory for the real location; without this the path is
/// relative and fails the on-disk candidate check. Absolute paths and the
/// no-working-directory case are returned unchanged.
fn resolve_task_exe(exe: &str, workdir: &str) -> String {
    let p = exe.trim();
    let wd = workdir.trim().trim_end_matches(['\\', '/']);
    if wd.is_empty() || std::path::Path::new(p).is_absolute() {
        return p.to_string();
    }
    format!("{wd}\\{p}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_relative_task_exe_against_workdir() {
        assert_eq!(
            resolve_task_exe("FanControl.exe", r"C:\Program Files (x86)\FanControl\"),
            r"C:\Program Files (x86)\FanControl\FanControl.exe"
        );
    }

    #[test]
    fn keeps_absolute_task_exe_unchanged() {
        assert_eq!(resolve_task_exe(r"C:\X\app.exe", r"C:\Y"), r"C:\X\app.exe");
    }

    #[test]
    fn keeps_relative_exe_when_no_workdir() {
        assert_eq!(resolve_task_exe("app.exe", ""), "app.exe");
    }

    #[test]
    fn read_logon_scheduled_tasks_does_not_panic_and_returns_wellformed() {
        // Integration: contents vary per machine, but every returned entry
        // must have a non-empty id and an .exe path.
        let apps = read_logon_scheduled_tasks();
        for a in &apps {
            assert!(!a.id.is_empty());
            assert!(a.exe_path.to_lowercase().ends_with(".exe"));
            assert!(!a.name.trim().is_empty());
            assert_eq!(a.source, StartupSource::ScheduledTaskLogon);
        }
    }
}
