//! Image adjustments applied before dithering.

use crate::color::luma;
use crate::Image;

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct Adjustments {
    /// -1.0 ..= 1.0, added to every channel.
    pub brightness: f32,
    /// Multiplies every channel (0 = black, 1 = neutral, 2 = twice as bright), like
    /// CSS `brightness()`. Applied before contrast.
    pub exposure: f32,
    /// -1.0 ..= 1.0, 0 is neutral.
    pub contrast: f32,
    /// > 0, 1 is neutral. Values above 1 brighten mid-tones.
    pub gamma: f32,
    /// -1.0 (greyscale) ..= 1.0 (double), 0 is neutral.
    pub saturation: f32,
    /// -1.0 ..= 1.0: pulls highlights down or pushes them up, 0 is neutral.
    pub highlights: f32,
    /// Hue rotation in degrees.
    pub hue: f32,
    /// 0..=1, median-filter noise removal (applied first).
    pub denoise: f32,
    /// Box-blur radius in pixels (applied twice, close to a Gaussian). 0 is off.
    pub blur: u32,
    /// Unsharp-mask amount, 0 is off, ~1 is strong.
    pub sharpen: f32,
    pub invert: bool,
    /// Levels: input black point, 0..1 (0 = neutral). Tones below become black.
    pub black: f32,
    /// Levels: input white point, 0..1 (1 = neutral). Tones above become white.
    pub white: f32,
    /// Tone curve control points `[input, output]` in 0..1, sorted by input.
    /// Empty (or only the two corners) is neutral. Smooth monotone interpolation.
    pub curve: Vec<[f32; 2]>,
}

impl Default for Adjustments {
    fn default() -> Self {
        Self {
            brightness: 0.0,
            exposure: 1.0,
            contrast: 0.0,
            gamma: 1.0,
            saturation: 0.0,
            highlights: 0.0,
            hue: 0.0,
            denoise: 0.0,
            blur: 0,
            sharpen: 0.0,
            invert: false,
            black: 0.0,
            white: 1.0,
            curve: Vec::new(),
        }
    }
}

impl Adjustments {
    pub fn is_identity(&self) -> bool {
        let mut d = Self::default();
        d.curve.clone_from(&self.curve);
        *self == d && curve_is_identity(&self.curve)
    }

