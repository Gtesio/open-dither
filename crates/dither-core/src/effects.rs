//! Stackable effects. A [`Layer`] wraps an [`Effect`] with an on/off switch and a
//! [`Stage`]: before dithering (on the adjusted source, at dither resolution) or after
//! (on the dithered result, at full resolution). Layers run in list order.

use crate::adjust::box_blur;
use crate::color::luma;
use crate::fx::{self, Axis, BlendMode, Texture};
use crate::Image;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Stage {
    Before,
    After,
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
        ]
    }

    pub fn label(&self) -> &'static str {
        match self {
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
        }
    }

    /// Where the effect is placed when added. Effects that should be dithered
    /// (sorting, noise) go before; the rest decorate the dithered result.
    pub fn default_stage(&self) -> Stage {
        match self {
            Effect::PixelSort { .. }
            | Effect::Noise { .. }
            | Effect::Photocopy { .. }
            | Effect::Paint { .. } => Stage::Before,
            _ => Stage::After,
        }
    }

    pub fn apply(&self, img: &mut Image) {
        if img.width() == 0 || img.height() == 0 {
            return;
        }
        match self.clone() {
            Effect::ChromaticAberration {
                offset_x,
                offset_y,
                radial,
            } => chromatic(img, offset_x, offset_y, radial),
            Effect::Glow {
                threshold,
                radius,
                intensity,
            } => glow(img, threshold, radius, intensity),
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
                jpeg_glitch(img, quality, corruption, seed);
                fx::jpeg_damage(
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
            } => pixel_sort(img, low, high, vertical, reverse),
            Effect::RowShift {
                max_shift,
                probability,
                band,
                seed,
            } => row_shift(img, max_shift, probability, band, seed),
            Effect::Paper {
                strength,
                scale,
                seed,
            } => paper(img, strength, scale, seed),
            Effect::Noise {
                amount,
                monochrome,
                seed,
            } => noise(img, amount, monochrome, seed),
            Effect::EpsilonGlow {
                threshold,
                radius,
                intensity,
                aspect,
                angle,
                falloff,
            } => fx::epsilon_glow(img, threshold, radius, intensity, aspect, angle, falloff),
            Effect::NeoGlow {
                axis,
                length,
                offset,
                stagger,
                gleam,
                falloff,
                seed,
            } => fx::neo_glow(img, axis, length, offset, stagger, gleam, falloff, seed),
            Effect::Tint {
                color,
                blend,
                opacity,
            } => fx::tint(img, &color, blend, opacity),
            Effect::LensCurve {
                strength,
                zoom,
                center_x,
                center_y,
                axis,
            } => fx::lens_curve(img, strength, zoom, center_x, center_y, axis),
            Effect::Vignette {
                amount,
                size,
                softness,
            } => fx::vignette(img, amount, size, softness),
            Effect::Grain {
                amount,
                size,
                monochrome,
                seed,
            } => fx::grain(img, amount, size, monochrome, seed),
            Effect::ChannelShift {
                distance,
                angle,
                red,
                green,
                blue,
            } => fx::channel_shift(img, distance, angle, [red, green, blue]),
            Effect::Subtexture {
                pattern,
                scale,
                strength,
                angle,
            } => fx::subtexture(img, pattern, scale, strength, angle),
            Effect::Photocopy {
                contrast,
                toner,
                streaks,
                seed,
            } => fx::photocopy(img, contrast, toner, streaks, seed),
            Effect::Waveform {
                amplitude,
                frequency,
                phase,
                jitter,
                split,
                seed,
            } => fx::waveform(img, amplitude, frequency, phase, jitter, split, seed),
            Effect::Scanlines {
                spacing,
                darkness,
                phosphor,
                roll,
            } => fx::scanlines(img, spacing, darkness, phosphor, roll),
            Effect::BitCrush {
                bits,
                corruption,
                seed,
            } => fx::bit_crush(img, bits, corruption, seed),
            Effect::Vhs {
                position,
                height,
                shift,
                noise,
                bleed,
                seed,
            } => fx::vhs(img, position, height, shift, noise, bleed, seed),
            Effect::Paint {
                radius,
                canvas,
                strokes,
                seed,
            } => fx::paint(img, radius, canvas, strokes, seed),
        }
    }
}

