use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub enabled: bool,
    pub theme: String,
    pub confirmation_linger_secs: u64,
    pub run_at_login: bool,
    pub compression_mode: String,
    /// First-run onboarding has completed (set true after the dialog).
    pub onboarded: bool,
    /// After the loading bar: "show" the dashboard, or stay "tray"-only.
    pub post_boot: String,
    /// Dashboard X-button behavior: "minimize" to tray or "exit" the app.
    pub close_action: String,
    /// Per-theme parameter overrides: themeId -> { paramKey -> value }. Empty by
    /// default; written by the Control Center's Customize panel.
    pub theme_overrides: HashMap<String, HashMap<String, String>>,
    /// Per-app loading-bar label overrides: stableId -> custom name.
    pub name_overrides: HashMap<String, String>,
    /// Stable ids hidden from the loading bar (still start in Windows).
    pub hidden_apps: Vec<String>,
    /// Loading-bar vertical anchor: "top" or "bottom" edge of the placement area.
    pub bar_anchor: String,
    /// Gap in physical px between the anchored edge and the bar.
    pub bar_offset_px: u32,
    /// Placement area: "work-area" (excludes the taskbar) or "full-monitor".
    pub bar_bounds: String,
    /// Loading-bar fill sweep feel: "snappy" | "balanced" | "smooth".
    pub fill_feel: String,
    /// Startup Manager sort: "name" | "time" | "impact".
    pub manager_sort: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            theme: "glass".to_string(),
            confirmation_linger_secs: 5,
            run_at_login: true,
            compression_mode: "current-keeps-name".to_string(),
            onboarded: false,
            post_boot: "show".to_string(),
            close_action: "minimize".to_string(),
            theme_overrides: HashMap::new(),
            name_overrides: HashMap::new(),
            hidden_apps: Vec::new(),
            bar_anchor: "top".to_string(),
            bar_offset_px: 50,
            bar_bounds: "work-area".to_string(),
            fill_feel: "balanced".to_string(),
            manager_sort: "name".to_string(),
        }
    }
}

impl Config {
    pub fn config_path() -> PathBuf {
        let mut dir = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
        dir.push("StartupLoadingBar");
        dir.push("config.toml");
        dir
    }

    /// Load config, falling back to defaults if absent/unreadable/invalid.
    pub fn load() -> Self {
        let path = Self::config_path();
        match std::fs::read_to_string(&path) {
            Ok(s) => toml::from_str(&s).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    /// Persist config, creating the directory if needed.
    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let s = toml::to_string_pretty(self).expect("config serializes");
        std::fs::write(path, s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_sensible() {
        let c = Config::default();
        assert!(c.enabled);
        assert_eq!(c.theme, "glass");
        assert_eq!(c.confirmation_linger_secs, 5);
        assert!(c.run_at_login);
        assert_eq!(c.compression_mode, "current-keeps-name");
    }

    #[test]
    fn new_defaults_are_sensible() {
        let c = Config::default();
        assert!(!c.onboarded);
        assert_eq!(c.post_boot, "show");
        assert_eq!(c.close_action, "minimize");
    }

    #[test]
    fn round_trips_through_toml() {
        let c = Config { confirmation_linger_secs: 9, ..Config::default() };
        let s = toml::to_string(&c).unwrap();
        let back: Config = toml::from_str(&s).unwrap();
        assert_eq!(back, c);
    }

    #[test]
    fn missing_fields_fall_back_to_defaults() {
        // An older/partial config file should still load.
        let back: Config = toml::from_str("theme = \"glass\"").unwrap();
        assert_eq!(back, Config::default());
    }

    #[test]
    fn missing_new_fields_fall_back_to_defaults() {
        // A config written before these fields existed must still load.
        let back: Config = toml::from_str("theme = \"glass\"").unwrap();
        assert!(!back.onboarded);
        assert_eq!(back.post_boot, "show");
        assert_eq!(back.close_action, "minimize");
    }

    #[test]
    fn round_trips_theme_overrides() {
        let mut c = Config::default();
        let mut glass = HashMap::new();
        glass.insert("fill-start".to_string(), "#ff2bd6".to_string());
        c.theme_overrides.insert("glass".to_string(), glass);
        let s = toml::to_string(&c).unwrap();
        let back: Config = toml::from_str(&s).unwrap();
        assert_eq!(back, c);
    }

    #[test]
    fn old_config_loads_with_empty_overrides() {
        // A config written before theme_overrides existed must still load.
        let back: Config = toml::from_str("theme = \"glass\"").unwrap();
        assert!(back.theme_overrides.is_empty());
    }

    #[test]
    fn round_trips_name_and_hidden() {
        let mut c = Config::default();
        c.name_overrides.insert("c:\\a\\foo.exe".into(), "Foo".into());
        c.hidden_apps.push("c:\\a\\bar.exe".into());
        let s = toml::to_string(&c).unwrap();
        let back: Config = toml::from_str(&s).unwrap();
        assert_eq!(back, c);
    }

    #[test]
    fn old_config_loads_with_empty_name_and_hidden() {
        let back: Config = toml::from_str("theme = \"glass\"").unwrap();
        assert!(back.name_overrides.is_empty());
        assert!(back.hidden_apps.is_empty());
    }

    #[test]
    fn placement_defaults_are_sensible() {
        let c = Config::default();
        assert_eq!(c.bar_anchor, "top");
        assert_eq!(c.bar_offset_px, 50);
        assert_eq!(c.bar_bounds, "work-area");
    }

    #[test]
    fn round_trips_placement_fields() {
        let c = Config { bar_anchor: "bottom".into(), bar_offset_px: 24, bar_bounds: "full-monitor".into(), ..Config::default() };
        let s = toml::to_string(&c).unwrap();
        let back: Config = toml::from_str(&s).unwrap();
        assert_eq!(back, c);
    }

    #[test]
    fn old_config_loads_with_placement_defaults() {
        let back: Config = toml::from_str("theme = \"glass\"").unwrap();
        assert_eq!(back.bar_anchor, "top");
        assert_eq!(back.bar_offset_px, 50);
        assert_eq!(back.bar_bounds, "work-area");
    }

    #[test]
    fn fill_feel_defaults_to_balanced() {
        assert_eq!(Config::default().fill_feel, "balanced");
    }

    #[test]
    fn old_config_loads_with_fill_feel_default() {
        let back: Config = toml::from_str("theme = \"glass\"").unwrap();
        assert_eq!(back.fill_feel, "balanced");
    }

    #[test]
    fn manager_sort_defaults_to_name() {
        assert_eq!(Config::default().manager_sort, "name");
    }

    #[test]
    fn old_config_loads_with_manager_sort_default() {
        let back: Config = toml::from_str("theme = \"glass\"").unwrap();
        assert_eq!(back.manager_sort, "name");
    }
}