    pub fn apply(&self, img: &mut Image) {
        if self.is_identity() {
            return;
        }
        if self.denoise > 0.0 {
            denoise(img, self.denoise.clamp(0.0, 1.0));
        }
        if self.blur > 0 {
            box_blur(img, self.blur);
            box_blur(img, self.blur);
        }
        if self.sharpen > 0.0 {
            let mut soft = img.clone();
            box_blur(&mut soft, 1);
            let k = self.sharpen;
            for (p, s) in img.pixels_mut().iter_mut().zip(soft.pixels()) {
                for c in 0..3 {
                    let v = p[c] as f32 + (p[c] as f32 - s[c] as f32) * k;
                    p[c] = v.round().clamp(0.0, 255.0) as u8;
                }
            }
        }
        if self.hue != 0.0 {
            // Rotation around the grey axis (keeps lightness roughly constant).
            let a = self.hue.to_radians();
            let (c, s) = (a.cos(), a.sin());
            let k = 1.0 / 3.0;
            let sq = (1.0f32 / 3.0).sqrt();
            let m = [
                [
                    c + (1.0 - c) * k,
                    k * (1.0 - c) - sq * s,
                    k * (1.0 - c) + sq * s,
                ],
                [
                    k * (1.0 - c) + sq * s,
                    c + k * (1.0 - c),
                    k * (1.0 - c) - sq * s,
                ],
                [
                    k * (1.0 - c) - sq * s,
                    k * (1.0 - c) + sq * s,
                    c + k * (1.0 - c),
                ],
            ];
            for p in img.pixels_mut() {
                let v = [p[0] as f32, p[1] as f32, p[2] as f32];
                for (o, row) in p[..3].iter_mut().zip(m) {
                    *o = (row[0] * v[0] + row[1] * v[1] + row[2] * v[2])
                        .round()
                        .clamp(0.0, 255.0) as u8;
                }
            }
        }
        if self.saturation != 0.0 {
            let s = 1.0 + self.saturation.clamp(-1.0, 1.0);
            for p in img.pixels_mut() {
                let y = luma(p[0] as f32, p[1] as f32, p[2] as f32);
                for v in &mut p[..3] {
                    *v = (y + (*v as f32 - y) * s).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
        // Tone curve as a 256-entry lookup table: same result for every channel.
        let c = self.contrast.clamp(-1.0, 1.0);
        let contrast_k = if c >= 0.0 {
            1.0 / (1.0 - c * 0.99)
        } else {
            1.0 + c
        };
        let inv_gamma = 1.0 / self.gamma.max(0.01);
        let (black, white) = (self.black.clamp(0.0, 1.0), self.white.clamp(0.0, 1.0));
        let span = (white - black).max(1.0 / 255.0);
        let curve = (!curve_is_identity(&self.curve)).then(|| Curve::new(&self.curve));
        let lut: [u8; 256] = std::array::from_fn(|i| {
            let mut v = i as f32 / 255.0;
            v = ((v - black) / span).clamp(0.0, 1.0);
            v = v.powf(inv_gamma) * self.exposure.max(0.0);
            if self.highlights != 0.0 {
                let t = ((v - 0.5) * 2.0).clamp(0.0, 1.0);
                v += self.highlights.clamp(-1.0, 1.0) * 0.5 * t * t;
            }
            v = (v - 0.5) * contrast_k + 0.5 + self.brightness;
            v = v.clamp(0.0, 1.0);
            if let Some(c) = &curve {
                v = c.eval(v);
            }
            if self.invert {
                v = 1.0 - v;
            }
            (v * 255.0).round() as u8
        });
        for p in img.pixels_mut() {
            p[0] = lut[p[0] as usize];
            p[1] = lut[p[1] as usize];
            p[2] = lut[p[2] as usize];
        }
    }
}

fn curve_is_identity(points: &[[f32; 2]]) -> bool {
    points.iter().all(|p| (p[0] - p[1]).abs() < 1e-4)
}

/// Monotone cubic (Fritsch–Carlson) through the control points, with the corners
/// (0,0) and (1,1) added when the points don't reach the ends.
pub struct Curve {
    xs: Vec<f32>,
    ys: Vec<f32>,
    ms: Vec<f32>,
}

impl Curve {
    pub fn new(points: &[[f32; 2]]) -> Self {
        let mut pts: Vec<[f32; 2]> = points
            .iter()
            .map(|p| [p[0].clamp(0.0, 1.0), p[1].clamp(0.0, 1.0)])
            .collect();
        pts.sort_by(|a, b| a[0].total_cmp(&b[0]));
        pts.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-4);
        if pts.first().is_none_or(|p| p[0] > 1e-4) {
            pts.insert(0, [0.0, 0.0]);
        }
        if pts.last().is_none_or(|p| p[0] < 1.0 - 1e-4) {
            pts.push([1.0, 1.0]);
        }
        let xs: Vec<f32> = pts.iter().map(|p| p[0]).collect();
        let ys: Vec<f32> = pts.iter().map(|p| p[1]).collect();
        let n = xs.len();
        let d: Vec<f32> = (0..n - 1)
            .map(|i| (ys[i + 1] - ys[i]) / (xs[i + 1] - xs[i]).max(1e-6))
            .collect();
        let mut ms = vec![0.0; n];
        ms[0] = d[0];
        ms[n - 1] = d[n - 2];
        for i in 1..n - 1 {
            ms[i] = if d[i - 1] * d[i] <= 0.0 {
                0.0
            } else {
                (d[i - 1] + d[i]) / 2.0
            };
        }
        for i in 0..n - 1 {
            if d[i] == 0.0 {
                ms[i] = 0.0;
                ms[i + 1] = 0.0;
                continue;
            }
            let (a, b) = (ms[i] / d[i], ms[i + 1] / d[i]);
            let h = a * a + b * b;
            if h > 9.0 {
                let t = 3.0 / h.sqrt();
                ms[i] = t * a * d[i];
                ms[i + 1] = t * b * d[i];
            }
        }
        Self { xs, ys, ms }
    }

    pub fn eval(&self, x: f32) -> f32 {
        let n = self.xs.len();
        let x = x.clamp(self.xs[0], self.xs[n - 1]);
        let i = self.xs[..n - 1]
            .iter()
            .rposition(|&xi| xi <= x)
            .unwrap_or(0);
        let h = (self.xs[i + 1] - self.xs[i]).max(1e-6);
        let t = (x - self.xs[i]) / h;
        let (t2, t3) = (t * t, t * t * t);
        let y = (2.0 * t3 - 3.0 * t2 + 1.0) * self.ys[i]
            + (t3 - 2.0 * t2 + t) * h * self.ms[i]
            + (-2.0 * t3 + 3.0 * t2) * self.ys[i + 1]
            + (t3 - t2) * h * self.ms[i + 1];
        y.clamp(0.0, 1.0)
    }
}

/// 3×3 median per channel, mixed with the original by `amount`.
fn denoise(img: &mut Image, amount: f32) {
    let src = img.clone();
    let (w, h) = (img.width() as i64, img.height() as i64);
    for y in 0..h {
        for x in 0..w {
            let mut p = src.get(x as u32, y as u32);
            for (c, v) in p[..3].iter_mut().enumerate() {
                let mut win = [0u8; 9];
                let mut i = 0;
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let sx = (x + dx).clamp(0, w - 1) as u32;
                        let sy = (y + dy).clamp(0, h - 1) as u32;
                        win[i] = src.get(sx, sy)[c];
                        i += 1;
                    }
                }
                win.sort_unstable();
                *v = (*v as f32 + (win[4] as f32 - *v as f32) * amount).round() as u8;
            }
            img.set(x as u32, y as u32, p);
        }
    }
}

