//! Error-diffusion dithering.

use crate::color::Matcher;
use crate::{Image, Palette};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Kernel {
    FloydSteinberg,
    FalseFloydSteinberg,
    JarvisJudiceNinke,
    Stucki,
    Burkes,
    Sierra,
    TwoRowSierra,
    SierraLite,
    Atkinson,
    Fan,
    ShiauFan,
    ShiauFan2,
    StevensonArce,
}

/// (dx, dy, weight) offsets to the right of / below the current pixel, plus the divisor.
type Taps = (&'static [(i32, i32, f32)], f32);

impl Kernel {
    pub const ALL: [Kernel; 13] = [
        Kernel::FloydSteinberg,
        Kernel::FalseFloydSteinberg,
        Kernel::JarvisJudiceNinke,
        Kernel::Stucki,
        Kernel::Burkes,
        Kernel::Sierra,
        Kernel::TwoRowSierra,
        Kernel::SierraLite,
        Kernel::Atkinson,
        Kernel::Fan,
        Kernel::ShiauFan,
        Kernel::ShiauFan2,
        Kernel::StevensonArce,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Kernel::FloydSteinberg => "Floyd–Steinberg",
            Kernel::FalseFloydSteinberg => "False Floyd–Steinberg",
            Kernel::JarvisJudiceNinke => "Jarvis–Judice–Ninke",
            Kernel::Stucki => "Stucki",
            Kernel::Burkes => "Burkes",
            Kernel::Sierra => "Sierra",
            Kernel::TwoRowSierra => "Two-row Sierra",
            Kernel::SierraLite => "Sierra Lite",
            Kernel::Atkinson => "Atkinson",
            Kernel::Fan => "Fan",
            Kernel::ShiauFan => "Shiau–Fan",
            Kernel::ShiauFan2 => "Shiau–Fan 2",
            Kernel::StevensonArce => "Stevenson–Arce",
        }
    }

    pub(crate) fn taps(self) -> Taps {
        match self {
            Kernel::FloydSteinberg => (&[(1, 0, 7.), (-1, 1, 3.), (0, 1, 5.), (1, 1, 1.)], 16.),
            Kernel::FalseFloydSteinberg => (&[(1, 0, 3.), (0, 1, 3.), (1, 1, 2.)], 8.),
            Kernel::JarvisJudiceNinke => (
                &[
                    (1, 0, 7.),
                    (2, 0, 5.),
                    (-2, 1, 3.),
                    (-1, 1, 5.),
                    (0, 1, 7.),
                    (1, 1, 5.),
                    (2, 1, 3.),
                    (-2, 2, 1.),
                    (-1, 2, 3.),
                    (0, 2, 5.),
                    (1, 2, 3.),
                    (2, 2, 1.),
                ],
                48.,
            ),
            Kernel::Stucki => (
                &[
                    (1, 0, 8.),
                    (2, 0, 4.),
                    (-2, 1, 2.),
                    (-1, 1, 4.),
                    (0, 1, 8.),
                    (1, 1, 4.),
                    (2, 1, 2.),
                    (-2, 2, 1.),
                    (-1, 2, 2.),
                    (0, 2, 4.),
                    (1, 2, 2.),
                    (2, 2, 1.),
                ],
                42.,
            ),
            Kernel::Burkes => (
                &[
                    (1, 0, 8.),
                    (2, 0, 4.),
                    (-2, 1, 2.),
                    (-1, 1, 4.),
                    (0, 1, 8.),
                    (1, 1, 4.),
                    (2, 1, 2.),
                ],
                32.,
            ),
            Kernel::Sierra => (
                &[
                    (1, 0, 5.),
                    (2, 0, 3.),
                    (-2, 1, 2.),
                    (-1, 1, 4.),
                    (0, 1, 5.),
                    (1, 1, 4.),
                    (2, 1, 2.),
                    (-1, 2, 2.),
                    (0, 2, 3.),
                    (1, 2, 2.),
                ],
                32.,
            ),
            Kernel::TwoRowSierra => (
                &[
                    (1, 0, 4.),
                    (2, 0, 3.),
                    (-2, 1, 1.),
                    (-1, 1, 2.),
                    (0, 1, 3.),
                    (1, 1, 2.),
                    (2, 1, 1.),
                ],
                16.,
            ),
            Kernel::SierraLite => (&[(1, 0, 2.), (-1, 1, 1.), (0, 1, 1.)], 4.),
            // Atkinson deliberately spreads only 6/8 of the error.
            Kernel::Atkinson => (
                &[
                    (1, 0, 1.),
                    (2, 0, 1.),
                    (-1, 1, 1.),
                    (0, 1, 1.),
                    (1, 1, 1.),
                    (0, 2, 1.),
                ],
                8.,
            ),
            Kernel::Fan => (&[(1, 0, 7.), (-2, 1, 1.), (-1, 1, 3.), (0, 1, 5.)], 16.),
            Kernel::ShiauFan => (&[(1, 0, 4.), (-2, 1, 1.), (-1, 1, 1.), (0, 1, 2.)], 8.),
            Kernel::ShiauFan2 => (
                &[
                    (1, 0, 8.),
                    (-3, 1, 1.),
                    (-2, 1, 1.),
                    (-1, 1, 2.),
                    (0, 1, 4.),
                ],
                16.,
            ),
            // Designed for hexagonal grids; on square grids it gives a distinctive texture.
            Kernel::StevensonArce => (
                &[
                    (2, 0, 32.),
                    (-3, 1, 12.),
                    (-1, 1, 26.),
                    (1, 1, 30.),
                    (3, 1, 16.),
                    (-2, 2, 12.),
                    (0, 2, 26.),
                    (2, 2, 12.),
                    (-3, 3, 5.),
                    (-1, 3, 12.),
                    (1, 3, 12.),
                    (3, 3, 5.),
                ],
                200.,
            ),
        }
    }
}

