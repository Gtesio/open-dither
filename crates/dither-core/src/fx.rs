//! Effects added for parity with the reference app: directional glows, tint with blend
//! modes, lens curvature, vignette, film grain, per-channel shift, JPEG glitch modes,
//! overlay textures and a photocopy look. Wired up as variants of
//! [`crate::effects::Effect`].

use crate::adjust::box_blur;
use crate::color::luma;
use crate::effects::{hash, value_noise, Rng};
use crate::{Image, Rgb};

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

fn get_f(img: &Image, x: u32, y: u32) -> [f32; 3] {
    let p = img.get(x, y);
    [
        p[0] as f32 / 255.0,
        p[1] as f32 / 255.0,
        p[2] as f32 / 255.0,
    ]
}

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

/// Bright parts of the image (0..1 floats), scaled by how far they pass `threshold`.
fn bright_pass(img: &Image, threshold: f32) -> Vec<[f32; 3]> {
    let th = threshold.clamp(0.0, 0.99);
    img.pixels()
        .iter()
        .map(|p| {
            let l = luma(p[0] as f32, p[1] as f32, p[2] as f32) / 255.0;
            let k = ((l - th) / (1.0 - th)).max(0.0);
            [
                p[0] as f32 / 255.0 * k,
                p[1] as f32 / 255.0 * k,
                p[2] as f32 / 255.0 * k,
            ]
        })
        .collect()
}

/// Elliptical glow: `aspect` stretches it along `angle`, `falloff` (0..1) makes it
/// fade faster from the source.
pub fn epsilon_glow(
    img: &mut Image,
    threshold: f32,
    radius: u32,
    intensity: f32,
    aspect: f32,
    angle: f32,
    falloff: f32,
) {
    let (w, h) = (img.width() as i64, img.height() as i64);
    let bright = bright_pass(img, threshold);
    let r = radius.max(1) as f32;
    let (ca, sa) = (angle.to_radians().cos(), angle.to_radians().sin());
    let aspect = aspect.clamp(0.1, 10.0);
    // Sample offsets on rings of an ellipse, with weights fading outwards.
    let mut taps: Vec<(i64, i64, f32)> = Vec::new();
    let rings = 6;
    for ri in 1..=rings {
        let d = ri as f32 / rings as f32;
        let n = 6 + ri * 4;
        let wgt = (1.0 - d).powf(1.0 + falloff.clamp(0.0, 1.0) * 4.0) / n as f32;
        for k in 0..n {
            let t = k as f32 / n as f32 * std::f32::consts::TAU;
            let (u, v) = (
                t.cos() * r * d * aspect.sqrt(),
                t.sin() * r * d / aspect.sqrt(),
            );
            let (dx, dy) = (u * ca - v * sa, u * sa + v * ca);
            taps.push((dx.round() as i64, dy.round() as i64, wgt));
        }
    }
    let total: f32 = 1.0 + taps.iter().map(|t| t.2).sum::<f32>();
    let mut glow = vec![[0f32; 3]; bright.len()];
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            let mut acc = bright[i];
            for &(dx, dy, wgt) in &taps {
                let (sx, sy) = (x + dx, y + dy);
                if sx >= 0 && sy >= 0 && sx < w && sy < h {
                    let b = bright[(sy * w + sx) as usize];
                    acc[0] += b[0] * wgt;
                    acc[1] += b[1] * wgt;
                    acc[2] += b[2] * wgt;
                }
            }
            glow[i] = acc.map(|c| c / total * intensity * 2.5);
        }
    }
    for y in 0..h as u32 {
        for x in 0..w as u32 {
            let g = glow[(y as i64 * w + x as i64) as usize];
            let b = get_f(img, x, y);
            put_f(img, x, y, BlendMode::Screen.blend(b, g));
        }
    }
}