/// Separable box blur on RGB (alpha untouched), edges clamped.
pub(crate) fn box_blur(img: &mut Image, radius: u32) {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let r = radius as i64;
    let pass = |src: &[[u8; 4]],
                dst: &mut [[u8; 4]],
                len: usize,
                lines: usize,
                idx: &dyn Fn(usize, usize) -> usize| {
        let n = (2 * r + 1) as u32;
        for line in 0..lines {
            let at = |i: i64| src[idx(i.clamp(0, len as i64 - 1) as usize, line)];
            let mut acc = [0u32; 3];
            for i in -r..=r {
                let p = at(i);
                for c in 0..3 {
                    acc[c] += p[c] as u32;
                }
            }
            for i in 0..len {
                let o = &mut dst[idx(i, line)];
                for c in 0..3 {
                    o[c] = ((acc[c] + n / 2) / n) as u8;
                }
                let (add, sub) = (at(i as i64 + r + 1), at(i as i64 - r));
                for c in 0..3 {
                    acc[c] = acc[c] + add[c] as u32 - sub[c] as u32;
                }
            }
        }
    };
    let src = img.pixels().to_vec();
    let mut tmp = src.clone();
    pass(&src, &mut tmp, w, h, &|i, line| line * w + i);
    pass(&tmp, img.pixels_mut(), h, w, &|i, line| i * w + line);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_stretch_and_curve_passes_through_points() {
        let a = Adjustments {
            black: 0.2,
            white: 0.6,
            ..Default::default()
        };
        let mut img = Image::new(3, 1, [0, 0, 0, 255]);
        img.set(0, 0, [51, 51, 51, 255]);
        img.set(1, 0, [102, 102, 102, 255]);
        img.set(2, 0, [153, 153, 153, 255]);
        a.apply(&mut img);
        assert_eq!(img.get(0, 0)[0], 0);
        assert!((img.get(1, 0)[0] as i32 - 128).abs() <= 1);
        assert_eq!(img.get(2, 0)[0], 255);

        let c = Curve::new(&[[0.25, 0.1], [0.75, 0.9]]);
        assert!((c.eval(0.25) - 0.1).abs() < 1e-4);
        assert!((c.eval(0.75) - 0.9).abs() < 1e-4);
        assert!(c.eval(0.0) < 0.01 && c.eval(1.0) > 0.99);
        let mut last = 0.0;
        for i in 0..=100 {
            let y = c.eval(i as f32 / 100.0);
            assert!(y >= last - 1e-5, "monotone");
            last = y;
        }
        assert!(Adjustments {
            curve: vec![[0.0, 0.0], [0.5, 0.5], [1.0, 1.0]],
            ..Default::default()
        }
        .is_identity());
    }

    #[test]
    fn identity_is_a_no_op() {
        let mut img = Image::new(3, 3, [10, 120, 250, 255]);
        let before = img.clone();
        Adjustments::default().apply(&mut img);
        assert_eq!(img, before);
    }

    #[test]
    fn blur_keeps_flat_images_flat_and_softens_edges() {
        let mut flat = Image::new(8, 8, [100, 100, 100, 255]);
        let a = Adjustments {
            blur: 2,
            ..Default::default()
        };
        a.apply(&mut flat);
        assert!(flat.pixels().iter().all(|p| p[0] == 100));

        let mut edge = Image::new(8, 1, [0, 0, 0, 255]);
        for x in 4..8 {
            edge.set(x, 0, [255, 255, 255, 255]);
        }
        Adjustments {
            blur: 1,
            ..Default::default()
        }
        .apply(&mut edge);
        let (l, r) = (edge.get(3, 0)[0], edge.get(4, 0)[0]);
        assert!(l > 0 && r < 255, "{l} {r}");
    }

    #[test]
    fn zero_saturation_gives_grey() {
        let mut img = Image::new(1, 1, [255, 0, 0, 255]);
        Adjustments {
            saturation: -1.0,
            ..Default::default()
        }
        .apply(&mut img);
        let p = img.get(0, 0);
        assert!(p[0] == p[1] && p[1] == p[2]);
    }
}
