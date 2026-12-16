//! Project files: settings, keyframes and the source they apply to, so work can be
//! closed and reopened. Saved as JSON (`.dforge`); the source media is referenced by
//! path, not copied.

use crate::timeline::Timeline;
use crate::Settings;
use serde::{Deserialize, Serialize};

pub const FORMAT: &str = "dither-forge-project";
pub const VERSION: u32 = 1;
pub const EXTENSION: &str = "dforge";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SourceKind {
    #[default]
    Image,
    Video,
}

/// Animation of a still image: the timeline runs for `duration` seconds at `fps`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StillAnimation {
    pub duration: f64,
    pub fps: f64,
}

impl Default for StillAnimation {
    fn default() -> Self {
        Self {
            duration: 5.0,
            fps: 30.0,
        }
    }
}

impl StillAnimation {
    pub fn frames(&self) -> u32 {
        (self.duration * self.fps).round().max(1.0) as u32
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Project {
    pub format: String,
    pub version: u32,
    pub name: String,
    /// Path of the source image or video (absolute, or relative to the project file).
    pub source: Option<String>,
    pub source_kind: SourceKind,
    pub settings: Settings,
    pub timeline: Timeline,
    /// Set when a still image is animated.
    pub still_animation: Option<StillAnimation>,
}

impl Default for Project {
    fn default() -> Self {
        Self {
            format: FORMAT.into(),
            version: VERSION,
            name: String::new(),
            source: None,
            source_kind: SourceKind::Image,
            settings: Settings::default(),
            timeline: Timeline::default(),
            still_animation: None,
        }
    }
}

impl Project {
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("project is always serialisable")
    }

    pub fn from_json(s: &str) -> Result<Project, String> {
        let p: Project = serde_json::from_str(s).map_err(|e| e.to_string())?;
        if p.format != FORMAT {
            return Err(format!(
                "not a dither-forge project (format {:?})",
                p.format
            ));
        }
        if p.version > VERSION {
            log::warn!(
                "project version {} is newer than {VERSION}; loading anyway",
                p.version
            );
        }
        Ok(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let mut p = Project {
            name: "Prova".into(),
            source: Some("foto.png".into()),
            still_animation: Some(StillAnimation::default()),
            ..Default::default()
        };
        p.timeline.track_mut("/adjustments/brightness").set(0, -1.0);
        p.timeline
            .track_mut("/adjustments/brightness")
            .set(150, 0.0);
        let back = Project::from_json(&p.to_json()).unwrap();
        assert_eq!(back.to_json(), p.to_json());
        assert_eq!(p.still_animation.unwrap().frames(), 150);
        assert!(Project::from_json("{\"format\":\"x\"}").is_err());
    }
}