/// Light streaks: bright pixels leave trails along `axis`. `stagger` varies the trail
/// length per line; `gleam` > 0 adds light, < 0 darkens instead ("gloom").
#[allow(clippy::too_many_arguments)]
pub fn neo_glow(
    img: &mut Image,
    axis: Axis,
    length: u32,
    offset: i32,
    stagger: f32,
    gleam: f32,
    falloff: f32,
    seed: u32,
) {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let bright = bright_pass(img, 0.5);
    let mut trail = vec![[0f32; 3]; w * h];
    let len = length.max(1) as f32;
    let streak =
        |line: usize, n: usize, idx: &dyn Fn(usize) -> usize, trail: &mut Vec<[f32; 3]>| {
            let l = len * (1.0 - stagger.clamp(0.0, 1.0) * hash(line as i32, 7, seed));
            let decay = (-(1.0 + falloff.clamp(0.0, 1.0) * 4.0) / l.max(1.0)).exp();
            for dir in [1i64, -1] {
                let mut acc = [0f32; 3];
                let range: Box<dyn Iterator<Item = usize>> = if dir == 1 {
                    Box::new(0..n)
                } else {
                    Box::new((0..n).rev())
                };
                for i in range {
                    let src = i as i64 - offset as i64 * dir;
                    let b = if src >= 0 && (src as usize) < n {
                        bright[idx(src as usize)]
                    } else {
                        [0.0; 3]
                    };
                    for c in 0..3 {
                        acc[c] = (acc[c] * decay).max(b[c]);
                    }
                    let t = &mut trail[idx(i)];
                    for c in 0..3 {
                        t[c] = t[c].max(acc[c]);
                    }
                }
            }
        };
    if matches!(axis, Axis::Horizontal | Axis::Both) {
        for y in 0..h {
            streak(y, w, &|x| y * w + x, &mut trail);
        }
    }
    if matches!(axis, Axis::Vertical | Axis::Both) {
        for x in 0..w {
            streak(x + 100_003, h, &|y| y * w + x, &mut trail);
        }
    }
    let k = gleam.clamp(-1.0, 1.0);
    for y in 0..h {
        for x in 0..w {
            let t = trail[y * w + x];
            let b = get_f(img, x as u32, y as u32);
            let out = if k >= 0.0 {
                BlendMode::Screen.blend(b, t.map(|c| c * k * 1.5))
            } else {
                let m = (t[0] + t[1] + t[2]) / 3.0 * -k;
                b.map(|c| c * (1.0 - m))
            };
            put_f(img, x as u32, y as u32, out);
        }
    }
}

pub fn tint(img: &mut Image, color: &str, mode: BlendMode, opacity: f32) {
    let c = Rgb::from_hex(color).unwrap_or(Rgb(255, 122, 69));
    let t = [c.0 as f32 / 255.0, c.1 as f32 / 255.0, c.2 as f32 / 255.0];
    let o = opacity.clamp(0.0, 1.0);
    for y in 0..img.height() {
        for x in 0..img.width() {
            let b = get_f(img, x, y);
            let m = mode.blend(b, t);
            put_f(img, x, y, std::array::from_fn(|i| b[i] + (m[i] - b[i]) * o));
        }
    }
}

/// Barrel (`strength` > 0) or pincushion (< 0) curvature around a centre (0..1),
/// along one axis or both, with `zoom` to fill the frame.
pub fn lens_curve(img: &mut Image, strength: f32, zoom: f32, cx: f32, cy: f32, axis: Axis) {
    let src = img.clone();
    let (w, h) = (img.width() as f32, img.height() as f32);
    let z = zoom.max(0.05);
    let s = strength.clamp(-1.0, 1.0);
    for y in 0..img.height() {
        for x in 0..img.width() {
            let u = (x as f32 + 0.5) / w - cx;
            let v = (y as f32 + 0.5) / h - cy;
            let (fu, fv) = match axis {
                Axis::Both => {
                    let f = 1.0 + s * (u * u + v * v) * 2.0;
                    (f, f)
                }
                Axis::Horizontal => (1.0 + s * v * v * 4.0, 1.0),
                Axis::Vertical => (1.0, 1.0 + s * u * u * 4.0),
            };
            let (su, sv) = (u * fu / z + cx, v * fv / z + cy);
            let p = if (0.0..1.0).contains(&su) && (0.0..1.0).contains(&sv) {
                src.get((su * w) as u32, (sv * h) as u32)
            } else {
                [0, 0, 0, 255]
            };
            img.set(x, y, p);
        }
    }
}

