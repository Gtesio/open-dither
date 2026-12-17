//! Grain and texture: paper, noise, film grain, overlay patterns, photocopy, paint.

use super::{get_f, put_f, Texture};
use crate::adjust::box_blur;
use crate::color::pixel_luma;
use crate::noise::{hash, hash_u32, value_noise};
use crate::Image;

pub(super) fn paper(img: &mut Image, strength: f32, scale: f32, seed: u32) {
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

pub(super) fn noise(img: &mut Image, amount: f32, monochrome: bool, seed: u32) {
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

/// Film grain: smooth noise of a given grain `size` (pixels).
pub(super) fn grain(img: &mut Image, amount: f32, size: f32, monochrome: bool, seed: u32) {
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

/// A texture multiplied over the image (1 = untouched paper, 0 = ink).
pub(super) fn subtexture(img: &mut Image, pattern: Texture, scale: f32, strength: f32, angle: f32) {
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
pub(super) fn photocopy(img: &mut Image, contrast: f32, toner: f32, streaks: f32, seed: u32) {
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
            let l = pixel_luma(&p) / 255.0;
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

/// Painted look ("mixed media"): a Kuwahara filter flattens areas into brush-like
/// patches, then a canvas weave and directional brush streaks are laid over.
pub(super) fn paint(img: &mut Image, radius: u32, canvas: f32, strokes: f32, seed: u32) {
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
            let l = pixel_luma(&p) as f64;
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
                row += pixel_luma(&p) as f64;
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

/// Temporal variation: `pattern`'s thresholds (scaled up by `scale`) added to every
/// pixel, shifted to a new random place `speed` times per frame and cross-faded in
/// between.
pub(super) fn temporal(
    img: &mut Image,
    pattern: crate::dither::Matrix,
    intensity: f32,
    speed: f32,
    scale: f32,
    frame: u32,
) {
    let amp = intensity.clamp(0.0, 5.0) * 40.0;
    if amp == 0.0 {
        return;
    }
    let map = pattern.map();
    let s = scale.clamp(1.0, 16.0);
    let phase = frame as f32 * speed.clamp(0.0, 4.0);
    let (step, mix) = (phase.floor() as u32, phase.fract());
    let shift = |i: u32| {
        let h = hash_u32(i, 0, 0x7e3a);
        ((h & 0xffff) as usize, (h >> 16) as usize)
    };
    let (a, b) = (shift(step), shift(step + 1));
    let w = img.width() as usize;
    for (i, p) in img.pixels_mut().iter_mut().enumerate() {
        let (x, y) = (((i % w) as f32 / s) as usize, ((i / w) as f32 / s) as usize);
        let n0 = map.at(x + a.0, y + a.1);
        let n = if mix > 0.0 {
            n0 + (map.at(x + b.0, y + b.1) - n0) * mix
        } else {
            n0
        };
        let d = n * amp;
        for c in p.iter_mut().take(3) {
            *c = (*c as f32 + d).round().clamp(0.0, 255.0) as u8;
        }
    }
}
