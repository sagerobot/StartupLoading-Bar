use std::os::windows::process::CommandExt;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

use windows::core::HSTRING;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Threading::CreateMutexW;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Control-mode single-instance guard. Creates a named mutex; if it already
/// exists another Control Center is running and this launch should abort. Only
/// ever called in control mode, so it cannot affect the boot/overlay path.
/// Fails open (returns true) on any error.
pub fn acquire_singleton() -> bool {
    unsafe {
        let name = HSTRING::from(r"Global\StartupLoadingBarControl");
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

/// Build the Control Center window + tray. The overlay window (auto-created from
/// tauri.conf) is unused in control mode, so destroy it.
pub fn setup_control(app: &tauri::App) -> tauri::Result<()> {
    ensure_shortcut();

    if let Some(overlay) = app.get_webview_window("overlay") {
        let _ = overlay.destroy();
    }

    let win = WebviewWindowBuilder::new(app, "control", WebviewUrl::App("control.html".into()))
        .title("Startup Loading Bar")
        .inner_size(900.0, 600.0)
        .resizable(true)
        .build()?;

    // Close hides to the tray instead of exiting.
    let hidden = win.clone();
    win.on_window_event(move |event| {
        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            let _ = hidden.hide();
        }
    });

    build_tray(app)?;
    Ok(())
}

fn build_tray(app: &tauri::App) -> tauri::Result<()> {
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
            "open" => {
                if let Some(w) = app.get_webview_window("control") {
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }
            "quit" => app.exit(0),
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
        lnk = lnk,
        exe = exe.display()
    );
    let _ = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &ps])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}
