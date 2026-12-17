//! Colour spaces and colour matching.

/// sRGB (0..=255, may be out of range during error diffusion) → OKLab.
/// Input is clamped to the displayable range first.
pub fn srgb_to_oklab(r: f32, g: f32, b: f32) -> [f32; 3] {
    let lin = |c: f32| {
        let c = (c / 255.0).clamp(0.0, 1.0);
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let (r, g, b) = (lin(r), lin(g), lin(b));
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

/// OKLab → sRGB (0..=255, clamped). Inverse of [`srgb_to_oklab`].
pub fn oklab_to_srgb(lab: [f32; 3]) -> [f32; 3] {
    let [l, a, b] = lab;
    let l_ = l + 0.396_337_78 * a + 0.215_803_76 * b;
    let m_ = l - 0.105_561_346 * a - 0.063_854_17 * b;
    let s_ = l - 0.089_484_18 * a - 1.291_485_5 * b;
    let (l3, m3, s3) = (l_ * l_ * l_, m_ * m_ * m_, s_ * s_ * s_);
    let r = 4.076_741_7 * l3 - 3.307_711_6 * m3 + 0.230_969_94 * s3;
    let g = -1.268_438 * l3 + 2.609_757_4 * m3 - 0.341_319_38 * s3;
    let bl = -0.004_196_086_3 * l3 - 0.703_418_6 * m3 + 1.707_614_7 * s3;
    let enc = |c: f32| {
        let c = c.clamp(0.0, 1.0);
        let v = if c <= 0.003_130_8 {
            12.92 * c
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        };
        v * 255.0
    };
    [enc(r), enc(g), enc(bl)]
}

/// A colour in OKLCH: lightness 0..=1, chroma (0..≈0.37), hue in degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Oklch {
    pub l: f32,
    pub c: f32,
    pub h: f32,
}

impl Oklch {
    pub fn from_rgb(c: crate::Rgb) -> Self {
        let [l, a, b] = srgb_to_oklab(c.0 as f32, c.1 as f32, c.2 as f32);
        Self {
            l,
            c: (a * a + b * b).sqrt(),
            h: b.atan2(a).to_degrees().rem_euclid(360.0),
        }
    }
    /// To sRGB; out-of-gamut colours are clamped per channel.
    pub fn to_rgb(self) -> crate::Rgb {
        let h = self.h.to_radians();
        let [r, g, b] = oklab_to_srgb([self.l, self.c * h.cos(), self.c * h.sin()]);
        crate::Rgb(r.round() as u8, g.round() as u8, b.round() as u8)
    }
}

/// Rec. 709 luma of an sRGB colour, 0..=255.
#[inline]
pub fn luma(r: f32, g: f32, b: f32) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// [`luma`] of an RGBA pixel, 0..=255.
#[inline]
pub fn pixel_luma(p: &[u8; 4]) -> f32 {
    luma(p[0] as f32, p[1] as f32, p[2] as f32)
}

/// How "closest palette colour" is measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ColorMetric {
    /// Plain Euclidean distance in sRGB. Fastest, least accurate.
    Rgb,
    /// Weighted sRGB distance ("redmean"). Fast, close to what classic dithering
    /// tools do. The default.
    #[default]
    Redmean,
    /// Euclidean distance in OKLab, a perceptually uniform space. Usually better for
    /// colourful palettes; with very few colours it shifts the black/white balance.
    OkLab,
}

impl ColorMetric {
    pub const ALL: [ColorMetric; 3] = [ColorMetric::Redmean, ColorMetric::OkLab, ColorMetric::Rgb];

    pub fn label(self) -> &'static str {
        match self {
            ColorMetric::Rgb => "RGB",
            ColorMetric::Redmean => "Redmean",
            ColorMetric::OkLab => "OKLab (perceptual)",
        }
    }
}

/// A palette prepared for fast nearest-colour lookups with a given metric.
pub struct Matcher {
    metric: ColorMetric,
    /// Palette colours in the metric's space.
    points: Vec<[f32; 3]>,
}

