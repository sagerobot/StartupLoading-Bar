use serde::Serialize;

use crate::config::Config;
use crate::detector::enumerate_startup_apps;
use crate::icons::icon_data_url;

#[derive(Serialize)]
pub struct AppView {
    pub id: String,
    pub name: String,
    pub icon: Option<String>, // data URL
}

/// Frontend-facing snapshot of expected apps with icons.
#[tauri::command]
pub fn get_startup_apps() -> Vec<AppView> {
    enumerate_startup_apps()
        .into_iter()
        .map(|a| AppView {
            icon: icon_data_url(&a.exe_path, 32),
            id: a.id,
            name: a.name,
        })
        .collect()
}

/// Expose the persisted app config to the frontend.
#[tauri::command]
pub fn get_config() -> Config {
    Config::load()
}
