// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Early-launch management flags are handled here, before the Tauri app (and
    // its single-instance guard) starts, then the process exits.
    if let Some(flag) = std::env::args().nth(1) {
        match flag.as_str() {
            // Elevated workers (invoked via relaunch_elevated under UAC):
            "--install-early-launch" => {
                let _ = startup_loading_bar_lib::launch::install_early_launch();
                return;
            }
            "--uninstall-early-launch" => {
                let _ = startup_loading_bar_lib::launch::uninstall_early_launch();
                return;
            }
            // Non-elevated entry points (trigger UAC, then exit):
            "--request-early-launch" => {
                let _ = startup_loading_bar_lib::launch::relaunch_elevated("--install-early-launch");
                return;
            }
            "--revoke-early-launch" => {
                let _ = startup_loading_bar_lib::launch::relaunch_elevated("--uninstall-early-launch");
                return;
            }
            _ => {}
        }
    }

    startup_loading_bar_lib::run()
}
