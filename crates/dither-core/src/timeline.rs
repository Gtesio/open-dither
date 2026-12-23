//! Animation over time: keyframed parameters and temporal effects for video.
//!
//! A [`Track`] animates one numeric value of [`Settings`], addressed by a JSON pointer
//! into the settings' serialised form (e.g. `/algorithm/strength` or
//! `/effects/0/effect/offset_x`). This keeps the timeline generic: any number in the
//! settings, now or in future versions, can be keyframed without extra code.

use crate::{Image, Settings};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Interp {
    /// Straight lines between keyframes.
    Linear,
    /// Ease in and out (smoothstep).
    #[default]
    Smooth,
    /// Hold each value until the next keyframe.
    Step,
}

impl Interp {
    pub const ALL: [Interp; 3] = [Interp::Linear, Interp::Smooth, Interp::Step];
    pub fn label(self) -> &'static str {
        match self {
            Interp::Linear => "Linear",
            Interp::Smooth => "Smooth",
            Interp::Step => "Step",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Keyframe {
    pub frame: u32,
    pub value: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Track {
    /// JSON pointer into the serialised [`Settings`].
    pub path: String,
    /// Sorted by frame, at most one per frame.
    pub keys: Vec<Keyframe>,
}

impl Track {
    pub fn new(path: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            keys: Vec::new(),
        }
    }

    /// Add or replace the keyframe at `frame`.
    pub fn set(&mut self, frame: u32, value: f64) {
        match self.keys.binary_search_by_key(&frame, |k| k.frame) {
            Ok(i) => self.keys[i].value = value,
            Err(i) => self.keys.insert(i, Keyframe { frame, value }),
        }
    }

    pub fn remove(&mut self, frame: u32) {
        self.keys.retain(|k| k.frame != frame);
    }

    pub fn value_at(&self, frame: f64, interp: Interp) -> Option<f64> {
        let (first, last) = (self.keys.first()?, self.keys.last()?);
        if frame <= first.frame as f64 {
            return Some(first.value);
        }
        if frame >= last.frame as f64 {
            return Some(last.value);
        }
        let i = self.keys.partition_point(|k| (k.frame as f64) <= frame);
        let (a, b) = (self.keys[i - 1], self.keys[i]);
        let t = (frame - a.frame as f64) / (b.frame - a.frame) as f64;
        let t = match interp {
            Interp::Linear => t,
            Interp::Smooth => t * t * (3.0 - 2.0 * t),
            Interp::Step => 0.0,
        };
        Some(a.value + (b.value - a.value) * t)
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Timeline {
    pub tracks: Vec<Track>,
    pub interp: Interp,
    /// Shift the dither pattern every N frames (0 = never). Breaks the "screen door"
    /// look of a static pattern over moving video.
    pub pattern_every: u32,
    /// Advance the seed of glitch effects every N frames (0 = never).
    pub reseed_every: u32,
}

impl Timeline {
    pub fn track(&self, path: &str) -> Option<&Track> {
        self.tracks.iter().find(|t| t.path == path)
    }

    pub fn track_mut(&mut self, path: &str) -> &mut Track {
        if let Some(i) = self.tracks.iter().position(|t| t.path == path) {
            &mut self.tracks[i]
        } else {
            self.tracks.push(Track::new(path));
            self.tracks.last_mut().unwrap()
        }
    }

    pub fn is_empty(&self) -> bool {
        self.tracks.iter().all(|t| t.keys.is_empty())
            && self.pattern_every == 0
            && self.reseed_every == 0
    }

    /// `base` with every animated value set for `frame` (keyframes only). Editors use
    /// this for the values shown at the playhead.
    pub fn apply_tracks(&self, base: &Settings, frame: u32) -> Settings {
        self.evaluate(base, frame, false)
    }

    /// `base` with every animated value set for `frame`, seeds advanced and the frame
    /// passed to animated effects.
    pub fn settings_at(&self, base: &Settings, frame: u32) -> Settings {
        let mut s = self.evaluate(base, frame, true);
        for (i, l) in s.effects.iter_mut().enumerate() {
            match &mut l.effect {
                crate::Effect::TemporalVariation { frame: f, .. } => *f = frame,
                crate::Effect::Snow {
                    frame: f,
                    travel,
                    speed,
                    direction,
                    wind,
                    ..
                } => {
                    *f = frame;
                    *travel = self.snow_travel(i, [*speed, *direction, *wind], frame);
                }
                _ => {}
            }
        }
        s
    }

    /// How far the snow of effect `i` has moved by `frame`, if its motion is keyframed:
    /// the sum of every frame's step, so a change of speed or direction bends the paths
    /// instead of moving the flakes elsewhere. `fixed` stands in for values without keys.
    fn snow_travel(&self, i: usize, fixed: [f32; 3], frame: u32) -> Option<[f32; 2]> {
        let tracks = ["speed", "direction", "wind"].map(|k| {
            self.track(&format!("/effects/{i}/effect/{k}"))
                .filter(|t| !t.keys.is_empty())
        });
        if tracks.iter().all(Option::is_none) {
            return None;
        }
        let mut sum = [0.0; 2];
        for f in 0..frame {
            let [speed, direction, wind] = std::array::from_fn(|k| {
                tracks[k]
                    .and_then(|t| t.value_at(f as f64, self.interp))
                    .map_or(fixed[k], |v| v as f32)
            });
            let step = crate::effects::snow_velocity(speed, direction, wind);
            sum = [sum[0] + step[0], sum[1] + step[1]];
        }
        Some(sum)
    }

    fn evaluate(&self, base: &Settings, frame: u32, reseed: bool) -> Settings {
        if self.is_empty() {
            return base.clone();
        }
        let Ok(v) = serde_json::to_value(base) else {
            return base.clone();
        };
        // JSON doesn't say whether an integer field is signed: write negative values first,
        // and clamp them to 0 if the settings then fail to parse.
        [true, false]
            .into_iter()
            .find_map(|signed| {
                let mut v = v.clone();
                self.write_tracks(&mut v, frame, signed);
                if reseed && self.reseed_every > 0 {
                    reseed_all(&mut v, (frame / self.reseed_every) as u64);
                }
                serde_json::from_value(v).ok()
            })
            .unwrap_or_else(|| base.clone())
    }

    /// Write every track's value at `frame` into `v`.
    fn write_tracks(&self, v: &mut Value, frame: u32, signed: bool) {
        for t in &self.tracks {
            if let (Some(val), Some(slot)) = (
                t.value_at(frame as f64, self.interp),
                v.pointer_mut(&t.path),
            ) {
                *slot = match slot {
                    Value::Number(n) if n.is_i64() || n.is_u64() => {
                        if signed && val < 0.0 {
                            Value::from(val.round() as i64)
                        } else {
                            Value::from(val.round().max(0.0) as u64)
                        }
                    }
                    _ => serde_json::Number::from_f64(val)
                        .map(Value::Number)
                        .unwrap_or(Value::Null),
                };
            }
        }
    }

    /// Process one video frame: animated settings plus temporal effects.
    pub fn process_frame(&self, input: &Image, base: &Settings, frame: u32) -> Image {
        let s = self.settings_at(base, frame);
        if self.pattern_every == 0 {
            return crate::process(input, &s);
        }
        // Move the image under a fixed pattern by a pseudo-random offset (in pixels).
        let step = frame / self.pattern_every;
        let h = step.wrapping_mul(2_654_435_761).rotate_left(13);
        let unit = s.scale.max(1);
        crate::process_offset(input, &s, ((h % 8) * unit, ((h >> 8) % 8) * unit))
    }
}

/// Advance the effect seeds and the ASCII seed (flickering characters) by `step`.
fn reseed_all(v: &mut Value, step: u64) {
    let bump = |n: &mut serde_json::Number| {
        *n = (n.as_u64().unwrap_or(0).wrapping_add(step * 7919) % u32::MAX as u64).into();
    };
    if let Some(Value::Array(effects)) = v.pointer_mut("/effects") {
        for e in effects {
            // A new seed would make the flakes jump instead of fall.
            if e.pointer("/effect/type").is_some_and(|t| t == "Snow") {
                continue;
            }
            if let Some(Value::Number(n)) = e.pointer_mut("/effect/seed") {
                bump(n);
            }
        }
    }
    if let Some(Value::Number(n)) = v.pointer_mut("/ascii/seed") {
        bump(n);
    }
}

/// Numeric values in `settings` that can be keyframed, as JSON pointers.
pub fn animatable(settings: &Settings) -> Vec<String> {
    fn walk(v: &Value, path: String, out: &mut Vec<String>) {
        match v {
            Value::Number(_) => out.push(path),
            Value::Object(m) => {
                for (k, x) in m {
                    // Palettes, charsets, custom shapes and shape choices are data, not
                    // parameters (band sizes and stops are).
                    if matches!(
                        k.as_str(),
                        "palette" | "colors" | "custom" | "shape" | "curve"
                    ) {
                        continue;
                    }
                    walk(x, format!("{path}/{k}"), out);
                }
            }
            Value::Array(a) => {
                for (i, x) in a.iter().enumerate() {
                    walk(x, format!("{path}/{i}"), out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    if let Ok(v) = serde_json::to_value(settings) {
        walk(&v, String::new(), &mut out);
    }
    out
}

/// Read a numeric value of `settings` by JSON pointer.
pub fn get(settings: &Settings, path: &str) -> Option<f64> {
    serde_json::to_value(settings).ok()?.pointer(path)?.as_f64()
}

/// Ready-made animations. Each one adjusts the settings when it needs to (switching to
/// ASCII, adding a glitch effect or a lens flare) and writes its tracks into a timeline,
/// replacing tracks on the same values and keeping the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Template {
    /// Fade in from black.
    Reveal,
    /// ASCII characters lighting up from black.
    AsciiReveal,
    /// Fade out to black at the end.
    FadeOut,
    /// Huge pixels that resolve into the full-resolution dither.
    PixelFocus,
    /// A burst of digital glitches in the middle, with changing seeds.
    GlitchPulse,
    /// ASCII characters scrolling through the image.
    ScrollingText,
    /// A lens flare crossing the frame.
    FlareSweep,
    /// Moves every light layer (aurora, clouds, particles) over time.
    LivingLight,
}

impl Template {
    pub const ALL: [Template; 8] = [
        Template::Reveal,
        Template::AsciiReveal,
        Template::FadeOut,
        Template::PixelFocus,
        Template::GlitchPulse,
        Template::ScrollingText,
        Template::FlareSweep,
        Template::LivingLight,
    ];

    /// Apply to `settings` and `timeline` for an animation of `frames` frames.
    pub fn apply(self, settings: &mut Settings, timeline: &mut Timeline, frames: u32) {
        use crate::effects::{Effect, Layer, Stage};
        use crate::light::{Generator, LightLayer};
        let last = frames.saturating_sub(1).max(1);
        let at = |t: f64| (last as f64 * t).round() as u32;
        let mut keys = |path: &str, ks: &[(u32, f64)]| {
            let t = timeline.track_mut(path);
            t.keys.clear();
            for &(f, v) in ks {
                t.set(f, v);
            }
        };
        match self {
            Template::Reveal => keys("/adjustments/exposure", &[(0, 0.0), (at(0.8), 1.0)]),
            Template::AsciiReveal => {
                settings.mode = crate::Mode::Ascii;
                keys("/adjustments/exposure", &[(0, 0.0), (last, 2.0)]);
            }
            Template::FadeOut => keys("/adjustments/exposure", &[(at(0.7), 1.0), (last, 0.0)]),
            Template::PixelFocus => {
                settings.mode = crate::Mode::Dither;
                keys("/scale", &[(0, 32.0), (at(0.85), 1.0)]);
            }
            Template::GlitchPulse => {
                let i = match settings
                    .effects
                    .iter()
                    .position(|l| matches!(l.effect, Effect::JpegGlitch { .. }))
                {
                    Some(i) => i,
                    None => {
                        let mut l = Layer::new(Effect::JpegGlitch {
                            quality: 15.0,
                            corruption: 0.0,
                            seed: 1,
                            block_shift: 0.0,
                            channel_swap: 0.0,
                            scanline_offset: 0.0,
                            block_scramble: 0.0,
                            interlace: 0.0,
                        });
                        l.stage = Stage::After;
                        settings.effects.push(l);
                        settings.effects.len() - 1
                    }
                };
                let pulse = [(0, 0.0), (at(0.4), 0.0), (at(0.5), 1.0), (at(0.6), 0.0)];
                let scaled = |k: f64| pulse.map(|(f, v)| (f, v * k));
                keys(&format!("/effects/{i}/effect/corruption"), &scaled(0.3));
                keys(&format!("/effects/{i}/effect/block_shift"), &scaled(0.6));
                keys(&format!("/effects/{i}/effect/channel_swap"), &scaled(0.4));
                timeline.reseed_every = 2;
            }
            Template::ScrollingText => {
                settings.mode = crate::Mode::Ascii;
                keys("/ascii/offset", &[(0, 0.0), (last, frames as f64 / 2.0)]);
            }
            Template::FlareSweep => {
                let i = match settings
                    .light
                    .layers
                    .iter()
                    .position(|l| matches!(l.generator, Generator::LensFlare { .. }))
                {
                    Some(i) => i,
                    None => {
                        let g = Generator::all().remove(0);
                        settings.light.layers.push(LightLayer::new(g));
                        settings.light.layers.len() - 1
                    }
                };
                keys(
                    &format!("/light/layers/{i}/generator/x"),
                    &[(0, -0.15), (last, 1.15)],
                );
                keys(
                    &format!("/light/layers/{i}/generator/y"),
                    &[(0, 0.45), (at(0.5), 0.3), (last, 0.45)],
                );
            }
            Template::LivingLight => {
                let secs = frames as f64 / 30.0;
                for (i, l) in settings.light.layers.iter().enumerate() {
                    if matches!(
                        l.generator,
                        Generator::Sky { .. }
                            | Generator::Aurora { .. }
                            | Generator::Particles { .. }
                    ) {
                        keys(
                            &format!("/light/layers/{i}/generator/time"),
                            &[(0, 0.0), (last, secs.max(1.0))],
                        );
                    }
                }
            }
        }
        timeline.tracks.retain(|t| !t.keys.is_empty());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_template_animates_something_valid() {
        for t in Template::ALL {
            let mut s = Settings::default();
            if t == Template::LivingLight {
                s.light.layers.push(crate::light::LightLayer::new(
                    crate::light::Generator::all().remove(2),
                ));
            }
            let mut tl = Timeline::default();
            t.apply(&mut s, &mut tl, 60);
            assert!(!tl.tracks.is_empty(), "{t:?}");
            let base = serde_json::to_value(&s).unwrap();
            for tr in &tl.tracks {
                assert!(base.pointer(&tr.path).is_some(), "{t:?}: {}", tr.path);
            }
            let a = tl.settings_at(&s, 0);
            let b = tl.settings_at(&s, 59);
            assert_ne!(a, b, "{t:?}");
        }
    }
    use crate::effects::{Effect, Layer};
    use crate::Algorithm;

    #[test]
    fn interpolates_keyframes() {
        let mut t = Track::new("/x");
        t.set(10, 1.0);
        t.set(0, 0.0);
        t.set(20, 0.0);
        assert_eq!(t.value_at(-5.0, Interp::Linear), Some(0.0));
        assert_eq!(t.value_at(5.0, Interp::Linear), Some(0.5));
        assert_eq!(t.value_at(5.0, Interp::Step), Some(0.0));
        assert_eq!(t.value_at(10.0, Interp::Smooth), Some(1.0));
        assert_eq!(t.value_at(99.0, Interp::Smooth), Some(0.0));
        t.set(10, 2.0);
        assert_eq!(t.keys.len(), 3);
    }

    #[test]
    fn animates_settings_by_path() {
        let base = Settings::default();
        let paths = animatable(&base);
        assert!(
            paths.contains(&"/algorithm/strength".to_string()),
            "{paths:?}"
        );
        assert!(paths.contains(&"/scale".to_string()));
        let mut tl = Timeline {
            interp: Interp::Linear,
            ..Default::default()
        };
        let tr = tl.track_mut("/algorithm/strength");
        tr.set(0, 0.0);
        tr.set(10, 1.0);
        let s = tl.track_mut("/scale");
        s.set(0, 1.0);
        s.set(10, 4.0);
        let at5 = tl.settings_at(&base, 5);
        match at5.algorithm {
            Algorithm::ErrorDiffusion { strength, .. } => assert!((strength - 0.5).abs() < 1e-6),
            _ => panic!(),
        }
        assert_eq!(at5.scale, 3); // 2.5 rounds to 3 for integers
        assert_eq!(get(&at5, "/scale"), Some(3.0));
    }

    #[test]
    fn temporal_effects_keep_size_and_change_frames() {
        let mut base = Settings {
            algorithm: Algorithm::Ordered {
                matrix: crate::dither::Matrix::Bayer8,
                spread: 128.0,
            },
            ..Default::default()
        };
        base.effects.push(Layer::new(Effect::RowShift {
            max_shift: 0.1,
            probability: 0.5,
            band: 4,
            seed: 1,
        }));
        let tl = Timeline {
            pattern_every: 1,
            reseed_every: 1,
            ..Default::default()
        };
        let img = Image::new(40, 30, [100, 120, 140, 255]);
        let a = tl.process_frame(&img, &base, 0);
        let b = tl.process_frame(&img, &base, 3);
        assert_eq!((a.width(), a.height()), (40, 30));
        assert_ne!(a, b);
        let s = tl.settings_at(&base, 2);
        assert_ne!(s.effects, base.effects);
    }

    #[test]
    fn snow_gets_the_frame_but_keeps_its_seed() {
        let mut base = Settings::default();
        let snow = Effect::all()
            .into_iter()
            .find(|e| matches!(e, Effect::Snow { .. }))
            .unwrap();
        base.effects.push(Layer::new(snow));
        let tl = Timeline {
            reseed_every: 1,
            ..Default::default()
        };
        match tl.settings_at(&base, 7).effects[0].effect {
            Effect::Snow { frame, seed, .. } => assert_eq!((frame, seed), (7, 1)),
            _ => panic!(),
        }
    }

    #[test]
    fn keyframed_snow_turns_around_without_jumping() {
        let mut base = Settings::default();
        base.effects.push(Layer::new(Effect::all().pop().unwrap()));
        let mut tl = Timeline {
            interp: Interp::Linear,
            ..Default::default()
        };
        let travel = |tl: &Timeline, f| match tl.settings_at(&base, f).effects[0].effect {
            Effect::Snow { travel, .. } => travel,
            _ => panic!("snow is the last effect"),
        };
        assert_eq!(travel(&tl, 9), None);
        let tr = tl.track_mut("/effects/0/effect/direction");
        tr.set(0, 0.0);
        tr.set(100, 180.0);
        let y = |f| travel(&tl, f).unwrap()[1];
        assert!(y(50) > 0.0);
        assert!((y(101) - y(1)).abs() < 2.0, "back up again: {}", y(101));
        for f in 0..120 {
            assert!((y(f + 1) - y(f)).abs() <= 1.51, "frame {f}");
        }
    }

    #[test]
    fn animates_signed_integers_below_zero() {
        let mut base = Settings::default();
        let glow = Effect::all()
            .into_iter()
            .find(|e| matches!(e, Effect::NeoGlow { .. }))
            .unwrap();
        base.effects.push(Layer::new(glow));
        let mut tl = Timeline::default();
        let tr = tl.track_mut("/effects/0/effect/offset");
        tr.set(0, -20.0);
        tr.set(10, 20.0);
        assert_eq!(
            get(&tl.settings_at(&base, 0), "/effects/0/effect/offset"),
            Some(-20.0)
        );
        // Unsigned values still clamp to 0 instead of discarding the frame.
        let s = tl.track_mut("/scale");
        s.set(0, -3.0);
        let at0 = tl.settings_at(&base, 0);
        assert_eq!(at0.scale, 0);
        assert_eq!(get(&at0, "/effects/0/effect/offset"), Some(0.0));
    }
}
