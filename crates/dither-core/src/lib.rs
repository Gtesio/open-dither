//! # dither-core
//!
//! The engine behind dither-forge. It has **no GUI dependency**: everything works on
//! plain RGBA8 buffers ([`Image`]) so the same code can be driven by the egui app,
//! a CLI, or another host such as Godot (through a `godot-rust`/GDExtension wrapper).
//!
//! [`process`] runs the whole pipeline, described by [`Settings`] (serialisable, so it
//! can be saved as a preset).

pub mod adjust;
pub mod ascii;
pub mod color;
#[cfg(feature = "serde")]
pub mod compat;
pub mod dither;
pub mod effects;
pub mod export;
pub mod image;
#[cfg(feature = "io")]
pub mod io;
pub mod light;
pub mod lut;
mod noise;
pub mod palette;
pub mod palette_edit;
#[cfg(feature = "serde")]
pub mod preset;
#[cfg(feature = "serde")]
pub mod project;
pub mod remap;
pub mod shapes;
#[cfg(feature = "serde")]
pub mod timeline;

pub use crate::image::Image;
pub use adjust::Adjustments;
pub use ascii::AsciiSettings;
pub use color::ColorMetric;
pub use dither::Algorithm;
pub use effects::{Effect, Layer, Stage};
pub use light::LightSettings;
pub use lut::{Interpolation, Lut};
pub use palette::{Palette, Rgb};
pub use remap::Remap;
pub use shapes::ShapeSettings;

/// What the last stage of the pipeline draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Mode {
    /// A dithering algorithm ([`Settings::algorithm`]).
    #[default]
    Dither,
    /// Characters ([`Settings::ascii`]).
    Ascii,
    /// Shapes per brightness band ([`Settings::shapes`]).
    Shapes,
    /// No dithering: the adjusted image with its effects and light layers, for clean renders.
    Clean,
}

/// Pipeline steps switched off (bypassed) without losing their settings. All off by
/// default, so files written before this existed load unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct Bypass {
    pub adjustments: bool,
    pub light: bool,
    /// The dither / ASCII / shapes stage: the image passes through as in [`Mode::Clean`].
    pub render: bool,
    /// Colour replacements ([`Settings::remap`]).
    pub remap: bool,
}

impl Bypass {
    pub fn is_none(&self) -> bool {
        *self == Self::default()
    }
}

/// Everything needed to turn an input image into a dithered one.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct Settings {
    pub adjustments: Adjustments,
    pub algorithm: Algorithm,
    pub palette: Palette,
    pub metric: ColorMetric,
    /// Palette order sets the tones: colour 1 takes the darkest band of the image, the
    /// last colour the lightest, in equal bands. Off: each pixel takes its nearest colour.
    pub ordered_tones: bool,
    /// Band edges for ordered tones, as grey levels 0..=1: one fewer than colours, rising.
    /// Empty (or the wrong length) means equal bands.
    pub tone_cuts: Vec<f32>,
    /// Replacements for palette colours in the finished image.
    pub remap: Remap,
    /// Pixel size of the dither: the image is processed at `1/scale` resolution and
    /// scaled back up with nearest-neighbour, giving chunky pixels.
    pub scale: u32,
    /// Effect stack, applied in order (see [`effects::Stage`]).
    pub effects: Vec<Layer>,
    pub mode: Mode,
    pub ascii: AsciiSettings,
    pub shapes: ShapeSettings,
    /// Generated light layers (lens flares, sky, aurora, particles, pictures).
    pub light: LightSettings,
    /// Steps switched off in the chain panel.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Bypass::is_none"))]
    pub bypass: Bypass,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            adjustments: Adjustments::default(),
            algorithm: Algorithm::default(),
            palette: Palette::black_white(),
            metric: ColorMetric::default(),
            ordered_tones: false,
            tone_cuts: Vec::new(),
            remap: Remap::default(),
            scale: 1,
            effects: Vec::new(),
            mode: Mode::Dither,
            ascii: AsciiSettings::default(),
            shapes: ShapeSettings::default(),
            light: LightSettings::default(),
            bypass: Bypass::default(),
        }
    }
}

impl Settings {
    /// The mode the pipeline really runs: [`Mode::Clean`] while the render step is bypassed.
    pub fn active_mode(&self) -> Mode {
        if self.bypass.render {
            Mode::Clean
        } else {
            self.mode
        }
    }
}

/// Run the full pipeline on `input` and return a new image of the same size:
/// adjustments → "before" light and effects → dither / ASCII / shapes → upscale →
/// "after" light and effects.
pub fn process(input: &Image, settings: &Settings) -> Image {
    process_offset(input, settings, (0, 0))
}

