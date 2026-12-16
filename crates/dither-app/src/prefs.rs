//! App preferences saved between runs (`<config dir>/prefs.json`).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub logging: bool,
    /// `error`, `warn`, `info`, `debug` or `trace`.
    pub log_level: String,
    pub last_open_dir: Option<PathBuf>,
    /// Accent colour as RGB; None = the default ember orange.
    pub accent: Option<[u8; 3]>,
    /// Interface language; None = follow the system (Italian or English).
    pub language: Option<crate::i18n::Lang>,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            logging: false,
            log_level: "info".into(),
            last_open_dir: None,
            accent: None,
            language: None,
        }
    }
}

fn path() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "dither-forge")
        .map(|d| d.config_dir().join("prefs.json"))
}

impl Prefs {
    pub fn load() -> Self {
        path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(p) = path() else { return };
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(&p, serde_json::to_string_pretty(self).unwrap_or_default()) {
            log::warn!("could not save preferences to {}: {e}", p.display());
        }
    }

    pub fn level(&self) -> Option<log::LevelFilter> {
        self.logging
            .then(|| self.log_level.parse().unwrap_or(log::LevelFilter::Info))
    }
}
