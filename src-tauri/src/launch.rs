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

/// Register a logon-triggered launch entry, preferring the Task Scheduler and
/// falling back to the HKCU Run registry key if the scheduler requires elevation.
pub fn register() -> std::io::Result<bool> {
    let exe = std::env::current_exe()?;
    let exe_str = exe.to_string_lossy().to_string();

    // Attempt Task Scheduler first (preferred).
    match register_scheduled_task(&exe_str) {
        Ok(true) => return Ok(true),
        // Access denied or any other failure → fall back to Run key.
        _ => {}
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
pub fn sync(run_at_login: bool) {
    let registered = is_registered();
    if run_at_login && !registered {
        let _ = register();
    } else if !run_at_login && registered {
        let _ = unregister();
    }
}

// ---------------------------------------------------------------------------
// Scheduled Task helpers (schtasks.exe)
// ---------------------------------------------------------------------------

fn is_task_registered() -> bool {
    Command::new("schtasks")
        .args(["/query", "/tn", TASK_NAME])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn register_scheduled_task(exe_path: &str) -> std::io::Result<bool> {
    let tr = format!("\"{exe_path}\"");
    let status = Command::new("schtasks")
        .args([
            "/create",
            "/tn",
            TASK_NAME,
            "/tr",
            &tr,
            "/sc",
            "onlogon",
            "/rl",
            "limited",
            "/f",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .status()?;
    Ok(status.success())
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
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(RUN_KEY)
        .and_then(|k| k.get_value::<String, _>(RUN_VALUE))
        .is_ok()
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