pub fn vignette(img: &mut Image, amount: f32, size: f32, softness: f32) {
    let (w, h) = (img.width() as f32, img.height() as f32);
    let a = amount.clamp(-1.0, 1.0);
    let (lo, hi) = (
        size.clamp(0.0, 1.5),
        size.clamp(0.0, 1.5) + softness.max(0.01),
    );
    for y in 0..img.height() {
        for x in 0..img.width() {
            let (u, v) = (
                (x as f32 + 0.5) / w * 2.0 - 1.0,
                (y as f32 + 0.5) / h * 2.0 - 1.0,
            );
            let d = (u * u + v * v).sqrt() / std::f32::consts::SQRT_2;
            let t = ((d - lo) / (hi - lo)).clamp(0.0, 1.0);
            let t = t * t * (3.0 - 2.0 * t);
            let b = get_f(img, x, y);
            let out = if a >= 0.0 {
                b.map(|c| c * (1.0 - a * t))
            } else {
                b.map(|c| c + (1.0 - c) * -a * t)
            };
            put_f(img, x, y, out);
        }
    }
}

/// Film grain: smooth noise of a given grain `size` (pixels).
pub fn grain(img: &mut Image, amount: f32, size: f32, monochrome: bool, seed: u32) {
    let s = size.max(0.5);
    let a = amount.clamp(0.0, 1.0);
    for y in 0..img.height() {
        for x in 0..img.width() {
            let (fx, fy) = (x as f32 / s, y as f32 / s);
            let n = |k: u32| value_noise(fx, fy, seed.wrapping_add(k * 7919)) - 0.5;
            let g = if monochrome {
                let v = n(0);
                [v, v, v]
            } else {
                [n(0), n(1), n(2)]
            };
            let b = get_f(img, x, y);
            put_f(img, x, y, std::array::from_fn(|i| b[i] + g[i] * a));
        }
    }
}

/// Each channel moved along `angle` by `distance` times its own factor (-1..1).
pub fn channel_shift(img: &mut Image, distance: f32, angle: f32, k: [f32; 3]) {
    let src = img.clone();
    let (w, h) = (img.width() as i64, img.height() as i64);
    let (dx, dy) = (
        angle.to_radians().cos() * distance,
        -angle.to_radians().sin() * distance,
    );
    let offs: [(i64, i64); 3] =
        std::array::from_fn(|c| ((dx * k[c]).round() as i64, (dy * k[c]).round() as i64));
    for y in 0..h {
        for x in 0..w {
            let mut p = src.get(x as u32, y as u32);
            for (c, (ox, oy)) in offs.iter().enumerate() {
                let sx = (x - ox).clamp(0, w - 1) as u32;
                let sy = (y - oy).clamp(0, h - 1) as u32;
                p[c] = src.get(sx, sy)[c];
            }
            img.set(x as u32, y as u32, p);
        }
    }
}

