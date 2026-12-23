//! Stackable effects. A [`Layer`] wraps an [`Effect`] with an on/off switch and a
//! [`Stage`]: before dithering (on the adjusted source, at dither resolution) or after
//! (on the dithered result, at full resolution). Layers run in list order.

mod glitch;
mod glow;
mod lens;
mod snow;
mod texture;

pub(crate) use snow::velocity as snow_velocity;
pub use snow::{FlakeShape, MAX_COLORS as SNOW_COLORS};

use crate::Image;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Stage {
    Before,
    After,
}

/// Effect families, one per submodule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Group {
    Glow,
    Lens,
    Glitch,
    Texture,
    /// Effects that change over time.
    Animated,
}

impl Group {
    pub const ALL: [Group; 5] = [
        Group::Glow,
        Group::Lens,
        Group::Glitch,
        Group::Texture,
        Group::Animated,
    ];
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Layer {
    pub effect: Effect,
    pub enabled: bool,
    pub stage: Stage,
}

impl Layer {
    pub fn new(effect: Effect) -> Self {
        let stage = effect.default_stage();
        Self {
            effect,
            enabled: true,
            stage,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(tag = "type"))]
pub enum Effect {
    /// Red and blue channels pushed apart.
    ChromaticAberration {
        /// Offset in pixels (red moves +, blue moves -).
        offset_x: f32,
        offset_y: f32,
        /// Offset grows from the centre outwards instead of being uniform.
        radial: bool,
    },
    /// Bright areas bleed light around them.
    Glow {
        /// 0..1, luma above which pixels glow.
        threshold: f32,
        radius: u32,
        intensity: f32,
    },
    /// Blocky JPEG compression artefacts with optional corrupted blocks, plus five
    /// kinds of stream damage (each 0..1).
    JpegGlitch {
        /// 1..=100, lower is blockier.
        quality: f32,
        /// 0..1, share of blocks with corrupted coefficients.
        corruption: f32,
        seed: u32,
        #[cfg_attr(feature = "serde", serde(default))]
        block_shift: f32,
        #[cfg_attr(feature = "serde", serde(default))]
        channel_swap: f32,
        #[cfg_attr(feature = "serde", serde(default))]
        scanline_offset: f32,
        #[cfg_attr(feature = "serde", serde(default))]
        block_scramble: f32,
        #[cfg_attr(feature = "serde", serde(default))]
        interlace: f32,
    },
    /// Runs of pixels within a brightness range are sorted by brightness.
    PixelSort {
        /// 0..1 brightness range that gets sorted.
        low: f32,
        high: f32,
        vertical: bool,
        reverse: bool,
    },
    /// Horizontal bands randomly slid sideways (signal glitch).
    RowShift {
        /// Maximum shift as a fraction of the width.
        max_shift: f32,
        /// 0..1, share of bands that move.
        probability: f32,
        /// Band height in pixels.
        band: u32,
        seed: u32,
    },
    /// Procedural paper grain multiplied over the image.
    Paper {
        strength: f32,
        scale: f32,
        seed: u32,
    },
    /// Random per-pixel noise.
    Noise {
        amount: f32,
        monochrome: bool,
        seed: u32,
    },
    /// Elliptical glow that can be stretched along an angle.
    EpsilonGlow {
        threshold: f32,
        radius: u32,
        intensity: f32,
        /// 1 = round, > 1 stretched along `angle`.
        aspect: f32,
        angle: f32,
        /// 0..1, how quickly the glow fades.
        falloff: f32,
    },
    /// Light streaks trailing from bright pixels.
    NeoGlow {
        axis: Axis,
        length: u32,
        offset: i32,
        /// 0..1, random variation of trail length per line.
        stagger: f32,
        /// > 0 adds light, < 0 darkens ("gloom").
        gleam: f32,
        falloff: f32,
        seed: u32,
    },
    /// A colour blended over the image.
    Tint {
        /// `#rrggbb`.
        color: String,
        blend: BlendMode,
        opacity: f32,
    },
    /// A colour lookup table (`.cube`, `.3dl`, HALD) for colour grading, blended by `intensity`.
    Lut {
        lut: crate::Lut,
        /// 0..1, blend from the original (0) to the graded colours (1).
        intensity: f32,
        interpolation: crate::Interpolation,
    },
    /// Barrel / pincushion curvature (CRT, fisheye).
    LensCurve {
        /// -1..1, > 0 barrel.
        strength: f32,
        zoom: f32,
        center_x: f32,
        center_y: f32,
        axis: Axis,
    },
    /// Darker (or lighter, with negative amount) edges.
    Vignette {
        amount: f32,
        /// Where darkening starts, 0 = centre, 1 = corners.
        size: f32,
        softness: f32,
    },
    /// Film grain with a grain size.
    Grain {
        amount: f32,
        size: f32,
        monochrome: bool,
        seed: u32,
    },
    /// Each colour channel moved along an angle by its own amount.
    ChannelShift {
        distance: f32,
        angle: f32,
        red: f32,
        green: f32,
        blue: f32,
    },
    /// Lines, dots, grid… multiplied over the image.
    Subtexture {
        pattern: Texture,
        scale: f32,
        strength: f32,
        angle: f32,
    },
    /// Photocopier look: hard contrast, toner speckles, streaks.
    Photocopy {
        contrast: f32,
        toner: f32,
        streaks: f32,
        seed: u32,
    },
    /// Rows pushed by a sine wave with jitter and colour tearing.
    Waveform {
        amplitude: f32,
        frequency: f32,
        phase: f32,
        jitter: f32,
        split: f32,
        seed: u32,
    },
    /// CRT scanlines and phosphor stripes.
    Scanlines {
        spacing: f32,
        darkness: f32,
        phosphor: f32,
        roll: f32,
    },
    /// Fewer bits per channel and flipped bits.
    BitCrush {
        bits: u32,
        corruption: f32,
        seed: u32,
    },
    /// VHS tracking band with noise and colour bleed.
    Vhs {
        position: f32,
        height: f32,
        shift: f32,
        noise: f32,
        bleed: f32,
        seed: u32,
    },
    /// Painted / mixed-media look: brush patches, canvas and streaks.
    Paint {
        radius: u32,
        canvas: f32,
        strokes: f32,
        seed: u32,
    },
    /// A threshold pattern added before dithering that moves every frame, so the dither
    /// shimmers over time (still at frame 0).
    TemporalVariation {
        pattern: crate::dither::Matrix,
        /// 0..5.
        intensity: f32,
        /// Pattern changes per frame (0..4); fractions blend between patterns.
        speed: f32,
        /// Pattern cell size in pixels.
        scale: f32,
        /// Current frame, set by the timeline.
        #[cfg_attr(feature = "serde", serde(default))]
        frame: u32,
    },
    /// Pixelated, dithered snowfall that falls over time. Lengths are in cells of `pixel`
    /// pixels.
    Snow {
        /// Threshold pattern that breaks soft and distant flakes into dots.
        pattern: crate::dither::Matrix,
        #[cfg_attr(feature = "serde", serde(default))]
        shape: FlakeShape,
        /// `#rrggbb`.
        color: String,
        /// Further colours: each flake takes one of them or `color` at random.
        #[cfg_attr(feature = "serde", serde(default))]
        more_colors: Vec<String>,
        opacity: f32,
        /// 0..1, amount of snow (covered area).
        density: f32,
        /// Diameter of the nearest flakes.
        size: f32,
        /// 0..1: how much smaller, slower and fainter distant flakes are.
        depth: f32,
        /// 0 = solid flakes, 1 = blurred.
        softness: f32,
        /// Distance per frame along `direction`.
        speed: f32,
        /// Degrees: 0 = down, 90 = right, ±180 = up, -90 = left.
        #[cfg_attr(feature = "serde", serde(default))]
        direction: f32,
        /// Sideways drift per frame, > 0 to the right.
        wind: f32,
        /// Width of the side-to-side swing.
        sway: f32,
        /// Cell size in pixels.
        pixel: f32,
        /// Make the fall repeat seamlessly after this many frames (0 = never).
        loop_frames: u32,
        seed: u32,
        /// Current frame, set by the timeline.
        #[cfg_attr(feature = "serde", serde(default))]
        frame: u32,
        /// Distance covered so far (right, down), set by the timeline when the speed,
        /// direction or wind is keyframed. There is no seamless loop then.
        #[cfg_attr(feature = "serde", serde(skip))]
        travel: Option<[f32; 2]>,
    },
}

impl Effect {
    /// One default instance of every effect, for "add effect" menus.
    pub fn all() -> Vec<Effect> {
        vec![
            Effect::ChromaticAberration {
                offset_x: 3.0,
                offset_y: 0.0,
                radial: false,
            },
            Effect::Glow {
                threshold: 0.6,
                radius: 8,
                intensity: 0.8,
            },
            Effect::JpegGlitch {
                quality: 15.0,
                corruption: 0.05,
                seed: 1,
                block_shift: 0.0,
                channel_swap: 0.0,
                scanline_offset: 0.0,
                block_scramble: 0.0,
                interlace: 0.0,
            },
            Effect::PixelSort {
                low: 0.25,
                high: 0.8,
                vertical: false,
                reverse: false,
            },
            Effect::RowShift {
                max_shift: 0.08,
                probability: 0.15,
                band: 6,
                seed: 1,
            },
            Effect::Paper {
                strength: 0.25,
                scale: 1.0,
                seed: 1,
            },
            Effect::Noise {
                amount: 0.15,
                monochrome: true,
                seed: 1,
            },
            Effect::EpsilonGlow {
                threshold: 0.55,
                radius: 16,
                intensity: 1.0,
                aspect: 3.0,
                angle: 0.0,
                falloff: 0.3,
            },
            Effect::NeoGlow {
                axis: Axis::Horizontal,
                length: 40,
                offset: 0,
                stagger: 0.4,
                gleam: 0.7,
                falloff: 0.3,
                seed: 1,
            },
            Effect::Tint {
                color: "#ff7a45".into(),
                blend: BlendMode::Multiply,
                opacity: 0.6,
            },
            Effect::Lut {
                lut: crate::Lut::identity(17),
                intensity: 1.0,
                interpolation: crate::Interpolation::default(),
            },
            Effect::LensCurve {
                strength: 0.3,
                zoom: 1.05,
                center_x: 0.5,
                center_y: 0.5,
                axis: Axis::Both,
            },
            Effect::Vignette {
                amount: 0.6,
                size: 0.45,
                softness: 0.6,
            },
            Effect::Grain {
                amount: 0.2,
                size: 1.5,
                monochrome: true,
                seed: 1,
            },
            Effect::ChannelShift {
                distance: 4.0,
                angle: 0.0,
                red: 1.0,
                green: 0.0,
                blue: -1.0,
            },
            Effect::Subtexture {
                pattern: Texture::Lines,
                scale: 4.0,
                strength: 0.35,
                angle: 0.0,
            },
            Effect::Photocopy {
                contrast: 0.6,
                toner: 0.4,
                streaks: 0.4,
                seed: 1,
            },
            Effect::Waveform {
                amplitude: 12.0,
                frequency: 3.0,
                phase: 0.0,
                jitter: 0.3,
                split: 0.5,
                seed: 1,
            },
            Effect::Scanlines {
                spacing: 3.0,
                darkness: 0.5,
                phosphor: 0.3,
                roll: 0.0,
            },
            Effect::BitCrush {
                bits: 3,
                corruption: 0.3,
                seed: 1,
            },
            Effect::Vhs {
                position: 0.7,
                height: 0.12,
                shift: 30.0,
                noise: 0.5,
                bleed: 0.5,
                seed: 1,
            },
            Effect::Paint {
                radius: 4,
                canvas: 0.5,
                strokes: 0.5,
                seed: 1,
            },
            Effect::TemporalVariation {
                pattern: crate::dither::Matrix::BlueNoise,
                intensity: 1.0,
                speed: 1.0,
                scale: 1.0,
                frame: 0,
            },
            Effect::Snow {
                pattern: crate::dither::Matrix::Bayer4,
                shape: FlakeShape::Round,
                color: "#ffffff".into(),
                more_colors: Vec::new(),
                opacity: 1.0,
                density: 0.3,
                size: 4.0,
                depth: 0.8,
                softness: 0.4,
                speed: 1.5,
                direction: 0.0,
                wind: 0.3,
                sway: 2.0,
                pixel: 3.0,
                loop_frames: 0,
                seed: 1,
                frame: 0,
                travel: None,
            },
        ]
    }

