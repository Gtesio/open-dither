//! Colour and lens: tint, channel shifts, lens curvature, vignette.

use super::{get_f, put_f, Axis, BlendMode};
use crate::{Image, Rgb};

pub(super) fn tint(img: &mut Image, color: &str, mode: BlendMode, opacity: f32) {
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

pub(super) fn chromatic(img: &mut Image, ox: f32, oy: f32, radial: bool) {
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

/// Each channel moved along `angle` by `distance` times its own factor (-1..1).
pub(super) fn channel_shift(img: &mut Image, distance: f32, angle: f32, k: [f32; 3]) {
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

/// Barrel (`strength` > 0) or pincushion (< 0) curvature around a centre (0..1),
/// along one axis or both, with `zoom` to fill the frame.
pub(super) fn lens_curve(img: &mut Image, strength: f32, zoom: f32, cx: f32, cy: f32, axis: Axis) {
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

pub(super) fn vignette(img: &mut Image, amount: f32, size: f32, softness: f32) {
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