/// Extra JPEG-style damage, each 0..1: shifted block rows, swapped channels per block,
/// offset scanlines, blocks copied from elsewhere, and interlaced line corruption.
pub fn jpeg_damage(
    img: &mut Image,
    block_shift: f32,
    channel_swap: f32,
    scanline_offset: f32,
    block_scramble: f32,
    interlace: f32,
    seed: u32,
) {
    let (w, h) = (img.width(), img.height());
    if w < 8 || h < 8 {
        return;
    }
    let mut rng = Rng::new(seed ^ 0x51ED);
    if block_shift > 0.0 {
        let src = img.clone();
        for by in (0..h).step_by(8) {
            if rng.f() >= block_shift {
                continue;
            }
            let shift = (1 + rng.next() % (w / 32).max(1)) * 8;
            for y in by..(by + 8).min(h) {
                for x in 0..w {
                    img.set(x, y, src.get((x + w - shift % w) % w, y));
                }
            }
        }
    }
    if channel_swap > 0.0 {
        for by in (0..h).step_by(8) {
            for bx in (0..w).step_by(8) {
                if rng.f() >= channel_swap {
                    continue;
                }
                let rot = 1 + (rng.next() % 2) as usize;
                for y in by..(by + 8).min(h) {
                    for x in bx..(bx + 8).min(w) {
                        let p = img.get(x, y);
                        img.set(x, y, [p[rot % 3], p[(rot + 1) % 3], p[(rot + 2) % 3], p[3]]);
                    }
                }
            }
        }
    }
    if block_scramble > 0.0 {
        let src = img.clone();
        let (nbx, nby) = (w / 8, h / 8);
        for by in 0..nby {
            for bx in 0..nbx {
                if rng.f() >= block_scramble {
                    continue;
                }
                let (sx, sy) = (rng.next() % nbx, rng.next() % nby);
                for y in 0..8 {
                    for x in 0..8 {
                        img.set(bx * 8 + x, by * 8 + y, src.get(sx * 8 + x, sy * 8 + y));
                    }
                }
            }
        }
    }
    if scanline_offset > 0.0 {
        let src = img.clone();
        for y in 0..h {
            if rng.f() >= scanline_offset * 0.5 {
                continue;
            }
            let shift = rng.next() % 24 + 1;
            for x in 0..w {
                img.set(x, y, src.get((x + w - shift % w) % w, y));
            }
        }
    }
    if interlace > 0.0 {
        let src = img.clone();
        for band in (0..h).step_by(16) {
            if rng.f() >= interlace {
                continue;
            }
            let shift = rng.next() % 12 + 2;
            for y in (band..(band + 16).min(h)).filter(|y| y % 2 == 1) {
                for x in 0..w {
                    // Odd lines repeat the line above, slid sideways.
                    img.set(x, y, src.get((x + shift) % w, y - 1));
                }
            }
        }
    }
}

/// A texture multiplied over the image (1 = untouched paper, 0 = ink).
pub fn subtexture(img: &mut Image, pattern: Texture, scale: f32, strength: f32, angle: f32) {
    let s = scale.max(1.0);
    let (ca, sa) = (angle.to_radians().cos(), angle.to_radians().sin());
    let k = strength.clamp(0.0, 1.0);
    let line = |t: f32| {
        let f = t.rem_euclid(1.0);
        ((f - 0.5).abs() * 2.0 - 0.35).clamp(0.0, 0.3) / 0.3
    };
    for y in 0..img.height() {
        for x in 0..img.width() {
            let (u, v) = (
                (x as f32 * ca + y as f32 * sa) / s,
                (-(x as f32) * sa + y as f32 * ca) / s,
            );
            let t = match pattern {
                Texture::Lines => line(v),
                Texture::Grid => line(u).min(line(v)),
                Texture::Diagonal => line((u + v) * std::f32::consts::FRAC_1_SQRT_2),
                Texture::Crosshatch => line((u + v) * std::f32::consts::FRAC_1_SQRT_2)
                    .min(line((u - v) * std::f32::consts::FRAC_1_SQRT_2)),
                Texture::Dots => {
                    let (fu, fv) = (u.rem_euclid(1.0) - 0.5, v.rem_euclid(1.0) - 0.5);
                    ((fu * fu + fv * fv).sqrt() * 4.0 - 0.8).clamp(0.0, 1.0)
                }
                Texture::Noise => value_noise(u, v, 77),
            };
            let m = 1.0 - k * (1.0 - t);
            let b = get_f(img, x, y);
            put_f(img, x, y, b.map(|c| c * m));
        }
    }
}

