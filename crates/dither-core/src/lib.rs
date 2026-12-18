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

/// Everything needed to turn an input image into a dithered one.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct Settings {
    pub adjustments: Adjustments,
    pub algorithm: Algorithm,
    pub palette: Palette,
    pub metric: ColorMetric,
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
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            adjustments: Adjustments::default(),
            algorithm: Algorithm::default(),
            palette: Palette::black_white(),
            metric: ColorMetric::default(),
            remap: Remap::default(),
            scale: 1,
            effects: Vec::new(),
            mode: Mode::Dither,
            ascii: AsciiSettings::default(),
            shapes: ShapeSettings::default(),
            light: LightSettings::default(),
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
    settings.light.apply_stage(Stage::After, &mut out);
    effects::apply_stage(&settings.effects, Stage::After, &mut out);
    log::debug!(
        "processed {}x{} with {} (scale {scale}, {} effects) in {:?}",
        input.width(),
        input.height(),
        match settings.mode {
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
    match settings.mode {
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
    settings.adjustments.apply(&mut work);
    settings.light.apply_stage(Stage::Before, &mut work);
    effects::apply_stage(&settings.effects, Stage::Before, &mut work);
    work
}

/// The processed image at `1/scale` resolution (one pixel per dither cell), before the
/// "after" effects. Used for vector export.
pub fn process_cells(input: &Image, settings: &Settings) -> Image {
    render(prepare(input, settings), settings)
}

/// The dither / ASCII / shapes stage on an already prepared image.
fn render(work: Image, settings: &Settings) -> Image {
    let mut out = match settings.mode {
        Mode::Dither => settings
            .algorithm
            .apply(&work, &settings.palette, settings.metric),
        Mode::Ascii => ascii::convert(&work, &settings.ascii, &settings.palette, settings.metric)
            .render(work.width(), work.height()),
        Mode::Shapes => shapes::render(&work, &settings.shapes, &settings.palette, settings.metric),
        Mode::Clean => return work,
    };
    settings.remap.apply(&settings.palette, &mut out);
    out
}

/// The ASCII art for `input` (adjustments and "before" effects applied), for text export.
pub fn ascii_art(input: &Image, settings: &Settings) -> ascii::AsciiArt {
    let mut s = settings.clone();
    s.mode = Mode::Ascii;
    let work = prepare(input, &s);
    ascii::convert(&work, &s.ascii, &s.palette, s.metric)
}