    pub fn label(&self) -> &'static str {
        match *self {
            Effect::ChromaticAberration { .. } => "Chromatic aberration",
            Effect::Glow { .. } => "Glow",
            Effect::JpegGlitch { .. } => "JPEG glitch",
            Effect::PixelSort { .. } => "Pixel sort",
            Effect::RowShift { .. } => "Row shift",
            Effect::Paper { .. } => "Paper texture",
            Effect::Noise { .. } => "Noise",
            Effect::EpsilonGlow { .. } => "Epsilon glow",
            Effect::NeoGlow { .. } => "Neo glow",
            Effect::Tint { .. } => "Tint",
            Effect::Lut { .. } => "LUT",
            Effect::LensCurve { .. } => "Lens curve",
            Effect::Vignette { .. } => "Vignette",
            Effect::Grain { .. } => "Grain",
            Effect::ChannelShift { .. } => "Channel shift",
            Effect::Subtexture { .. } => "Subtexture",
            Effect::Photocopy { .. } => "Photocopy",
            Effect::Waveform { .. } => "Waveform",
            Effect::Scanlines { .. } => "Scanlines",
            Effect::BitCrush { .. } => "Bit crush",
            Effect::Vhs { .. } => "VHS tracking",
            Effect::Paint { .. } => "Paint",
            Effect::TemporalVariation { .. } => "Temporal variation",
            Effect::Snow { .. } => "Snow",
        }
    }

