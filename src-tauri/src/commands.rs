use std::collections::HashMap;
use std::sync::Mutex;

use serde::Serialize;

use crate::config::Config;
use crate::detector::relevance::enumerate_candidates;
use crate::history::BootHistory;
use crate::icons::icons_for;

#[derive(Serialize)]
pub struct AppView {
    pub id: String,
    pub name: String,
    pub provisional: bool,
}

/// id -> exe_path for the current candidate set, so get_icons can extract by id.
#[derive(Default)]
pub struct AppPaths(pub Mutex<HashMap<String, String>>);

/// Candidate apps (no icons — fast first paint), each flagged confirmed/provisional.
#[tauri::command]
pub fn get_startup_apps(paths: tauri::State<AppPaths>) -> Vec<AppView> {
    let candidates = enumerate_candidates();
    let ids: Vec<String> = candidates.iter().map(|a| a.id.clone()).collect();
    let history = BootHistory::load();
    let confirmation = history.classify(&ids);
    let predicted = history.predicted_order(&ids);

    *paths.0.lock().unwrap() =
        candidates.iter().map(|a| (a.id.clone(), a.exe_path.clone())).collect();

    // Reorder candidates to the predicted launch order so the bar starts apps
    // near their eventual positions.
    let mut by_id: HashMap<String, crate::detector::types::ExpectedApp> =
        candidates.into_iter().map(|a| (a.id.clone(), a)).collect();

    predicted
        .into_iter()
        .filter_map(|id| {
            by_id.remove(&id).map(|a| AppView {
                provisional: confirmation.provisional.contains(&a.id),
                id: a.id,
                name: a.name,
            })
        })
        .collect()
}

/// Icons for the requested ids (extracted in parallel). id -> PNG data URL.
#[tauri::command]
pub fn get_icons(ids: Vec<String>, paths: tauri::State<AppPaths>) -> HashMap<String, String> {
    let map = paths.0.lock().unwrap();
    let items: Vec<(String, String)> = ids
        .into_iter()
        .filter_map(|id| map.get(&id).map(|p| (id.clone(), p.clone())))
        .collect();
    drop(map);
    icons_for(&items)
}

#[tauri::command]
pub fn get_config() -> Config {
    Config::load()
}
