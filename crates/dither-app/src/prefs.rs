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
    /// Reopen the work of the last run at start (it is always saved, see `autosave`).
    pub reopen_last: bool,
    /// Accent colour as RGB; None = the default ember orange.
    pub accent: Option<[u8; 3]>,
    /// Interface language; None = follow the system (Italian or English).
    pub language: Option<crate::i18n::Lang>,
    /// Algorithm browser: favourite and recently picked entries (catalogue keys).
    pub favorite_algorithms: Vec<String>,
    pub recent_algorithms: Vec<String>,
    /// Width of the inspector panel, in points.
    pub inspector_width: Option<f32>,
    /// Video: dither preview frames ahead of time and keep them in memory.
    pub preview_cache: bool,
    /// Memory the preview cache may use, in MB.
    pub preview_cache_mb: u32,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            logging: false,
            log_level: "info".into(),
            last_open_dir: None,
            reopen_last: true,
            accent: None,
            language: None,
            favorite_algorithms: Vec::new(),
            recent_algorithms: Vec::new(),
            inspector_width: None,
            preview_cache: true,
            preview_cache_mb: 1024,
        }
    }
}

fn path() -> Option<PathBuf> {
    crate::logging::config_dir().map(|d| d.join("prefs.json"))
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
