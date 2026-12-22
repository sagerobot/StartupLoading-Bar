// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
pub mod commands;
pub mod config;
pub mod control;
pub mod detector;
pub mod history;
pub mod icons;
pub mod launch;
pub mod monitor;
pub mod startup_manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    use tauri::Emitter;

    // Yield to the shell: drop to below-normal priority before the WebView2
    // children spawn (they inherit it), so launching during the logon storm
    // doesn't slow the desktop coming up.
    crate::launch::lower_priority();

    // One instance per session: if the app is already running, tell it to show its
    // dashboard and exit. This covers the installer's own shortcut, which starts
    // the app without `--control`.
    if !crate::control::acquire_singleton() {
        crate::control::signal_show();
        return;
    }

    tauri::Builder::default()
        // NOTE: tauri-plugin-single-instance removed — on the fast release
        // startup path it raced and exited the process (code 0) before the
        // overlay rendered. acquire_singleton above does the job instead.
        .plugin(tauri_plugin_opener::init())
        .manage(commands::AppPaths::default())
        .manage(commands::ManagerPaths::default())
        .manage(commands::MonitorState::default())
        .invoke_handler(tauri::generate_handler![
            commands::get_startup_apps,
            commands::get_monitor_state,
            commands::get_icons,
            commands::get_manager_icons,
            commands::get_config,
            commands::set_theme,
            commands::set_fill_feel,
            commands::set_manager_sort,
            commands::set_theme_overrides,
            commands::set_behavior_settings,
            commands::get_autostart_status,
            commands::set_autostart,
            commands::set_startup_name,
            commands::set_startup_hidden,
            commands::open_system_target,
            commands::finish_overlay,
            commands::complete_onboarding,
            commands::preview_overlay,
            startup_manager::list_startup_entries,
            startup_manager::set_startup_enabled
        ])
        .setup(|app| {
            use tauri::Manager;

            let control_mode = std::env::args().any(|a| a == "--control");
            if control_mode {
                crate::control::setup_control(app)?;
                return Ok(());
            }

            // Listen for a show-signal so a second launch (e.g. the Start Menu
            // shortcut) focuses THIS instance.
            crate::control::spawn_show_waiter(app.handle().clone());

            // Show the overlay window ASAP; positioning is shared with the
            // preview command (commands::position_and_show_overlay).
            let bar_enabled = crate::config::Config::load().enabled;
            if bar_enabled {
                if let Some(win) = app.get_webview_window("overlay") {
                    crate::commands::position_and_show_overlay(&win);
                }
            }

            // Off the main (WebView2/STA) thread: self-register for logon launch,
            // then enumerate autostart apps and run the readiness monitor. Keeping
            // this off-thread means registry/schtasks I/O and the COM scheduled-
            // task scan never block window creation.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                let mut cfg = crate::config::Config::load();
                // Live registration is the source of truth. If the onlogon task is
                // present, the app IS starting with Windows regardless of what config
                // last recorded — a disable whose UAC was declined (task deletion needs
                // elevation) can leave the task while config said "off". Force intent
                // back on so we neither lie in the UI nor fight the task next boot.
                // (Only correct task-present → on; do NOT flip to off when nothing is
                // registered yet, or we'd kill the default-on intent before sync lays
                // the Run-key baseline.)
                // Skipped under `tauri dev`: that exe needs the dev server, so
                // registering it for logon would leave a broken overlay.
                if !tauri::is_dev() {
                    if crate::launch::status().task && !cfg.run_at_login {
                        cfg.run_at_login = true;
                        let _ = crate::config::Config::update(|c| c.run_at_login = true);
                    }
                    crate::launch::sync(cfg.run_at_login);
                }

                if !cfg.enabled {
                    // Loading bar disabled: stay resident for the tray, but don't
                    // enumerate apps, run the monitor, or record boot history.
                    crate::commands::leave_overlay(&handle, &cfg);
                    return;
                }

                let candidates = crate::detector::relevance::enumerate_candidates();
                let ids: Vec<String> = candidates.iter().map(|a| a.id.clone()).collect();

                let mut history = crate::history::BootHistory::load();
                let mut confirmed = history.classify(&ids).confirmed;
                // Don't hold a visibly full bar for an app the user hid from it.
                confirmed.retain(|id| !cfg.hidden_apps.contains(id));

                // Opening the app by hand later in the day is not a startup;
                // learning from it would skew the order, times and "usual".
                let is_startup = crate::monitor::measure::is_startup_run();

                let outcome = crate::monitor::run(
                    &candidates,
                    confirmed,
                    crate::monitor::MonitorConfig {
                        usual_secs: if is_startup { history.usual_ready_secs() } else { None },
                        watch_late: is_startup,
                        ..Default::default()
                    },
                    |ev| {
                        handle.state::<commands::MonitorState>().record(&ev);
                        let _ = handle.emit("monitor-event", &ev);
                    },
                );

                if is_startup {
                    history.record_boot(&ids, &outcome.order);
                    history.record_measurements(&outcome.start_offsets, &outcome.impact_scores);
                    history.record_ready(outcome.elapsed_secs as u32);
                    let _ = history.save();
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
