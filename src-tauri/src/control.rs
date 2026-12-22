use std::os::windows::process::CommandExt;
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

/// True once the app has committed to running resident in the tray. Gates
/// `prevent_exit` so we never keep a windowless process alive before the tray
/// exists.
static RESIDENT: AtomicBool = AtomicBool::new(false);
/// Set just before an intentional quit so the exit guard lets it through.
static QUITTING: AtomicBool = AtomicBool::new(false);

pub fn mark_resident() {
    RESIDENT.store(true, Ordering::SeqCst);
}
pub fn begin_quit() {
    QUITTING.store(true, Ordering::SeqCst);
}
/// Keep the process alive on the last-window-closed event only while resident
/// and not deliberately quitting.
pub fn should_prevent_exit() -> bool {
    RESIDENT.load(Ordering::SeqCst) && !QUITTING.load(Ordering::SeqCst)
}

use windows::core::HSTRING;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, OpenEventW, SetEvent, WaitForSingleObject, EVENT_MODIFY_STATE,
    INFINITE,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// What the dashboard's X button should do, given persisted settings.
#[derive(Debug, PartialEq, Eq)]
pub enum CloseBehavior {
    /// First run: show the onboarding dialog instead of closing.
    Onboard,
    /// Quit the whole app.
    Exit,
    /// Hide to tray (keep resident).
    Hide,
}

/// Decide the close behavior. Unknown `close_action` values are treated as the
/// safe default (hide), so a hand-edited config never bricks the window.
pub fn close_behavior(onboarded: bool, close_action: &str) -> CloseBehavior {
    if !onboarded {
        CloseBehavior::Onboard
    } else if close_action == "exit" {
        CloseBehavior::Exit
    } else {
        CloseBehavior::Hide
    }
}

/// After the loading bar, should the dashboard window be shown? Always on first
/// run (onboarding); afterward only when `post_boot == "show"`.
pub fn should_show_dashboard(onboarded: bool, post_boot: &str) -> bool {
    !onboarded || post_boot == "show"
}

/// Single-instance guard for this Windows session. Creates a named mutex; if it
/// already exists the app is already running and this launch should hand over to
/// it. Fails open (returns true) on any error.
pub fn acquire_singleton() -> bool {
    unsafe {
        let name = HSTRING::from(r"Local\StartupLoadingBarControl");
        match CreateMutexW(None, true, &name) {
            Ok(handle) => {
                if GetLastError() == ERROR_ALREADY_EXISTS {
                    let _ = CloseHandle(handle);
                    false
                } else {
                    // HANDLE is Copy with no Drop; we deliberately never
                    // CloseHandle on this path, so the OS keeps the named mutex
                    // alive for the process lifetime (single-instance lock).
                    let _ = handle;
                    true
                }
            }
            Err(_) => true,
        }
    }
}

const SHOW_EVENT_NAME: &str = r"Local\StartupLoadingBarShow";

/// Spawn a background thread that owns a named auto-reset event and, each time
/// it is signaled (by a second launch), shows/creates the dashboard
/// on the main thread. The resident instance calls this once.
pub fn spawn_show_waiter(app: tauri::AppHandle) {
    std::thread::spawn(move || unsafe {
        let name = HSTRING::from(SHOW_EVENT_NAME);
        // Auto-reset (false manual-reset), initially nonsignaled.
        let event = match CreateEventW(None, false, false, &name) {
            Ok(h) => h,
            Err(_) => return,
        };
        loop {
            if WaitForSingleObject(event, INFINITE) != WAIT_OBJECT_0 {
                break;
            }
            // Run on THIS waiter thread, not the main thread: showing/creating
            // the dashboard may build a WebView2 window, and `build()` deadlocks
            // if called on the main event-loop thread. Window ops dispatch fine
            // from a worker thread.
            show_or_create_dashboard(&app, true);
        }
    });
}

/// Signal the resident instance to show its dashboard. Returns true if a resident
/// instance's event existed and was signaled.
pub fn signal_show() -> bool {
    unsafe {
        let name = HSTRING::from(SHOW_EVENT_NAME);
        match OpenEventW(EVENT_MODIFY_STATE, false, &name) {
            Ok(handle) => {
                let ok = SetEvent(handle).is_ok();
                let _ = CloseHandle(handle);
                ok
            }
            Err(_) => false,
        }
    }
}

/// Create the Control Center window with the close handler wired in. Does not
/// show onboarding by itself — that is driven by `handle_close_request`.
/// `focused: false` opens it without taking the keyboard from the active window.
pub fn create_dashboard(
    app: &tauri::AppHandle,
    focused: bool,
) -> tauri::Result<tauri::WebviewWindow> {
    let win = WebviewWindowBuilder::new(app, "control", WebviewUrl::App("control.html".into()))
        .title("Startup Loading Bar")
        .inner_size(900.0, 600.0)
        .resizable(true)
        .decorations(false)
        .focused(focused)
        .build()?;

    #[cfg(windows)]
    apply_rounded_corners(&win);

    let app_handle = app.clone();
    let win_for_event = win.clone();
    win.on_window_event(move |event| {
        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            handle_close_request(&app_handle, &win_for_event);
        }
    });
    Ok(win)
}

/// Show the existing dashboard (or create it if it doesn't exist yet). Pass
/// `focus` only when the user asked for it.
pub fn show_or_create_dashboard(app: &tauri::AppHandle, focus: bool) {
    let win = match app.get_webview_window("control") {
        Some(w) => {
            let _ = w.unminimize();
            let _ = w.show();
            w
        }
        None => match create_dashboard(app, focus) {
            Ok(w) => w,
            Err(_) => return,
        },
    };
    if focus {
        let _ = win.set_focus();
    }
}