/// Photocopier look: hard grey contrast, toner speckles, streaks along the paper path
/// and darker edges.
pub fn photocopy(img: &mut Image, contrast: f32, toner: f32, streaks: f32, seed: u32) {
    let (w, h) = (img.width(), img.height());
    let mut grey = img.clone();
    box_blur(&mut grey, 1);
    let c = 1.0 + contrast.clamp(0.0, 1.0) * 6.0;
    // Columns with a streak, and how dark each is.
    let cols: Vec<f32> = (0..w)
        .map(|x| {
            let n = value_noise(x as f32 / 3.0, 0.5, seed ^ 0x5EED);
            ((n - (1.0 - streaks.clamp(0.0, 1.0) * 0.35)) * 4.0).clamp(0.0, 0.6)
        })
        .collect();
    for y in 0..h {
        for x in 0..w {
            let p = grey.get(x, y);
            let l = luma(p[0] as f32, p[1] as f32, p[2] as f32) / 255.0;
            let mut v = ((l - 0.5) * c + 0.5).clamp(0.0, 1.0);
            // Uneven toner and darker edges.
            let (u, q) = (x as f32 / w as f32 - 0.5, y as f32 / h as f32 - 0.5);
            let edge = ((u.abs().max(q.abs()) - 0.38) * 4.0).clamp(0.0, 0.5);
            v -= edge * 0.6 + (value_noise(x as f32 / 50.0, y as f32 / 50.0, seed) - 0.5) * 0.15;
            v -= cols[x as usize] * value_noise(0.5, y as f32 / 30.0, seed ^ x);
            // Speckles: black dust on light areas, dropouts in dark ones.
            let r = hash(x as i32, y as i32, seed);
            let t = toner.clamp(0.0, 1.0) * 0.008;
            if r < t {
                v = 0.0;
            } else if r > 1.0 - t * 0.5 && v < 0.4 {
                v = 0.85;
            }
            put_f(img, x, y, [v, v, v]);
        }
    }
}

/// Waveform glitch: rows pushed sideways by a sine wave, with noisy jitter and a
/// colour fringe where the signal tears. `amplitude` in pixels, `frequency` in waves
/// per image height, `phase` 0..1 (animate it to make the wave travel).
pub fn waveform(
    img: &mut Image,
    amplitude: f32,
    frequency: f32,
    phase: f32,
    jitter: f32,
    split: f32,
    seed: u32,
) {
    let src = img.clone();
    let (w, h) = (img.width() as i64, img.height() as i64);
    for y in 0..h {
        let t = y as f32 / h as f32;
        let wave = (std::f32::consts::TAU * (t * frequency + phase)).sin();
        let n = value_noise(y as f32 / 3.0, phase * 7.0, seed) - 0.5;
        let off = amplitude * wave + jitter * amplitude * 2.0 * n;
        let fringe = split * off * 0.25;
        for x in 0..w {
            let at = |dx: f32| {
                let sx = (x as f32 - dx).round() as i64;
                src.get(sx.rem_euclid(w) as u32, y as u32)
            };
            let (r, g, b) = (at(off + fringe), at(off), at(off - fringe));
            let a = src.get(x as u32, y as u32)[3];
            img.set(x as u32, y as u32, [r[0], g[1], b[2], a]);
        }
    }
}

/// CRT scanlines: darker lines every `spacing` pixels, a soft bloom on bright rows and
/// optional RGB phosphor stripes.
pub fn scanlines(img: &mut Image, spacing: f32, darkness: f32, phosphor: f32, roll: f32) {
    let s = spacing.max(2.0);
    let (w, h) = (img.width(), img.height());
    for y in 0..h {
        let v = ((y as f32 + roll * s) / s).fract();
        // Dark at the line edges, full brightness in the middle of each line.
        let line = 1.0 - darkness.clamp(0.0, 1.0) * (1.0 - (v * std::f32::consts::PI).sin());
        for x in 0..w {
            let mut c = get_f(img, x, y);
            let m = [0usize, 1, 2].map(|i| {
                if (x as usize) % 3 == i {
                    1.0
                } else {
                    1.0 - phosphor.clamp(0.0, 1.0) * 0.5
                }
            });
            for i in 0..3 {
                c[i] *= line * m[i] * (1.0 + phosphor * 0.25);
            }
            put_f(img, x, y, c);
        }
    }
}