/// Apply every enabled layer of `stage`, in order.
pub fn apply_stage(layers: &[Layer], stage: Stage, img: &mut Image) {
    for l in layers.iter().filter(|l| l.enabled && l.stage == stage) {
        l.effect.apply(img);
    }
}

/// Small deterministic PRNG (xorshift32), so effects are repeatable for a given seed.
pub(crate) struct Rng(u32);
impl Rng {
    pub(crate) fn new(seed: u32) -> Self {
        Rng(seed.wrapping_mul(0x9E37_79B9) | 1)
    }
    pub(crate) fn next(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
    /// 0..1
    pub(crate) fn f(&mut self) -> f32 {
        (self.next() >> 8) as f32 / (1u32 << 24) as f32
    }
}

/// Stateless hash noise in 0..1 for integer coordinates.
pub(crate) fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8DA6_B343)
        ^ (y as u32).wrapping_mul(0xD816_3841)
        ^ seed.wrapping_mul(0xCB1A_B31F);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5BD1_E995);
    h ^= h >> 15;
    (h >> 8) as f32 / (1u32 << 24) as f32
}

fn chromatic(img: &mut Image, ox: f32, oy: f32, radial: bool) {
    let src = img.clone();
    let (w, h) = (img.width() as f32, img.height() as f32);
    let (cx, cy) = (w / 2.0, h / 2.0);
    let norm = (cx * cx + cy * cy).sqrt().max(1.0);
    let sample = |x: f32, y: f32, ch: usize| {
        let xi = (x.round() as i64).clamp(0, w as i64 - 1) as u32;
        let yi = (y.round() as i64).clamp(0, h as i64 - 1) as u32;
        src.get(xi, yi)[ch]
    };
    for y in 0..img.height() {
        for x in 0..img.width() {
            let (fx, fy) = (x as f32, y as f32);
            let (dx, dy) = if radial {
                // Push along the direction from the centre, scaled by distance.
                let (vx, vy) = ((fx - cx) / norm, (fy - cy) / norm);
                (vx * ox.hypot(oy), vy * ox.hypot(oy))
            } else {
                (ox, oy)
            };
            let mut p = src.get(x, y);
            p[0] = sample(fx - dx, fy - dy, 0);
            p[2] = sample(fx + dx, fy + dy, 2);
            img.set(x, y, p);
        }
    }
}

fn glow(img: &mut Image, threshold: f32, radius: u32, intensity: f32) {
    let t = threshold.clamp(0.0, 0.999);
    let mut bright = img.clone();
    for p in bright.pixels_mut() {
        let l = luma(p[0] as f32, p[1] as f32, p[2] as f32) / 255.0;
        let k = ((l - t) / (1.0 - t)).max(0.0);
        for v in &mut p[..3] {
            *v = (*v as f32 * k) as u8;
        }
    }
    let r = radius.max(1);
    box_blur(&mut bright, r);
    box_blur(&mut bright, r);
    for (p, b) in img.pixels_mut().iter_mut().zip(bright.pixels()) {
        for c in 0..3 {
            // Screen blend.
            let (a, g) = (
                p[c] as f32 / 255.0,
                (b[c] as f32 / 255.0 * intensity).min(1.0),
            );
            p[c] = ((1.0 - (1.0 - a) * (1.0 - g)) * 255.0).round() as u8;
        }
    }
}

/// Standard JPEG luminance quantisation table.
const QTABLE: [f32; 64] = [
    16., 11., 10., 16., 24., 40., 51., 61., 12., 12., 14., 19., 26., 58., 60., 55., 14., 13., 16.,
    24., 40., 57., 69., 56., 14., 17., 22., 29., 51., 87., 80., 62., 18., 22., 37., 56., 68., 109.,
    103., 77., 24., 35., 55., 64., 81., 104., 113., 92., 49., 64., 78., 87., 103., 121., 120.,
    101., 72., 92., 95., 98., 112., 100., 103., 99.,
];