/// Decide what the dashboard's X button does from persisted settings.
fn handle_close_request(app: &tauri::AppHandle, win: &tauri::WebviewWindow) {
    let cfg = crate::config::Config::load();
    match close_behavior(cfg.onboarded, &cfg.close_action) {
        CloseBehavior::Onboard => {
            let _ = app.emit_to("control", "show-onboarding", ());
        }
        CloseBehavior::Exit => {
            begin_quit();
            app.exit(0);
        }
        CloseBehavior::Hide => {
            let _ = win.hide();
        }
    }
}

/// Become a resident tray app: mark resident, build the tray, and optionally
/// show the dashboard. The caller destroys the overlay afterward (boot path).
pub fn go_resident(app: &tauri::AppHandle, show_dashboard: bool) {
    mark_resident();
    // The tray's menu/click events are delivered on the main message loop, so
    // build it on the main thread (tray build returns immediately — no deadlock).
    // The dashboard WINDOW is the opposite: `build()` blocks until the main loop
    // drives WebView2 creation, so it deadlocks if called on the main thread and
    // must run on a worker. go_resident is therefore always called from a worker
    // thread (see finish_overlay), and only the tray is marshaled to main.
    let app_tray = app.clone();
    let _ = app.run_on_main_thread(move || {
        let _ = build_tray(&app_tray);
    });
    // Unfocused: this appears on its own while the user is already working. If
    // they opened it during the bar it is up already, so leave it alone.
    if show_dashboard && app.get_webview_window("control").is_none() {
        show_or_create_dashboard(app, false);
    }
}

/// Build the Control Center window + tray. The overlay window (auto-created from
/// tauri.conf) is unused in control mode, so destroy it.
pub fn setup_control(app: &tauri::App) -> tauri::Result<()> {
    if !tauri::is_dev() {
        ensure_shortcut();
    }

    if let Some(overlay) = app.get_webview_window("overlay") {
        let _ = overlay.destroy();
    }

    let handle = app.handle();
    mark_resident();
    spawn_show_waiter(handle.clone());
    build_tray(handle)?;
    create_dashboard(handle, true)?; // --control always opens the dashboard
    Ok(())
}

pub fn build_tray(app: &tauri::AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open Control Center", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &quit])?;

    let icon = app
        .default_window_icon()
        .cloned()
        .expect("bundled default window icon");

    TrayIconBuilder::new()
        .icon(icon)
        .tooltip("Startup Loading Bar")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| match event.id.as_ref() {
            // On a worker: creating the window from the event loop deadlocks.
            "open" => {
                let app = app.clone();
                std::thread::spawn(move || show_or_create_dashboard(&app, true));
            }
            "quit" => {
                begin_quit();
                app.exit(0);
            }
            _ => {}
        })
        .build(app)?;
    Ok(())
}

/// Idempotently ensure a Start Menu shortcut launches the Control Center
/// (`<exe> --control`). Best-effort: any failure is ignored.
fn ensure_shortcut() {
    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(_) => return,
    };
    let appdata = match std::env::var("APPDATA") {
        Ok(v) => v,
        Err(_) => return,
    };
    let lnk = format!(
        r"{appdata}\Microsoft\Windows\Start Menu\Programs\Startup Loading Bar.lnk"
    );
    if std::path::Path::new(&lnk).exists() {
        return;
    }
    let ps = format!(
        "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{lnk}'); \
         $s.TargetPath='{exe}'; $s.Arguments='--control'; $s.Save()",
        lnk = lnk.replace('\'', "''"),
        exe = exe.display().to_string().replace('\'', "''")
    );
    let _ = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &ps])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

/// Restore Windows 11 rounded corners on the frameless dashboard. Best-effort:
/// any failure just leaves square corners. Uses the raw HWND so we don't depend
/// on the `windows` crate's type by name.
#[cfg(windows)]
fn apply_rounded_corners(win: &tauri::WebviewWindow) {
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWCP_ROUND: u32 = 2;
    if let Ok(hwnd) = win.hwnd() {
        let pref: u32 = DWMWCP_ROUND;
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd.0 as *mut core::ffi::c_void,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &pref as *const u32 as *const core::ffi::c_void,
                std::mem::size_of::<u32>() as u32,
            );
        }
    }
}

#[cfg(windows)]
#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: *mut core::ffi::c_void,
        attr: u32,
        value: *const core::ffi::c_void,
        size: u32,
    ) -> i32;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_run_always_onboards_on_close() {
        assert_eq!(close_behavior(false, "minimize"), CloseBehavior::Onboard);
        assert_eq!(close_behavior(false, "exit"), CloseBehavior::Onboard);
    }

    #[test]
    fn onboarded_close_action_maps_to_exit_or_hide() {
        assert_eq!(close_behavior(true, "exit"), CloseBehavior::Exit);
        assert_eq!(close_behavior(true, "minimize"), CloseBehavior::Hide);
        assert_eq!(close_behavior(true, "garbage"), CloseBehavior::Hide);
    }

    #[test]
    fn first_run_always_shows_dashboard() {
        assert!(should_show_dashboard(false, "tray"));
        assert!(should_show_dashboard(false, "show"));
    }

    #[test]
    fn onboarded_show_dashboard_follows_post_boot() {
        assert!(should_show_dashboard(true, "show"));
        assert!(!should_show_dashboard(true, "tray"));
        assert!(!should_show_dashboard(true, "garbage"));
    }
}