/// Bit crush: fewer bits per channel, plus random flipped bits in `corruption` of the
/// pixels (bytes read wrong), in runs along the row.
pub fn bit_crush(img: &mut Image, bits: u32, corruption: f32, seed: u32) {
    let bits = bits.clamp(1, 8);
    let mask = (0xFFu32 << (8 - bits)) as u8;
    let mut rng = Rng::new(seed);
    let (w, h) = (img.width(), img.height());
    let mut run = 0u32;
    let mut flip = 0u8;
    for y in 0..h {
        for x in 0..w {
            let mut p = img.get(x, y);
            for c in &mut p[..3] {
                *c &= mask;
            }
            if run == 0 && rng.f() < corruption.clamp(0.0, 1.0) * 0.02 {
                run = 1 + rng.next() % (w / 4).max(2);
                flip = 1u8 << (rng.next() % 8);
            }
            if run > 0 {
                run -= 1;
                let ch = (y as usize + run as usize) % 3;
                p[ch] ^= flip;
            }
            img.set(x, y, p);
        }
    }
}

/// VHS tracking error: a band of rows that slips sideways with noise, colour bleed and
/// a bright head-switching line. `position` 0..1 places the band (animate it to roll).
pub fn vhs(
    img: &mut Image,
    position: f32,
    height: f32,
    shift: f32,
    noise: f32,
    bleed: f32,
    seed: u32,
) {
    let src = img.clone();
    let (w, h) = (img.width() as i64, img.height() as i64);
    let band_h = (height.clamp(0.0, 1.0) * h as f32).max(1.0);
    let top = position.rem_euclid(1.0) * h as f32 - band_h / 2.0;
    let bl = (bleed.max(0.0) * 6.0) as i64;
    for y in 0..h {
        let d = (y as f32 - top) / band_h;
        let inside = (0.0..=1.0).contains(&d);
        let k = if inside {
            (d * std::f32::consts::PI).sin()
        } else {
            0.0
        };
        let off = shift * k * (0.6 + 0.8 * hash(0, y as i32, seed));
        for x in 0..w {
            let sx = ((x as f32 - off).round() as i64).rem_euclid(w);
            let mut c = get_f(&src, sx as u32, y as u32);
            // Chroma bleeds to the right: average colour from a few pixels back.
            if bl > 0 {
                let mut acc = [0f32; 3];
                for i in 0..=bl {
                    let q = get_f(&src, (sx - i).rem_euclid(w) as u32, y as u32);
                    for j in 0..3 {
                        acc[j] += q[j];
                    }
                }
                let l = luma(c[0], c[1], c[2]);
                let al = luma(acc[0], acc[1], acc[2]) / (bl + 1) as f32;
                for j in 0..3 {
                    c[j] = l + (acc[j] / (bl + 1) as f32 - al);
                }
            }
            if inside {
                let n = hash(x as i32, y as i32, seed ^ 0xA5A5);
                let v = noise * k * (n - 0.5) * 1.5;
                for ch in &mut c {
                    *ch += v;
                }
                if d > 0.92 {
                    // Head-switching streak at the bottom of the band.
                    c = c.map(|v| v * 0.5 + 0.5);
                }
            }
            put_f(img, x as u32, y as u32, c);
        }
    }
}

