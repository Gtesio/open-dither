//! Presets: a named, versioned snapshot of [`Settings`] saved as JSON. Disabled
//! effects are kept with their parameters, so loading restores the stack exactly.

use crate::Settings;
use serde::{Deserialize, Serialize};

pub const FORMAT: &str = "dither-forge-preset";
pub const VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub format: String,
    pub version: u32,
    pub name: String,
    pub settings: Settings,
}

impl Preset {
    pub fn new(name: impl Into<String>, settings: Settings) -> Self {
        Self {
            format: FORMAT.into(),
            version: VERSION,
            name: name.into(),
            settings,
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("preset is always serialisable")
    }

    /// Parse a preset. Unknown fields are ignored and missing ones take their defaults,
    /// so presets from older and newer versions load as well as they can.
    pub fn from_json(s: &str) -> Result<Preset, String> {
        let p: Preset = serde_json::from_str(s).map_err(|e| e.to_string())?;
        check_header("preset", &p.format, p.version, FORMAT, VERSION)?;
        Ok(p)
    }
}

/// Reject a file of another format; accept newer versions with a warning.
pub(crate) fn check_header(
    kind: &str,
    format: &str,
    version: u32,
    expected: &str,
    current: u32,
) -> Result<(), String> {
    if format != expected {
        return Err(format!("not a dither-forge {kind} (format {format:?})"));
    }
    if version > current {
        log::warn!("{kind} version {version} is newer than {current}; loading anyway");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Algorithm, Effect, Layer, Palette};

    #[test]
    fn roundtrip_keeps_disabled_effects() {
        let mut s = Settings {
            algorithm: Algorithm::all()[20].clone(),
            palette: Palette::builtins()[4].clone(),
            scale: 3,
            ..Default::default()
        };
        s.adjustments.contrast = 0.3;
        let mut off = Layer::new(Effect::all()[2].clone());
        off.enabled = false;
        s.effects = vec![Layer::new(Effect::all()[0].clone()), off];
        let p = Preset::new("Test", s);
        let back = Preset::from_json(&p.to_json()).unwrap();
        assert_eq!(back.settings.algorithm, p.settings.algorithm);
        assert_eq!(back.settings.effects, p.settings.effects);
        assert_eq!(back.settings.palette.colors, p.settings.palette.colors);
        assert_eq!(back.settings.scale, 3);
    }

    #[test]
    fn missing_fields_take_defaults_and_foreign_files_are_rejected() {
        let minimal = r#"{"format": "dither-forge-preset", "version": 1, "name": "x", "settings": {"scale": 2}}"#;
        let p = Preset::from_json(minimal).unwrap();
        assert_eq!(p.settings.scale, 2);
        assert_eq!(p.settings.algorithm, Algorithm::default());
        assert!(Preset::from_json(
            r#"{"format": "other", "version": 1, "name": "x", "settings": {}}"#
        )
        .is_err());
    }
}
