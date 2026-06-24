// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
pub mod commands;
pub mod config;
pub mod control;
pub mod detector;
pub mod history;
pub mod icons;
pub mod launch;
pub mod monitor;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    use tauri::Emitter;

    // Yield to the shell: drop to below-normal priority before the WebView2
    // children spawn (they inherit it), so launching during the logon storm
    // doesn't slow the desktop coming up.
    crate::launch::lower_priority();

    // Control mode: if another instance is already resident, tell it to show its
    // dashboard and exit; otherwise we hold the singleton and become resident.
    let is_control = std::env::args().any(|a| a == "--control");
    if is_control && !crate::control::acquire_singleton() {
        crate::control::signal_show();
        return;
    }

    tauri::Builder::default()
        // NOTE: tauri-plugin-single-instance removed — on the fast release
        // startup path it raced and exited the process (code 0) before the
        // overlay rendered. The overlay is ephemeral, click-through, and (with
        // early launch) started only by the logon Scheduled Task, so
        // single-instance protection isn't needed.
        .plugin(tauri_plugin_opener::init())
        .manage(commands::AppPaths::default())
        .invoke_handler(tauri::generate_handler![
            commands::get_startup_apps,
            commands::get_icons,
            commands::get_config,
            commands::open_system_target,
            commands::finish_overlay,
            commands::complete_onboarding
        ])
        .setup(|app| {
            use tauri::Manager;

            let control_mode = std::env::args().any(|a| a == "--control");
            if control_mode {
                crate::control::setup_control(app)?;
                return Ok(());
            }

            // Show the overlay window ASAP; all heavier work runs off-thread.
            if let Some(win) = app.get_webview_window("overlay") {
                let _ = win.set_ignore_cursor_events(true); // click-through
                if let Ok(Some(monitor)) = win.current_monitor() {
                    // Span the full width of the monitor and pin to its top edge.
                    // The window is transparent + click-through, so the empty area
                    // is invisible; the bar centers within it via CSS and is never
                    // clipped no matter how wide it grows. The bar sits ~50px down
                    // (see #bar `top` in glass.css).
                    let scr = monitor.size();
                    let pos = monitor.position();
                    let _ = win.set_size(tauri::PhysicalSize { width: scr.width, height: 200 });
                    let _ = win.set_position(tauri::PhysicalPosition { x: pos.x, y: pos.y });
                }
                let _ = win.show();
            }

            // Off the main (WebView2/STA) thread: self-register for logon launch,
            // then enumerate autostart apps and run the readiness monitor. Keeping
            // this off-thread means registry/schtasks I/O and the COM scheduled-
            // task scan never block window creation.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                let cfg = crate::config::Config::load();
                crate::launch::sync(cfg.run_at_login);

                let candidates = crate::detector::relevance::enumerate_candidates();
                let ids: Vec<String> = candidates.iter().map(|a| a.id.clone()).collect();

                let mut history = crate::history::BootHistory::load();
                let confirmed = history.classify(&ids).confirmed;

                let outcome = crate::monitor::run(
                    &candidates,
                    confirmed,
                    crate::monitor::MonitorConfig::default(),
                    |ev| {
                        let _ = handle.emit("monitor-event", &ev);
                    },
                );

                history.record_boot(&ids, &outcome.order);
                let _ = history.save();
            });

            // Off the critical path: claim the singleton and listen for a
            // show-signal so the Start Menu shortcut focuses THIS instance
            // instead of starting a second one. (Cheap CreateMutexW — not the
            // single-instance plugin, so it never exits the process.)
            let signal_handle = app.handle().clone();
            std::thread::spawn(move || {
                if crate::control::acquire_singleton() {
                    crate::control::spawn_show_waiter(signal_handle);
                }
            });

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|_app, event| {
            // Keep the tray-resident process alive when the last window closes;
            // an intentional quit sets the QUITTING flag to let the exit through.
            if let tauri::RunEvent::ExitRequested { api, .. } = event {
                if crate::control::should_prevent_exit() {
                    api.prevent_exit();
                }
            }
        });
}