/// Painted look ("mixed media"): a Kuwahara filter flattens areas into brush-like
/// patches, then a canvas weave and directional brush streaks are laid over.
pub fn paint(img: &mut Image, radius: u32, canvas: f32, strokes: f32, seed: u32) {
    let r = radius.clamp(1, 12) as i64;
    let src = img.clone();
    let (w, h) = (img.width() as i64, img.height() as i64);
    // Summed-area tables of colour and luma² for fast quadrant statistics.
    let (sw, sh) = ((w + 1) as usize, (h + 1) as usize);
    let mut sum = vec![[0f64; 4]; sw * sh];
    for y in 0..h as usize {
        let mut row = [0f64; 4];
        for x in 0..w as usize {
            let p = src.get(x as u32, y as u32);
            let l = luma(p[0] as f32, p[1] as f32, p[2] as f32) as f64;
            row[0] += p[0] as f64;
            row[1] += p[1] as f64;
            row[2] += p[2] as f64;
            row[3] += l * l;
            let above = sum[y * sw + x + 1];
            sum[(y + 1) * sw + x + 1] = [0, 1, 2, 3].map(|i| row[i] + above[i]);
        }
    }
    let lsum = {
        let mut s = vec![0f64; sw * sh];
        for y in 0..h as usize {
            let mut row = 0f64;
            for x in 0..w as usize {
                let p = src.get(x as u32, y as u32);
                row += luma(p[0] as f32, p[1] as f32, p[2] as f32) as f64;
                s[(y + 1) * sw + x + 1] = row + s[y * sw + x + 1];
            }
        }
        s
    };
    let rect = |x0: i64, y0: i64, x1: i64, y1: i64| {
        let (x0, y0) = (x0.clamp(0, w) as usize, y0.clamp(0, h) as usize);
        let (x1, y1) = (x1.clamp(0, w) as usize, y1.clamp(0, h) as usize);
        let n = ((x1 - x0) * (y1 - y0)).max(1) as f64;
        let g = |t: &Vec<[f64; 4]>, i: usize| {
            t[y1 * sw + x1][i] - t[y0 * sw + x1][i] - t[y1 * sw + x0][i] + t[y0 * sw + x0][i]
        };
        let l = lsum[y1 * sw + x1] - lsum[y0 * sw + x1] - lsum[y1 * sw + x0] + lsum[y0 * sw + x0];
        let mean_l = l / n;
        let var = g(&sum, 3) / n - mean_l * mean_l;
        ([g(&sum, 0) / n, g(&sum, 1) / n, g(&sum, 2) / n], var)
    };
    for y in 0..h {
        for x in 0..w {
            let quads = [
                rect(x - r, y - r, x + 1, y + 1),
                rect(x, y - r, x + r + 1, y + 1),
                rect(x - r, y, x + 1, y + r + 1),
                rect(x, y, x + r + 1, y + r + 1),
            ];
            let best = quads
                .iter()
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|q| q.0)
                .unwrap_or([0.0; 3]);
            let mut c = best.map(|v| v as f32 / 255.0);
            // Canvas weave.
            let weave = ((x as f32 * 1.7).sin() * (y as f32 * 1.7).cos()) * 0.5 + 0.5;
            let grain = hash(x as i32 / 2, y as i32 / 2, seed);
            let k = 1.0 - canvas.clamp(0.0, 1.0) * 0.18 * (weave * 0.6 + grain * 0.4);
            // Brush streaks: noise stretched along a direction that drifts over the image.
            let ang = value_noise(x as f32 / 80.0, y as f32 / 80.0, seed) * std::f32::consts::PI;
            let (ca, sa) = (ang.cos(), ang.sin());
            let u = x as f32 * ca + y as f32 * sa;
            let v = -(x as f32) * sa + y as f32 * ca;
            let streak = value_noise(u / 12.0, v / 1.5, seed ^ 0xB7) - 0.5;
            let m = k * (1.0 + strokes.clamp(0.0, 1.0) * 0.25 * streak);
            for ch in &mut c {
                *ch *= m;
            }
            put_f(img, x as u32, y as u32, c);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_image() -> Image {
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
        let base = test_image();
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
        let mut img = test_image();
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
            let mut img = test_image();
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
        let mut img = test_image();
        photocopy(&mut img, 0.7, 0.5, 0.5, 2);
        assert!(img.pixels().iter().all(|p| p[0] == p[1] && p[1] == p[2]));
    }
}
