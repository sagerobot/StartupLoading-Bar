use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

/// Build the Control Center window. In control mode the overlay window (auto-
/// created from tauri.conf) is unused, so destroy it to avoid an invisible
/// window keeping the app alive.
pub fn setup_control(app: &tauri::App) -> tauri::Result<()> {
    if let Some(overlay) = app.get_webview_window("overlay") {
        let _ = overlay.destroy();
    }

    WebviewWindowBuilder::new(app, "control", WebviewUrl::App("control.html".into()))
        .title("Startup Loading Bar")
        .inner_size(900.0, 600.0)
        .resizable(true)
        .build()?;

    Ok(())
}