    pub fn group(&self) -> Group {
        match self {
            Effect::Glow { .. } | Effect::EpsilonGlow { .. } | Effect::NeoGlow { .. } => {
                Group::Glow
            }
            Effect::Tint { .. }
            | Effect::Lut { .. }
            | Effect::ChannelShift { .. }
            | Effect::ChromaticAberration { .. }
            | Effect::LensCurve { .. }
            | Effect::Vignette { .. } => Group::Lens,
            Effect::JpegGlitch { .. }
            | Effect::PixelSort { .. }
            | Effect::RowShift { .. }
            | Effect::Waveform { .. }
            | Effect::BitCrush { .. }
            | Effect::Vhs { .. }
            | Effect::Scanlines { .. } => Group::Glitch,
            Effect::Paper { .. }
            | Effect::Noise { .. }
            | Effect::Grain { .. }
            | Effect::Subtexture { .. }
            | Effect::Photocopy { .. }
            | Effect::Paint { .. } => Group::Texture,
            Effect::TemporalVariation { .. } | Effect::Snow { .. } => Group::Animated,
        }
    }

    /// Where the effect is placed when added. Effects that should be dithered
    /// (sorting, noise) go before; the rest decorate the dithered result.
    pub fn default_stage(&self) -> Stage {
        match *self {
            Effect::PixelSort { .. }
            | Effect::Noise { .. }
            | Effect::Photocopy { .. }
            | Effect::Paint { .. }
            | Effect::Lut { .. }
            | Effect::TemporalVariation { .. } => Stage::Before,
            _ => Stage::After,
        }
    }

