use std::os::windows::process::CommandExt;
use std::process::Command;
use winreg::{enums::HKEY_CURRENT_USER, RegKey};

const TASK_NAME: &str = "StartupLoadingBar";
const RUN_KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "StartupLoadingBar";
/// Suppress the transient console window when spawning schtasks.exe from the
/// (windowed) app. https://learn.microsoft.com/windows/win32/procthread/process-creation-flags
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Is a logon-launch entry already registered (registry run key or task)?
/// Checks the cheap registry key first so the common path never spawns
/// schtasks.exe (which would flash a console on every login).
pub fn is_registered() -> bool {
    is_run_key_registered() || is_task_registered()
}

/// Live autostart registration state: which mechanisms are currently present.
/// `task` is the non-elevated onlogon Scheduled Task (the good, early path);
/// `run_key` is the throttled HKCU Run-key fallback (false if the user switched
/// it off in Task Manager, since Windows then skips it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct AutostartState {
    pub task: bool,
    pub run_key: bool,
}

impl AutostartState {
    /// Semantic autostart level for the UI: "early" (onlogon task — first up at
    /// boot), "late" (Run-key only — Windows throttles it so the overlay shows
    /// up dead last), or "off" (neither).
    pub fn kind(&self) -> &'static str {
        if self.task {
            "early"
        } else if self.run_key {
            "late"
        } else {
            "off"
        }
    }
}

/// Query the live registration state (spawns schtasks once for the task check;
/// suppressed console via CREATE_NO_WINDOW inside `is_task_registered`).
pub fn status() -> AutostartState {
    AutostartState {
        task: is_task_registered(),
        run_key: is_run_key_registered() && !is_run_key_disabled(),
    }
}

/// Undo a Task Manager / Settings "disabled" mark on our Run-key entry. Only for
/// when the user explicitly turns "Start with Windows" on in the app.
pub fn clear_run_key_disabled() {
    if is_run_key_disabled() {
        let _ = crate::startup_manager::write_startup_approved(
            HKEY_CURRENT_USER,
            crate::detector::registry::SA_RUN_PUB,
            RUN_VALUE,
            true,
        );
    }
}

/// Register a logon-triggered launch entry, preferring the Task Scheduler and
/// falling back to the HKCU Run registry key if the scheduler requires elevation.
pub fn register() -> std::io::Result<bool> {
    let exe = std::env::current_exe()?;
    let exe_str = exe.to_string_lossy().to_string();

    // Attempt Task Scheduler first (preferred). Access denied or any other
    // failure → fall back to Run key.
    if register_logon_task(&exe_str, TASK_CREATE_OR_UPDATE).is_ok() {
        return Ok(true);
    }

    register_run_key(&exe_str)
}

/// Remove whatever logon entry exists (task and/or run key).
pub fn unregister() -> std::io::Result<bool> {
    let t = unregister_scheduled_task();
    let r = unregister_run_key();
    // Succeed if either removal succeeded (or there was nothing to remove).
    Ok(t.unwrap_or(false) || r.unwrap_or(false))
}

