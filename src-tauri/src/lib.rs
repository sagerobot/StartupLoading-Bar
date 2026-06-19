// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
pub mod commands;
pub mod detector;
pub mod icons;
pub mod monitor;

#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    use tauri::Emitter;

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![greet, commands::get_startup_apps])
        .setup(|app| {
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                let expected = crate::detector::enumerate_startup_apps();
                crate::monitor::run(
                    &expected,
                    crate::monitor::MonitorConfig::default(),
                    |ev| {
                        // Forward every monitor event under a single channel name.
                        let _ = handle.emit("monitor-event", &ev);
                    },
                );
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