fn dct_basis() -> [[f32; 8]; 8] {
    std::array::from_fn(|k| {
        std::array::from_fn(|n| {
            let c = if k == 0 {
                (1.0f32 / 8.0).sqrt()
            } else {
                (2.0f32 / 8.0).sqrt()
            };
            c * ((std::f32::consts::PI * (2 * n + 1) as f32 * k as f32) / 16.0).cos()
        })
    })
}

// Index loops mirror the DCT formulas, which reads better than iterator chains here.
#[allow(clippy::needless_range_loop)]
fn jpeg_glitch(img: &mut Image, quality: f32, corruption: f32, seed: u32) {
    let q = quality.clamp(1.0, 100.0);
    let scale = if q < 50.0 {
        50.0 / q
    } else {
        (200.0 - 2.0 * q) / 100.0
    }
    .max(0.01);
    let qt: [f32; 64] = QTABLE.map(|v| (v * scale).max(1.0));
    let basis = dct_basis();
    let mut rng = Rng::new(seed);
    let (w, h) = (img.width() as usize, img.height() as usize);
    for by in (0..h).step_by(8) {
        for bx in (0..w).step_by(8) {
            let corrupt = rng.f() < corruption;
            let (ck, cf) = (rng.next() as usize % 63 + 1, 4.0 + rng.f() * 20.0);
            for ch in 0..3 {
                // Load the block (edges clamped), centred on 0.
                let mut blk = [[0f32; 8]; 8];
                for (y, row) in blk.iter_mut().enumerate() {
                    for (x, v) in row.iter_mut().enumerate() {
                        let p = img.get((bx + x).min(w - 1) as u32, (by + y).min(h - 1) as u32);
                        *v = p[ch] as f32 - 128.0;
                    }
                }
                // Forward DCT (separable).
                let mut tmp = [[0f32; 8]; 8];
                for y in 0..8 {
                    for k in 0..8 {
                        tmp[y][k] = (0..8).map(|n| basis[k][n] * blk[y][n]).sum();
                    }
                }
                let mut coef = [[0f32; 8]; 8];
                for k in 0..8 {
                    for x in 0..8 {
                        coef[k][x] = (0..8).map(|n| basis[k][n] * tmp[n][x]).sum();
                    }
                }
                // Quantise, then corrupt.
                for (i, c) in coef.iter_mut().flatten().enumerate() {
                    *c = (*c / qt[i]).round() * qt[i];
                }
                if corrupt {
                    coef[ck / 8][ck % 8] *= cf * if ch == 1 { -1.0 } else { 1.0 };
                }
                // Inverse DCT.
                for y in 0..8 {
                    for n in 0..8 {
                        tmp[y][n] = (0..8).map(|k| basis[k][y] * coef[k][n]).sum();
                    }
                }
                for y in 0..8 {
                    for x in 0..8 {
                        let v: f32 = (0..8).map(|k| basis[k][x] * tmp[y][k]).sum();
                        let (px, py) = (bx + x, by + y);
                        if px < w && py < h {
                            let mut p = img.get(px as u32, py as u32);
                            p[ch] = (v + 128.0).round().clamp(0.0, 255.0) as u8;
                            img.set(px as u32, py as u32, p);
                        }
                    }
                }
            }
        }
    }
}

fn pixel_sort(img: &mut Image, low: f32, high: f32, vertical: bool, reverse: bool) {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let (lines, len) = if vertical { (w, h) } else { (h, w) };
    let idx = |line: usize, i: usize| if vertical { i * w + line } else { line * w + i };
    let lum = |p: &[u8; 4]| luma(p[0] as f32, p[1] as f32, p[2] as f32) / 255.0;
    let (lo, hi) = (low.min(high), low.max(high));
    for line in 0..lines {
        let mut i = 0;
        while i < len {
            let in_range = |p: &[u8; 4]| (lo..=hi).contains(&lum(p));
            if !in_range(&img.pixels()[idx(line, i)]) {
                i += 1;
                continue;
            }
            let start = i;
            while i < len && in_range(&img.pixels()[idx(line, i)]) {
                i += 1;
            }
            let mut run: Vec<[u8; 4]> = (start..i).map(|j| img.pixels()[idx(line, j)]).collect();
            run.sort_by(|a, b| lum(a).total_cmp(&lum(b)));
            if reverse {
                run.reverse();
            }
            for (j, p) in (start..i).zip(run) {
                img.pixels_mut()[idx(line, j)] = p;
            }
        }
    }
}