/// [`process`] with the dither / ASCII / shapes stage moved by `offset` pixels against the
/// image (the image moves under a fixed pattern); everything else stays in place.
pub(crate) fn process_offset(input: &Image, settings: &Settings, offset: (u32, u32)) -> Image {
    let start = std::time::Instant::now();
    let scale = effective_scale(settings);
    let work = prepare(input, settings);
    let (dx, dy) = (offset.0 / scale, offset.1 / scale);
    let mut out = if dx == 0 && dy == 0 {
        render(work, settings)
    } else {
        render(work.pad_top_left(dx, dy), settings).crop(dx, dy, work.width(), work.height())
    };
    if scale > 1 {
        out = out.upscale_nearest(scale, input.width(), input.height());
    }
    if !settings.bypass.light {
        settings.light.apply_stage(Stage::After, &mut out);
    }
    effects::apply_stage(&settings.effects, Stage::After, &mut out);
    log::debug!(
        "processed {}x{} with {} (scale {scale}, {} effects) in {:?}",
        input.width(),
        input.height(),
        match settings.active_mode() {
            Mode::Dither => settings.algorithm.label(),
            Mode::Ascii => "ASCII".into(),
            Mode::Shapes => "shapes".into(),
            Mode::Clean => "no dither".into(),
        },
        settings.effects.iter().filter(|l| l.enabled).count(),
        start.elapsed()
    );
    out
}

/// Pixel scale used by the pipeline: ASCII and shapes have their own cell size.
pub(crate) fn effective_scale(settings: &Settings) -> u32 {
    match settings.active_mode() {
        Mode::Dither => settings.scale.max(1),
        Mode::Ascii | Mode::Shapes | Mode::Clean => 1,
    }
}

/// Adjustments and "before" effects, at `1/scale` resolution.
fn prepare(input: &Image, settings: &Settings) -> Image {
    let scale = effective_scale(settings);
    let mut work = if scale > 1 {
        input.downscale(scale)
    } else {
        input.clone()
    };
    if !settings.bypass.adjustments {
        settings.adjustments.apply(&mut work);
    }
    if !settings.bypass.light {
        settings.light.apply_stage(Stage::Before, &mut work);
    }
    effects::apply_stage(&settings.effects, Stage::Before, &mut work);
    work
}

/// The processed image at `1/scale` resolution (one pixel per dither cell), before the
/// "after" effects. Used for vector export.
pub fn process_cells(input: &Image, settings: &Settings) -> Image {
    render(prepare(input, settings), settings)
}

/// The dither / ASCII / shapes stage on an already prepared image.
fn render(mut work: Image, settings: &Settings) -> Image {
    // Ordered tones: dither against a grey ramp (one level per colour), then swap each
    // grey for the palette colour at the same position.
    let ramp = (settings.ordered_tones && settings.palette.colors.len() > 1)
        .then(|| Palette::greyscale(settings.palette.colors.len()));
    if ramp.is_some() {
        apply_tone_cuts(
            &mut work,
            &settings.tone_cuts,
            settings.palette.colors.len(),
        );
    }
    let (palette, metric) = match &ramp {
        Some(r) => (r, ColorMetric::Rgb),
        None => (&settings.palette, settings.metric),
    };
    // ASCII and shapes blend their edges, so they take the opacity while drawing; dithers
    // give exact palette colours and are faded afterwards.
    let remap = (!settings.bypass.remap).then_some(&settings.remap);
    let alpha = |c: Rgb| remap.map_or(255, |r| r.alpha_of(palette, c));
    let mut out = match settings.active_mode() {
        Mode::Dither => settings.algorithm.apply(&work, palette, metric),
        Mode::Ascii => ascii::convert(&work, &settings.ascii, palette, metric).render_faded(
            work.width(),
            work.height(),
            &alpha,
        ),
        Mode::Shapes => shapes::render_faded(&work, &settings.shapes, palette, metric, &alpha),
        Mode::Clean => return work,
    };
    if let Some(r) = &ramp {
        let swap: std::collections::HashMap<u8, Rgb> = r
            .colors
            .iter()
            .zip(&settings.palette.colors)
            .map(|(g, c)| (g.0, *c))
            .collect();
        for p in out.pixels_mut() {
            if let Some(c) = swap.get(&p[0]).filter(|_| p[0] == p[1] && p[1] == p[2]) {
                p[..3].copy_from_slice(&[c.0, c.1, c.2]);
            }
        }
    }
    if let Some(r) = remap {
        if settings.active_mode() == Mode::Dither {
            r.fade(&settings.palette, &mut out);
        }
        r.apply(&settings.palette, &mut out);
    }
    out
}

/// Default band edges for `n` colours: equal bands.
pub fn equal_tone_cuts(n: usize) -> Vec<f32> {
    (0..n.saturating_sub(1))
        .map(|k| (k as f32 + 0.5) / (n - 1) as f32)
        .collect()
}

