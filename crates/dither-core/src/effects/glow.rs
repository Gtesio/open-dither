//! Glows: bloom, elliptical (epsilon) and streak (neo) glows.

use super::{get_f, put_f, Axis, BlendMode};
use crate::adjust::box_blur;
use crate::color::pixel_luma;
use crate::noise::hash;
use crate::Image;

/// Bright parts of the image (0..1 floats), scaled by how far they pass `threshold`.
pub(super) fn bright_pass(img: &Image, threshold: f32) -> Vec<[f32; 3]> {
    let th = threshold.clamp(0.0, 0.99);
    img.pixels()
        .iter()
        .map(|p| {
            let l = pixel_luma(p) / 255.0;
            let k = ((l - th) / (1.0 - th)).max(0.0);
            [
                p[0] as f32 / 255.0 * k,
                p[1] as f32 / 255.0 * k,
                p[2] as f32 / 255.0 * k,
            ]
        })
        .collect()
}

pub(super) fn glow(img: &mut Image, threshold: f32, radius: u32, intensity: f32) {
    let t = threshold.clamp(0.0, 0.999);
    let mut bright = img.clone();
    for p in bright.pixels_mut() {
        let l = pixel_luma(p) / 255.0;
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

/// Elliptical glow: `aspect` stretches it along `angle`, `falloff` (0..1) makes it
/// fade faster from the source.
pub(super) fn epsilon_glow(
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
pub(super) fn neo_glow(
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