fn row_shift(img: &mut Image, max_shift: f32, probability: f32, band: u32, seed: u32) {
    let (w, h) = (img.width() as i64, img.height());
    let mut rng = Rng::new(seed);
    let band = band.max(1);
    let src = img.clone();
    for y0 in (0..h).step_by(band as usize) {
        let moves = rng.f() < probability;
        let shift = ((rng.f() * 2.0 - 1.0) * max_shift * w as f32).round() as i64;
        if !moves || shift == 0 {
            continue;
        }
        for y in y0..(y0 + band).min(h) {
            for x in 0..w {
                let sx = (x - shift).rem_euclid(w) as u32;
                img.set(x as u32, y, src.get(sx, y));
            }
        }
    }
}

/// Smooth value noise in 0..1.
pub(crate) fn value_noise(x: f32, y: f32, seed: u32) -> f32 {
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let (xi, yi) = (x0 as i32, y0 as i32);
    let a = hash(xi, yi, seed);
    let b = hash(xi + 1, yi, seed);
    let c = hash(xi, yi + 1, seed);
    let d = hash(xi + 1, yi + 1, seed);
    a + (b - a) * sx + (c - a) * sy + (a - b - c + d) * sx * sy
}

fn paper(img: &mut Image, strength: f32, scale: f32, seed: u32) {
    let s = scale.max(0.05);
    let k = strength.clamp(0.0, 1.0);
    for y in 0..img.height() {
        for x in 0..img.width() {
            let (fx, fy) = (x as f32 / s, y as f32 / s);
            // Coarse blotches + fine grain + horizontal-ish fibres.
            let n = 0.45 * value_noise(fx / 40.0, fy / 40.0, seed)
                + 0.25 * value_noise(fx / 6.0, fy / 6.0, seed ^ 0x55)
                + 0.15 * value_noise(fx / 30.0, fy / 1.5, seed ^ 0xAA)
                + 0.15 * hash(x as i32, y as i32, seed ^ 0xF0);
            let m = 1.0 - k * (1.0 - n);
            let mut p = img.get(x, y);
            for v in &mut p[..3] {
                *v = (*v as f32 * m).round() as u8;
            }
            img.set(x, y, p);
        }
    }
}

fn noise(img: &mut Image, amount: f32, monochrome: bool, seed: u32) {
    let a = amount.clamp(0.0, 1.0) * 255.0;
    let w = img.width() as i32;
    for (i, p) in img.pixels_mut().iter_mut().enumerate() {
        let (x, y) = (i as i32 % w, i as i32 / w);
        for (c, v) in p[..3].iter_mut().enumerate() {
            let n = if monochrome {
                hash(x, y, seed)
            } else {
                hash(x, y, seed.wrapping_add(c as u32 * 7919))
            };
            *v = (*v as f32 + (n - 0.5) * a).round().clamp(0.0, 255.0) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_image() -> Image {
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
    fn every_effect_keeps_size_and_alpha_and_is_deterministic() {
        for e in Effect::all() {
            let mut a = test_image();
            let mut b = test_image();
            e.apply(&mut a);
            e.apply(&mut b);
            assert_eq!((a.width(), a.height()), (37, 29), "{}", e.label());
            assert!(a.pixels().iter().all(|p| p[3] == 255), "{}", e.label());
            assert_eq!(a, b, "{} must be deterministic", e.label());
        }
    }

    #[test]
    fn jpeg_at_top_quality_is_nearly_lossless() {
        let mut img = test_image();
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
        let mut img = test_image();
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
}