/// Stretch the tones so that the band edges `cuts` land on the equal-band edges.
fn apply_tone_cuts(img: &mut Image, cuts: &[f32], n: usize) {
    let equal = equal_tone_cuts(n);
    if cuts.len() != equal.len() || cuts == equal.as_slice() {
        return;
    }
    let mut from = vec![0.0f32];
    let mut to = vec![0.0f32];
    for (c, e) in cuts.iter().zip(&equal) {
        from.push(*c);
        to.push(*e);
    }
    from.push(1.0);
    to.push(1.0);
    let lut: Vec<u8> = (0..256)
        .map(|v| {
            let x = v as f32 / 255.0;
            let k = from
                .iter()
                .rposition(|f| *f <= x)
                .unwrap_or(0)
                .min(from.len() - 2);
            let span = (from[k + 1] - from[k]).max(1e-6);
            let y = to[k] + (to[k + 1] - to[k]) * ((x - from[k]) / span).clamp(0.0, 1.0);
            (y * 255.0).round() as u8
        })
        .collect();
    for p in img.pixels_mut() {
        for c in &mut p[..3] {
            *c = lut[*c as usize];
        }
    }
}

/// The ASCII art for `input` (adjustments and "before" effects applied), for text export.
pub fn ascii_art(input: &Image, settings: &Settings) -> ascii::AsciiArt {
    let mut s = settings.clone();
    s.mode = Mode::Ascii;
    s.bypass.render = false;
    let work = prepare(input, &s);
    ascii::convert(&work, &s.ascii, &s.palette, s.metric)
}

#[cfg(test)]
mod bypass_tests {
    use super::*;

    #[test]
    fn bypassed_steps_are_skipped_and_kept() {
        let mut img = Image::new(4, 1, [0, 0, 0, 255]);
        for x in 0..4 {
            img.set(x, 0, [100, 100, 100, 255]);
        }
        let mut s = Settings::default();
        s.adjustments.invert = true;
        let on = process(&img, &s);
        s.bypass.adjustments = true;
        let off = process(&img, &s);
        assert_ne!(on, off);
        // Render bypassed: the grey passes through untouched.
        s.bypass.render = true;
        assert_eq!(process(&img, &s).get(0, 0), [100, 100, 100, 255]);
        assert_eq!(s.mode, Mode::Dither);
    }

    #[cfg(feature = "serde")]
    #[test]
    fn old_files_load_without_bypass() {
        let json = serde_json::to_string(&Settings::default()).unwrap();
        assert!(!json.contains("bypass"));
        let back: Settings = serde_json::from_str(&json).unwrap();
        assert!(back.bypass.is_none());
    }
}

#[cfg(test)]
mod ordered_tones_tests {
    use super::*;

    #[test]
    fn palette_order_decides_the_tone_bands() {
        let mut img = Image::new(3, 1, [0, 0, 0, 255]);
        for (x, v) in [10u8, 128, 245].into_iter().enumerate() {
            img.set(x as u32, 0, [v, v, v, 255]);
        }
        let (r, g, b) = (Rgb(255, 0, 0), Rgb(0, 255, 0), Rgb(0, 0, 255));
        let mut s = Settings {
            ordered_tones: true,
            ..Default::default()
        };
        s.palette = Palette::new("t", vec![r, g, b]);
        let out = process(&img, &s);
        let px = |x| Rgb(out.get(x, 0)[0], out.get(x, 0)[1], out.get(x, 0)[2]);
        assert_eq!([px(0), px(1), px(2)], [r, g, b]);
        s.tone_cuts = vec![0.01, 0.99];
        let out = process(&img, &s);
        assert_eq!(Rgb(out.get(0, 0)[0], out.get(0, 0)[1], out.get(0, 0)[2]), g);
        s.tone_cuts.clear();
        s.palette = Palette::new("t", vec![b, g, r]);
        let out = process(&img, &s);
        assert_eq!(Rgb(out.get(0, 0)[0], out.get(0, 0)[1], out.get(0, 0)[2]), b);
    }
}

#[cfg(test)]
mod transparency_tests {
    use super::*;

    fn gradient() -> Image {
        let mut img = Image::new(64, 32, [0, 0, 0, 255]);
        for y in 0..32 {
            for x in 0..64 {
                let v = (x * 4) as u8;
                img.set(x, y, [v, v, v, 255]);
            }
        }
        img
    }

    #[test]
    fn a_faded_colour_becomes_transparent_in_every_mode() {
        for mode in [Mode::Dither, Mode::Ascii, Mode::Shapes] {
            for ordered_tones in [false, true] {
                let mut s = Settings {
                    mode,
                    ordered_tones,
                    scale: 2,
                    ..Default::default()
                };
                let solid = process(&gradient(), &s);
                assert!(solid.pixels().iter().all(|p| p[3] == 255), "{mode:?}");
                // Black removed: what is left shows only white.
                s.remap.set_opacity(0, 0.0);
                let out = process(&gradient(), &s);
                assert!(out.pixels().iter().any(|p| p[3] == 0), "{mode:?}");
                // Glyph strokes are thin: antialiased pixels may never be fully opaque.
                assert!(out.pixels().iter().any(|p| p[3] > 128), "{mode:?}");
                assert!(
                    out.pixels()
                        .iter()
                        .all(|p| p[3] == 0 || p[..3] == [255, 255, 255]),
                    "{mode:?}"
                );
            }
        }
    }
}
