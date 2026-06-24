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
}