pub fn apply(
    input: &Image,
    palette: &Palette,
    matcher: &Matcher,
    kernel: Kernel,
    serpentine: bool,
    strength: f32,
) -> Image {
    let (w, h) = (input.width() as i32, input.height() as i32);
    let (taps, div) = kernel.taps();
    let k = strength.clamp(0.0, 1.0) / div;
    // Working buffer in f32 so accumulated error is not clipped.
    let mut buf: Vec<[f32; 3]> = input
        .pixels()
        .iter()
        .map(|p| [p[0] as f32, p[1] as f32, p[2] as f32])
        .collect();
    let mut out = input.clone();

    for y in 0..h {
        let reverse = serpentine && y % 2 == 1;
        for i in 0..w {
            let x = if reverse { w - 1 - i } else { i };
            let idx = (y * w + x) as usize;
            // Clamp to the displayable range: with palettes that can't reach a colour
            // (e.g. no blue at all) the error would otherwise grow without bound and
            // smear across the whole image.
            let [r, g, b] = buf[idx].map(|v| v.clamp(0.0, 255.0));
            let c = palette.colors[matcher.nearest(r, g, b)];
            let alpha = input.pixels()[idx][3];
            out.pixels_mut()[idx] = [c.0, c.1, c.2, alpha];
            let err = [r - c.0 as f32, g - c.1 as f32, b - c.2 as f32];
            for &(dx, dy, wgt) in taps {
                let nx = if reverse { x - dx } else { x + dx };
                let ny = y + dy;
                if nx < 0 || nx >= w || ny >= h {
                    continue;
                }
                let n = &mut buf[(ny * w + nx) as usize];
                let f = wgt * k;
                n[0] += err[0] * f;
                n[1] += err[1] * f;
                n[2] += err[2] * f;
            }
        }
    }
    out
}

/// How [`modulated`] bends the decision threshold across the image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ModShape {
    /// Smooth sine bands ("modulated diffuse").
    #[default]
    Sine,
    /// Thin sharp lines ("diffusion lines").
    Lines,
    /// Concentric rings around the centre.
    Rings,
}

/// Error diffusion whose threshold follows a wave across the image: sine bands give
/// "modulated diffuse", sharp profiles give diffusion drawn as lines. `angle` is the
/// direction the wave travels (0° = along X, 90° = along Y), `period` in pixels,
/// `strength` 0..10.
#[allow(clippy::too_many_arguments)]
pub fn modulated(
    input: &Image,
    palette: &Palette,
    matcher: &Matcher,
    kernel: Kernel,
    shape: ModShape,
    period: f32,
    angle: f32,
    strength: f32,
) -> Image {
    let (w, h) = (input.width() as i32, input.height() as i32);
    let (taps, div) = kernel.taps();
    let (sa, ca) = angle.to_radians().sin_cos();
    let period = period.max(2.0);
    let amp = strength.clamp(0.0, 10.0) * 12.0;
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    let wave = |x: i32, y: i32| -> f32 {
        let (fx, fy) = (x as f32, y as f32);
        let d = match shape {
            ModShape::Rings => (fx - cx).hypot(fy - cy),
            _ => fx * ca + fy * sa,
        };
        let t = d / period;
        match shape {
            ModShape::Sine | ModShape::Rings => (std::f32::consts::TAU * t).sin(),
            // Narrow peaks: dark lines on a lighter field.
            ModShape::Lines => {
                let f = (t - t.floor() - 0.5).abs() * 2.0;
                1.0 - 2.0 * f.powf(0.35)
            }
        }
    };
    let mut buf: Vec<[f32; 3]> = input
        .pixels()
        .iter()
        .map(|p| [p[0] as f32, p[1] as f32, p[2] as f32])
        .collect();
    let mut out = input.clone();
    for y in 0..h {
        let reverse = y % 2 == 1;
        for i in 0..w {
            let x = if reverse { w - 1 - i } else { i };
            let idx = (y * w + x) as usize;
            let v = buf[idx].map(|c| c.clamp(0.0, 255.0));
            let off = amp * wave(x, y);
            let q = palette.colors[matcher.nearest(v[0] + off, v[1] + off, v[2] + off)];
            out.pixels_mut()[idx] = [q.0, q.1, q.2, input.pixels()[idx][3]];
            let err = [v[0] - q.0 as f32, v[1] - q.1 as f32, v[2] - q.2 as f32];
            for &(dx, dy, wgt) in taps {
                let nx = if reverse { x - dx } else { x + dx };
                let ny = y + dy;
                if nx < 0 || nx >= w || ny >= h {
                    continue;
                }
                let n = &mut buf[(ny * w + nx) as usize];
                let f = wgt / div;
                for c in 0..3 {
                    n[c] += err[c] * f;
                }
            }
        }
    }
    out
}