    pub fn apply(&self, img: &mut Image) {
        if img.width() == 0 || img.height() == 0 {
            return;
        }
        match *self {
            Effect::ChromaticAberration {
                offset_x,
                offset_y,
                radial,
            } => lens::chromatic(img, offset_x, offset_y, radial),
            Effect::Glow {
                threshold,
                radius,
                intensity,
            } => glow::glow(img, threshold, radius, intensity),
            Effect::JpegGlitch {
                quality,
                corruption,
                seed,
                block_shift,
                channel_swap,
                scanline_offset,
                block_scramble,
                interlace,
            } => {
                glitch::jpeg_glitch(img, quality, corruption, seed);
                glitch::jpeg_damage(
                    img,
                    block_shift,
                    channel_swap,
                    scanline_offset,
                    block_scramble,
                    interlace,
                    seed,
                );
            }
            Effect::PixelSort {
                low,
                high,
                vertical,
                reverse,
            } => glitch::pixel_sort(img, low, high, vertical, reverse),
            Effect::RowShift {
                max_shift,
                probability,
                band,
                seed,
            } => glitch::row_shift(img, max_shift, probability, band, seed),
            Effect::Paper {
                strength,
                scale,
                seed,
            } => texture::paper(img, strength, scale, seed),
            Effect::Noise {
                amount,
                monochrome,
                seed,
            } => texture::noise(img, amount, monochrome, seed),
            Effect::EpsilonGlow {
                threshold,
                radius,
                intensity,
                aspect,
                angle,
                falloff,
            } => glow::epsilon_glow(img, threshold, radius, intensity, aspect, angle, falloff),
            Effect::NeoGlow {
                axis,
                length,
                offset,
                stagger,
                gleam,
                falloff,
                seed,
            } => glow::neo_glow(img, axis, length, offset, stagger, gleam, falloff, seed),
            Effect::Tint {
                ref color,
                blend,
                opacity,
            } => lens::tint(img, color, blend, opacity),
            Effect::Lut {
                ref lut,
                intensity,
                interpolation,
            } => lut.apply(img, intensity, interpolation),
            Effect::LensCurve {
                strength,
                zoom,
                center_x,
                center_y,
                axis,
            } => lens::lens_curve(img, strength, zoom, center_x, center_y, axis),
            Effect::Vignette {
                amount,
                size,
                softness,
            } => lens::vignette(img, amount, size, softness),
            Effect::Grain {
                amount,
                size,
                monochrome,
                seed,
            } => texture::grain(img, amount, size, monochrome, seed),
            Effect::ChannelShift {
                distance,
                angle,
                red,
                green,
                blue,
            } => lens::channel_shift(img, distance, angle, [red, green, blue]),
            Effect::Subtexture {
                pattern,
                scale,
                strength,
                angle,
            } => texture::subtexture(img, pattern, scale, strength, angle),
            Effect::Photocopy {
                contrast,
                toner,
                streaks,
                seed,
            } => texture::photocopy(img, contrast, toner, streaks, seed),
            Effect::Waveform {
                amplitude,
                frequency,
                phase,
                jitter,
                split,
                seed,
            } => glitch::waveform(img, amplitude, frequency, phase, jitter, split, seed),
            Effect::Scanlines {
                spacing,
                darkness,
                phosphor,
                roll,
            } => glitch::scanlines(img, spacing, darkness, phosphor, roll),
            Effect::BitCrush {
                bits,
                corruption,
                seed,
            } => glitch::bit_crush(img, bits, corruption, seed),
            Effect::Vhs {
                position,
                height,
                shift,
                noise,
                bleed,
                seed,
            } => glitch::vhs(img, position, height, shift, noise, bleed, seed),
            Effect::Paint {
                radius,
                canvas,
                strokes,
                seed,
            } => texture::paint(img, radius, canvas, strokes, seed),
            Effect::TemporalVariation {
                pattern,
                intensity,
                speed,
                scale,
                frame,
            } => texture::temporal(img, pattern, intensity, speed, scale, frame),
            Effect::Snow {
                pattern,
                shape,
                ref color,
                ref more_colors,
                opacity,
                density,
                size,
                depth,
                softness,
                speed,
                direction,
                wind,
                sway,
                pixel,
                loop_frames,
                seed,
                frame,
                travel,
            } => snow::Snow {
                pattern,
                shape,
                color,
                more_colors,
                opacity,
                density,
                size,
                depth,
                softness,
                speed,
                direction,
                wind,
                sway,
                pixel,
                loop_frames,
                seed,
                frame,
                travel,
            }
            .draw(img),
        }
    }
}

/// Apply every enabled layer of `stage`, in order.
pub fn apply_stage(layers: &[Layer], stage: Stage, img: &mut Image) {
    for l in layers.iter().filter(|l| l.enabled && l.stage == stage) {
        l.effect.apply(img);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum BlendMode {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    SoftLight,
    Add,
    /// Tint colour with the image's lightness.
    Color,
}

impl BlendMode {
    pub const ALL: [BlendMode; 7] = [
        BlendMode::Normal,
        BlendMode::Multiply,
        BlendMode::Screen,
        BlendMode::Overlay,
        BlendMode::SoftLight,
        BlendMode::Add,
        BlendMode::Color,
    ];

    /// Blend one colour (0..1 channels) over another.
    pub fn blend(self, b: [f32; 3], t: [f32; 3]) -> [f32; 3] {
        if self == BlendMode::Color {
            let lb = 0.299 * b[0] + 0.587 * b[1] + 0.114 * b[2];
            let lt = 0.299 * t[0] + 0.587 * t[1] + 0.114 * t[2];
            return t.map(|c| (c + lb - lt).clamp(0.0, 1.0));
        }
        std::array::from_fn(|i| {
            let (b, t) = (b[i], t[i]);
            match self {
                BlendMode::Normal | BlendMode::Color => t,
                BlendMode::Multiply => b * t,
                BlendMode::Screen => 1.0 - (1.0 - b) * (1.0 - t),
                BlendMode::Overlay => {
                    if b < 0.5 {
                        2.0 * b * t
                    } else {
                        1.0 - 2.0 * (1.0 - b) * (1.0 - t)
                    }
                }
                BlendMode::SoftLight => (1.0 - 2.0 * t) * b * b + 2.0 * t * b,
                BlendMode::Add => (b + t).min(1.0),
            }
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Axis {
    #[default]
    Horizontal,
    Vertical,
    Both,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Texture {
    #[default]
    Lines,
    Dots,
    Grid,
    Diagonal,
    Crosshatch,
    Noise,
}

impl Texture {
    pub const ALL: [Texture; 6] = [
        Texture::Lines,
        Texture::Dots,
        Texture::Grid,
        Texture::Diagonal,
        Texture::Crosshatch,
        Texture::Noise,
    ];
}

/// Pixel as 0..1 RGB.
fn get_f(img: &Image, x: u32, y: u32) -> [f32; 3] {
    let p = img.get(x, y);
    [
        p[0] as f32 / 255.0,
        p[1] as f32 / 255.0,
        p[2] as f32 / 255.0,
    ]
}

/// Write 0..1 RGB, keeping alpha.
fn put_f(img: &mut Image, x: u32, y: u32, c: [f32; 3]) {
    let a = img.get(x, y)[3];
    img.set(
        x,
        y,
        [
            (c[0].clamp(0.0, 1.0) * 255.0).round() as u8,
            (c[1].clamp(0.0, 1.0) * 255.0).round() as u8,
            (c[2].clamp(0.0, 1.0) * 255.0).round() as u8,
            a,
        ],
    );
}

#[cfg(test)]
mod tests {
    use super::glitch::*;
    use super::glow::*;
    use super::lens::*;
    use super::texture::*;
    use super::*;

    fn gradient() -> Image {
        let mut img = Image::new(37, 29, [0, 0, 0, 255]);
        for y in 0..29 {
            for x in 0..37 {
                img.set(
                    x,
                    y,
                    [(x * 7) as u8, (y * 9) as u8, ((x + y) * 3) as u8, 255],
                );
            }
        }
        img
    }

    #[test]
    fn temporal_variation_changes_with_the_frame() {
        let at = |frame| {
            let mut img = Image::new(32, 32, [128, 128, 128, 255]);
            temporal(
                &mut img,
                crate::dither::Matrix::BlueNoise,
                1.0,
                1.0,
                1.0,
                frame,
            );
            img
        };
        assert_eq!(at(3), at(3));
        assert_ne!(at(3), at(4));
        let mean = at(5).pixels().iter().map(|p| p[0] as f32).sum::<f32>() / 1024.0;
        assert!((mean - 128.0).abs() < 2.0, "{mean}");
    }

    #[test]
    fn snow_falls_and_loops() {
        let at = |f: u32, looped: u32| {
            let mut e = Effect::all().pop().unwrap();
            let Effect::Snow {
                frame,
                loop_frames,
                pixel,
                ..
            } = &mut e
            else {
                panic!("snow is the last effect")
            };
            (*frame, *loop_frames, *pixel) = (f, looped, 1.0);
            let mut img = Image::new(120, 90, [0, 0, 0, 255]);
            e.apply(&mut img);
            img
        };
        assert_ne!(at(0, 0), at(5, 0));
        for looped in [24, 90, 400] {
            assert_eq!(at(3, looped), at(3 + looped, looped));
            assert_ne!(at(0, looped), at(looped / 2, looped));
        }
        // The amount of snow stays steady, also across the end of a loop.
        let lit = |i: Image| i.pixels().iter().filter(|p| p[0] == 255).count() as f32;
        let mean = (0..90).step_by(9).map(|f| lit(at(f, 90))).sum::<f32>() / 10.0;
        for f in (0..90).step_by(9) {
            assert!((lit(at(f, 90)) / mean - 1.0).abs() < 0.35, "frame {f}");
        }
    }

    #[test]
    fn snow_closes_the_loop_without_a_jump() {
        // A few flakes, at about one cell per frame: the frame after the last must continue the motion.
        let lit = |f: u32| {
            let mut img = Image::new(60, 60, [0, 0, 0, 255]);
            Effect::Snow {
                pattern: crate::dither::Matrix::Bayer4,
                shape: FlakeShape::Round,
                color: "#ffffff".into(),
                more_colors: Vec::new(),
                opacity: 1.0,
                density: 0.02,
                size: 1.0,
                depth: 0.0,
                softness: 0.0,
                speed: 1.0,
                direction: 0.0,
                wind: 0.0,
                sway: 0.0,
                pixel: 1.0,
                loop_frames: 48,
                seed: 1,
                frame: f,
                travel: None,
            }
            .apply(&mut img);
            let mut v: Vec<(u32, u32)> = (0..3600)
                .map(|i| (i % 60, i / 60))
                .filter(|&(x, y)| img.get(x, y)[0] == 255)
                .collect();
            v.sort();
            v
        };
        for f in [7, 47] {
            let (a, b) = (lit(f), lit(f + 1));
            assert!(!a.is_empty());
            for &(x, y) in a.iter().filter(|p| p.1 < 58) {
                assert!(
                    b.iter().any(|&(u, v)| u == x && v >= y && v <= y + 2),
                    "flake {x},{y} vanished after frame {f}"
                );
            }
        }
    }

    /// Every lit pixel of a few white flakes, as (x, y).
    fn snow_pixels(edit: impl Fn(&mut Effect)) -> Vec<(i32, i32)> {
        let mut e = Effect::all().pop().unwrap();
        if let Effect::Snow {
            pixel,
            density,
            depth,
            softness,
            wind,
            sway,
            ..
        } = &mut e
        {
            (*pixel, *density, *depth, *softness) = (1.0, 0.004, 0.0, 0.0);
            (*wind, *sway) = (0.0, 0.0);
        }
        edit(&mut e);
        let mut img = Image::new(100, 100, [0, 0, 0, 255]);
        e.apply(&mut img);
        (0..10_000)
            .map(|i| (i % 100, i / 100))
            .filter(|&(x, y)| img.get(x as u32, y as u32)[0] > 0)
            .collect()
    }

    #[test]
    fn snow_moves_along_its_direction() {
        for (angle, dx, dy) in [(0.0, 0, 6), (90.0, 6, 0), (180.0, 0, -6), (-90.0, -6, 0)] {
            let at = |f: u32| {
                snow_pixels(|e| {
                    if let Effect::Snow {
                        direction,
                        speed,
                        frame,
                        ..
                    } = e
                    {
                        (*direction, *speed, *frame) = (angle, 2.0, f);
                    }
                })
            };
            let (a, b) = (at(0), at(3));
            // A cell of slack: positions are rounded to the grid.
            let inside = |v: i32| (10..90).contains(&v);
            let mut seen = 0;
            for &(x, y) in a.iter().filter(|p| inside(p.0) && inside(p.1)) {
                seen += 1;
                assert!(
                    b.iter()
                        .any(|q| (q.0 - x - dx).abs() <= 1 && (q.1 - y - dy).abs() <= 1),
                    "{angle}°: {x},{y}"
                );
            }
            assert!(seen > 0, "{angle}°");
        }
    }

    #[test]
    fn sparse_snow_loops_in_any_direction() {
        for angle in [0.0, 35.0, 180.0, -120.0] {
            let at = |f: u32| {
                snow_pixels(|e| {
                    if let Effect::Snow {
                        direction,
                        loop_frames,
                        frame,
                        shape,
                        ..
                    } = e
                    {
                        (*direction, *loop_frames, *frame) = (angle, 60, f);
                        *shape = FlakeShape::Heart;
                    }
                })
            };
            // The step across the end of the loop is as small as any other.
            for f in [20, 59] {
                let (a, b) = (at(f), at(f + 1));
                for &(x, y) in a
                    .iter()
                    .filter(|p| (8..92).contains(&p.0) && (8..92).contains(&p.1))
                {
                    assert!(
                        b.iter()
                            .any(|q| (q.0 - x).abs() <= 4 && (q.1 - y).abs() <= 4),
                        "{angle}°, frame {f}: {x},{y}"
                    );
                }
            }
        }
    }

    #[test]
    fn snow_mixes_colours() {
        let mut e = Effect::all().pop().unwrap();
        if let Effect::Snow {
            color, more_colors, ..
        } = &mut e
        {
            *color = "#ff0000".into();
            *more_colors = vec!["#00ff00".into(), "#0000ff".into()];
        }
        let mut img = Image::new(200, 200, [0, 0, 0, 255]);
        e.apply(&mut img);
        for c in [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]] {
            assert!(img.pixels().contains(&c), "{c:?}");
        }
    }

    #[cfg(feature = "serde")]
    #[test]
    fn snow_saved_before_shapes_still_loads() {
        let e = Effect::all().pop().unwrap();
        let mut v = serde_json::to_value(&e).unwrap();
        for k in ["shape", "more_colors", "direction"] {
            v.as_object_mut().unwrap().remove(k).unwrap();
        }
        assert_eq!(serde_json::from_value::<Effect>(v).unwrap(), e);
    }

    #[test]
    fn snow_shows_on_transparent_areas() {
        let mut img = Image::new(80, 80, [9, 9, 9, 0]);
        Effect::all().pop().unwrap().apply(&mut img);
        assert!(img.pixels().contains(&[255, 255, 255, 255]));
        assert!(img.pixels().contains(&[9, 9, 9, 0]));
    }

    #[test]
    fn every_effect_keeps_size_and_alpha_and_is_deterministic() {
        for e in Effect::all() {
            let mut a = gradient();
            let mut b = gradient();
            e.apply(&mut a);
            e.apply(&mut b);
            assert_eq!((a.width(), a.height()), (37, 29), "{}", e.label());
            assert!(a.pixels().iter().all(|p| p[3] == 255), "{}", e.label());
            assert_eq!(a, b, "{} must be deterministic", e.label());
        }
    }

    #[test]
    fn jpeg_at_top_quality_is_nearly_lossless() {
        let mut img = gradient();
        let orig = img.clone();
        jpeg_glitch(&mut img, 100.0, 0.0, 1);
        let max_diff = img
            .pixels()
            .iter()
            .zip(orig.pixels())
            .flat_map(|(a, b)| (0..3).map(move |c| (a[c] as i32 - b[c] as i32).abs()))
            .max()
            .unwrap();
        assert!(max_diff <= 3, "max diff {max_diff}");
    }

    #[test]
    fn pixel_sort_sorts_runs() {
        let mut img = Image::new(5, 1, [0, 0, 0, 255]);
        for (x, v) in [200u8, 100, 150, 120, 10].iter().enumerate() {
            img.set(x as u32, 0, [*v, *v, *v, 255]);
        }
        pixel_sort(&mut img, 0.3, 0.9, false, false);
        let got: Vec<u8> = img.pixels().iter().map(|p| p[0]).collect();
        assert_eq!(got, vec![100, 120, 150, 200, 10]);
    }

    #[test]
    fn disabled_layers_are_skipped() {
        let mut img = gradient();
        let orig = img.clone();
        let mut layer = Layer::new(Effect::Noise {
            amount: 1.0,
            monochrome: false,
            seed: 3,
        });
        layer.enabled = false;
        apply_stage(&[layer], Stage::Before, &mut img);
        assert_eq!(img, orig);
    }

    fn bright_square() -> Image {
        let mut img = Image::new(48, 32, [20, 20, 30, 255]);
        for y in 10..22 {
            for x in 18..30 {
                img.set(x, y, [250, 240, 230, 255]);
            }
        }
        img
    }

    fn sum(img: &Image) -> u64 {
        img.pixels()
            .iter()
            .map(|p| p[0] as u64 + p[1] as u64 + p[2] as u64)
            .sum()
    }

    #[test]
    fn glows_add_light_and_gloom_darkens() {
        let base = bright_square();
        let mut a = base.clone();
        epsilon_glow(&mut a, 0.5, 8, 1.0, 3.0, 20.0, 0.3);
        assert!(sum(&a) > sum(&base));
        let mut b = base.clone();
        neo_glow(&mut b, Axis::Both, 12, 0, 0.3, 0.8, 0.2, 1);
        assert!(sum(&b) > sum(&base));
        assert!(
            b.get(40, 15)[0] > base.get(40, 15)[0],
            "trail reaches the side"
        );
        let mut c = base.clone();
        neo_glow(&mut c, Axis::Horizontal, 12, 0, 0.0, -1.0, 0.0, 1);
        assert!(sum(&c) < sum(&base));
    }

    #[test]
    fn blend_modes() {
        let b = [0.5, 0.5, 0.5];
        let t = [1.0, 0.0, 0.0];
        assert_eq!(BlendMode::Multiply.blend(b, t), [0.5, 0.0, 0.0]);
        assert_eq!(BlendMode::Screen.blend(b, t), [1.0, 0.5, 0.5]);
        let mut img = bright_square();
        tint(&mut img, "#ff0000", BlendMode::Multiply, 1.0);
        assert!(img.pixels().iter().all(|p| p[1] == 0 && p[2] == 0));
    }

    #[test]
    fn geometry_effects_keep_size() {
        for f in [
            |i: &mut Image| lens_curve(i, 0.5, 1.0, 0.5, 0.5, Axis::Both),
            |i: &mut Image| lens_curve(i, -0.5, 1.2, 0.4, 0.6, Axis::Horizontal),
            |i: &mut Image| channel_shift(i, 4.0, 30.0, [1.0, 0.0, -1.0]),
            |i: &mut Image| vignette(i, 0.8, 0.3, 0.5),
            |i: &mut Image| grain(i, 0.3, 2.0, false, 3),
            |i: &mut Image| jpeg_damage(i, 1.0, 1.0, 1.0, 1.0, 1.0, 9),
            |i: &mut Image| subtexture(i, Texture::Crosshatch, 6.0, 0.5, 15.0),
            |i: &mut Image| photocopy(i, 0.6, 0.5, 0.5, 4),
        ] {
            let mut img = bright_square();
            f(&mut img);
            assert_eq!((img.width(), img.height()), (48, 32));
        }
    }

    #[test]
    fn vignette_darkens_corners_only() {
        let mut img = Image::new(40, 40, [200, 200, 200, 255]);
        vignette(&mut img, 1.0, 0.3, 0.4);
        assert!(img.get(0, 0)[0] < 100);
        assert_eq!(img.get(20, 20)[0], 200);
    }

    #[test]
    fn photocopy_is_grey() {
        let mut img = bright_square();
        photocopy(&mut img, 0.7, 0.5, 0.5, 2);
        assert!(img.pixels().iter().all(|p| p[0] == p[1] && p[1] == p[2]));
    }
}