impl Matcher {
    pub fn new(colors: &[crate::Rgb], metric: ColorMetric) -> Self {
        let points = colors
            .iter()
            .map(|c| {
                let (r, g, b) = (c.0 as f32, c.1 as f32, c.2 as f32);
                match metric {
                    ColorMetric::OkLab => srgb_to_oklab(r, g, b),
                    _ => [r, g, b],
                }
            })
            .collect();
        Self { metric, points }
    }

    /// Distance from palette colour `i` to the sRGB colour `(r, g, b)`, in the metric's units.
    pub fn distance(&self, i: usize, r: f32, g: f32, b: f32) -> f32 {
        let p = self.points[i];
        match self.metric {
            ColorMetric::Rgb => (r - p[0]).powi(2) + (g - p[1]).powi(2) + (b - p[2]).powi(2),
            ColorMetric::Redmean => {
                let rm = (r + p[0]) * 0.5;
                let (dr, dg, db) = (r - p[0], g - p[1], b - p[2]);
                (2.0 + rm / 256.0) * dr * dr
                    + 4.0 * dg * dg
                    + (2.0 + (255.0 - rm) / 256.0) * db * db
            }
            ColorMetric::OkLab => {
                let q = srgb_to_oklab(r, g, b);
                (q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2) + (q[2] - p[2]).powi(2)
            }
        }
    }

    /// Like [`Matcher::nearest`], but never returns `skip` (unless it is the only colour).
    pub fn nearest_excluding(&self, r: f32, g: f32, b: f32, skip: usize) -> usize {
        (0..self.points.len())
            .filter(|&i| i != skip)
            .min_by(|&i, &j| {
                self.distance(i, r, g, b)
                    .total_cmp(&self.distance(j, r, g, b))
            })
            .unwrap_or(skip)
    }

    /// Index of the palette colour closest to the sRGB colour `(r, g, b)`.
    #[inline]
    pub fn nearest(&self, r: f32, g: f32, b: f32) -> usize {
        let mut best = 0;
        let mut best_d = f32::INFINITY;
        match self.metric {
            ColorMetric::Rgb => {
                for (i, p) in self.points.iter().enumerate() {
                    let d = (r - p[0]).powi(2) + (g - p[1]).powi(2) + (b - p[2]).powi(2);
                    if d < best_d {
                        best_d = d;
                        best = i;
                    }
                }
            }
            ColorMetric::Redmean => {
                for (i, p) in self.points.iter().enumerate() {
                    let rm = (r + p[0]) * 0.5;
                    let (dr, dg, db) = (r - p[0], g - p[1], b - p[2]);
                    let d = (2.0 + rm / 256.0) * dr * dr
                        + 4.0 * dg * dg
                        + (2.0 + (255.0 - rm) / 256.0) * db * db;
                    if d < best_d {
                        best_d = d;
                        best = i;
                    }
                }
            }
            ColorMetric::OkLab => {
                let q = srgb_to_oklab(r, g, b);
                for (i, p) in self.points.iter().enumerate() {
                    let d = (q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2) + (q[2] - p[2]).powi(2);
                    if d < best_d {
                        best_d = d;
                        best = i;
                    }
                }
            }
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oklab_reference_values() {
        let w = srgb_to_oklab(255.0, 255.0, 255.0);
        assert!((w[0] - 1.0).abs() < 1e-3 && w[1].abs() < 1e-3 && w[2].abs() < 1e-3);
        let k = srgb_to_oklab(0.0, 0.0, 0.0);
        assert!(k[0].abs() < 1e-6);
        // Pure red, reference from Björn Ottosson's post: (0.628, 0.225, 0.126)
        let r = srgb_to_oklab(255.0, 0.0, 0.0);
        assert!(
            (r[0] - 0.628).abs() < 2e-3
                && (r[1] - 0.225).abs() < 2e-3
                && (r[2] - 0.126).abs() < 2e-3
        );
    }

    #[test]
    fn every_metric_finds_exact_match() {
        let pal = crate::Palette::builtins()[7].clone();
        for m in ColorMetric::ALL {
            let mt = Matcher::new(&pal.colors, m);
            for (i, c) in pal.colors.iter().enumerate() {
                assert_eq!(
                    mt.nearest(c.0 as f32, c.1 as f32, c.2 as f32),
                    i,
                    "{}",
                    m.label()
                );
            }
        }
    }
}