/// Reconcile the registration state with the desired `run_at_login` flag.
/// When enabled, also keeps a Run-key registration pointed at the CURRENT exe,
/// so moving from a debug build to the installed/release exe updates the path
/// instead of launching a stale one.
pub fn sync(run_at_login: bool) {
    if !run_at_login {
        if is_registered() {
            let _ = unregister();
        }
        return;
    }
    if !is_registered() {
        let _ = register();
        return;
    }
    // Already registered. If it's the Run key, refresh it to this exe if stale.
    if is_run_key_registered() {
        if let Ok(exe) = std::env::current_exe() {
            let exe_str = exe.to_string_lossy().to_string();
            let want = format!("\"{exe_str}\"");
            if run_key_value().as_deref() != Some(want.as_str()) {
                let _ = register_run_key(&exe_str);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Scheduled Task helpers
// ---------------------------------------------------------------------------

/// The logon task definition. Spelled out rather than using `schtasks /create`,
/// whose defaults don't suit a tray app: they skip the task on battery, stop it
/// when a laptop is unplugged, and kill it after 72 hours.
fn logon_task_xml(exe_path: &str) -> String {
    let command = exe_path.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    format!(
        r#"<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Triggers><LogonTrigger><Enabled>true</Enabled></LogonTrigger></Triggers>
  <Principals>
    <Principal id="Author">
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>LeastPrivilege</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
  </Settings>
  <Actions Context="Author"><Exec><Command>"{command}"</Command></Exec></Actions>
</Task>"#
    )
}

/// Register the logon task for the current user. Needs elevation unless `flags`
/// is `TASK_VALIDATE_ONLY`, which checks the definition without saving it.
fn register_logon_task(exe_path: &str, flags: TASK_CREATION) -> windows::core::Result<()> {
    let registered = crate::detector::scheduled::with_root_folder(|root| unsafe {
        root.RegisterTask(
            &BSTR::from(TASK_NAME),
            &BSTR::from(logon_task_xml(exe_path)),
            flags.0,
            &VARIANT::default(), // current user
            &VARIANT::default(),
            TASK_LOGON_INTERACTIVE_TOKEN,
            &VARIANT::default(),
        )
        .map(|_| ())
    })?;
    match registered {
        // Validate-only succeeds without returning a task, which the bindings
        // report as an "error" carrying S_OK.
        Err(e) if e.code().is_ok() => Ok(()),
        other => other,
    }
}

fn is_task_registered() -> bool {
    Command::new("schtasks")
        .args(["/query", "/tn", TASK_NAME])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn unregister_scheduled_task() -> std::io::Result<bool> {
    if !is_task_registered() {
        return Ok(false);
    }
    let status = Command::new("schtasks")
        .args(["/delete", "/tn", TASK_NAME, "/f"])
        .creation_flags(CREATE_NO_WINDOW)
        .status()?;
    Ok(status.success())
}

// ---------------------------------------------------------------------------
// HKCU Run-key helpers (winreg — no elevation required)
// ---------------------------------------------------------------------------

fn is_run_key_registered() -> bool {
    run_key_value().is_some()
}

fn is_run_key_disabled() -> bool {
    crate::detector::registry::read_disabled_names(
        HKEY_CURRENT_USER,
        crate::detector::registry::SA_RUN_PUB,
    )
    .contains(&RUN_VALUE.to_ascii_lowercase())
}

/// The current HKCU Run-key value for our entry, if present.
fn run_key_value() -> Option<String> {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(RUN_KEY)
        .ok()?
        .get_value::<String, _>(RUN_VALUE)
        .ok()
}

fn register_run_key(exe_path: &str) -> std::io::Result<bool> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu.create_subkey(RUN_KEY)?;
    key.set_value(RUN_VALUE, &format!("\"{exe_path}\""))?;
    Ok(true)
}

fn unregister_run_key() -> std::io::Result<bool> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    match hkcu.open_subkey_with_flags(RUN_KEY, winreg::enums::KEY_WRITE) {
        Ok(key) => match key.delete_value(RUN_VALUE) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

// ---------------------------------------------------------------------------
// Early-launch helpers
// ---------------------------------------------------------------------------

use windows::core::{BSTR, HSTRING, VARIANT};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::TaskScheduler::{
    TASK_CREATE_OR_UPDATE, TASK_CREATION, TASK_LOGON_INTERACTIVE_TOKEN,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, SetPriorityClass, BELOW_NORMAL_PRIORITY_CLASS,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_NORMAL;

/// Drop this process to below-normal CPU priority. Child processes (the
/// WebView2/Chromium workers) inherit the priority class, so calling this
/// BEFORE the webview spawns keeps the whole app from starving the shell when
/// it launches during the logon storm.
pub fn lower_priority() {
    unsafe {
        let _ = SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS);
    }
}

/// Create the logon Scheduled Task pointing at the current exe and remove the
/// HKCU Run fallback so we don't double-launch. Creating the task REQUIRES
/// elevation (one UAC prompt), but the task itself runs NON-elevated
/// (LeastPrivilege) — it must not run as admin or it would risk disrupting the
/// shell.
/// It fires around when the shell starts; combined with `lower_priority()` the
/// overlay appears early without slowing the desktop coming up.
/// Returns Ok(true) on success.
pub fn install_early_launch() -> std::io::Result<bool> {
    let exe = std::env::current_exe()?;
    let created = register_logon_task(&exe.to_string_lossy(), TASK_CREATE_OR_UPDATE).is_ok();
    if created {
        let _ = unregister_run_key(); // the task supersedes the Run key
    }
    Ok(created)
}

/// Remove the logon Scheduled Task (REQUIRES elevation). After this, normal
/// `sync(run_at_login)` re-establishes the Run-key fallback on next launch.
pub fn uninstall_early_launch() -> std::io::Result<bool> {
    unregister_scheduled_task()
}

/// Re-launch ourselves elevated to execute `flag` (e.g. "--install-early-launch").
/// Triggers a single UAC prompt. Returns Ok(true) if the elevated process was
/// started (the user may still cancel UAC, which returns Ok(false)).
pub fn relaunch_elevated(flag: &str) -> std::io::Result<bool> {
    let exe = std::env::current_exe()?;
    let exe_w = HSTRING::from(exe.as_os_str());
    let verb = HSTRING::from("runas");
    let params = HSTRING::from(flag);
    let hinst = unsafe {
        ShellExecuteW(HWND::default(), &verb, &exe_w, &params, None, SW_NORMAL)
    };
    // ShellExecuteW returns an HINSTANCE; a value > 32 indicates success.
    Ok(hinst.0 as isize > 32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::TaskScheduler::TASK_VALIDATE_ONLY;

    #[test]
    fn task_scheduler_accepts_our_task_definition() {
        // Validate-only: nothing is registered. The path needs XML escaping.
        register_logon_task(r"C:\Tom & Jerry's\startup-loading-bar.exe", TASK_VALIDATE_ONLY)
            .expect("task definition rejected");
        assert!(register_logon_task("bad\u{1}path", TASK_VALIDATE_ONLY).is_err());
    }

    #[test]
    fn autostart_kind_prefers_task_then_run_key() {
        // Task present → early, regardless of the Run-key.
        assert_eq!(AutostartState { task: true, run_key: true }.kind(), "early");
        assert_eq!(AutostartState { task: true, run_key: false }.kind(), "early");
        // Only the throttled Run-key → late.
        assert_eq!(AutostartState { task: false, run_key: true }.kind(), "late");
        // Neither → off.
        assert_eq!(AutostartState { task: false, run_key: false }.kind(), "off");
    }
}
