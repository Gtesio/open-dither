//! Woodcut ("medieval") styles: the image is carved into ink lines and solid blacks,
//! like a woodblock print. All styles print the darkest palette colour (ink) on paper.
//! With `tint`, the paper takes the nearest *other* palette colour of the smoothed
//! source, which gives the look of a hand-coloured print.

use crate::color::{luma, Matcher};
use crate::{Image, Palette, Rgb};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum WoodcutStyle {
    /// Large solid blacks, white gouge marks in the mid tones.
    Block,
    /// Lines that follow the light levels of the image, like contour engraving.
    Contour,
    /// Up to four layers of hatching, added as the image gets darker.
    Crosshatch,
    /// Carved outlines with solid shadows.
    Outline,
    /// Parallel lines whose thickness follows darkness and that bend with the forms.
    #[default]
    Parallel,
}

impl WoodcutStyle {
    pub const ALL: [WoodcutStyle; 5] = [
        WoodcutStyle::Block,
        WoodcutStyle::Contour,
        WoodcutStyle::Crosshatch,
        WoodcutStyle::Outline,
        WoodcutStyle::Parallel,
    ];
    pub fn label(self) -> &'static str {
        match self {
            WoodcutStyle::Block => "Woodcut block",
            WoodcutStyle::Contour => "Woodcut contour",
            WoodcutStyle::Crosshatch => "Woodcut crosshatch",
            WoodcutStyle::Outline => "Woodcut outline",
            WoodcutStyle::Parallel => "Woodcut parallel",
        }
    }
}

/// Parameters shared by every woodcut style.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WoodcutParams {
    pub style: WoodcutStyle,
    /// Distance between lines, in pixels.
    pub spacing: f32,
    /// Line angle in degrees.
    pub angle: f32,
    /// Blur radius applied before carving: higher = simpler, bolder shapes.
    pub smoothing: f32,
    /// Colour the paper with the palette (needs 3+ colours).
    pub tint: bool,
}

/// A single-channel f32 buffer.
struct Field {
    w: usize,
    h: usize,
    v: Vec<f32>,
}

impl Field {
    fn darkness(img: &Image) -> Field {
        let v = img
            .pixels()
            .iter()
            .map(|p| 1.0 - luma(p[0] as f32, p[1] as f32, p[2] as f32) / 255.0)
            .collect();
        Field {
            w: img.width() as usize,
            h: img.height() as usize,
            v,
        }
    }
    #[inline]
    fn at(&self, x: i64, y: i64) -> f32 {
        let x = x.clamp(0, self.w as i64 - 1) as usize;
        let y = y.clamp(0, self.h as i64 - 1) as usize;
        self.v[y * self.w + x]
    }
    /// Approximate Gaussian blur: three box-blur passes.
    fn blurred(&self, radius: f32) -> Field {
        let r = radius.round() as i64;
        if r <= 0 {
            return Field {
                w: self.w,
                h: self.h,
                v: self.v.clone(),
            };
        }
        let mut f = Field {
            w: self.w,
            h: self.h,
            v: self.v.clone(),
        };
        for _ in 0..3 {
            f = f.box_pass(r, true).box_pass(r, false);
        }
        f
    }
    fn box_pass(&self, r: i64, horizontal: bool) -> Field {
        let (w, h) = (self.w as i64, self.h as i64);
        let mut out = vec![0.0; self.v.len()];
        let n = (2 * r + 1) as f32;
        let (outer, inner) = if horizontal { (h, w) } else { (w, h) };
        for o in 0..outer {
            let get = |i: i64| {
                if horizontal {
                    self.at(i, o)
                } else {
                    self.at(o, i)
                }
            };
            let mut sum: f32 = (-r..=r).map(get).sum();
            for i in 0..inner {
                let idx = if horizontal { o * w + i } else { i * w + o } as usize;
                out[idx] = sum / n;
                sum += get(i + r + 1) - get(i - r);
            }
        }
        Field {
            w: self.w,
            h: self.h,
            v: out,
        }
    }
    /// Central-difference gradient at (x, y).
    fn gradient(&self, x: i64, y: i64) -> (f32, f32) {
        (
            (self.at(x + 1, y) - self.at(x - 1, y)) * 0.5,
            (self.at(x, y + 1) - self.at(x, y - 1)) * 0.5,
        )
    }
}

/// Distance from the nearest line centre, 0 (on the line) ..= 1 (half-way between lines).
#[inline]
fn line_dist(u: f32, spacing: f32) -> f32 {
    let t = u / spacing;
    (t - t.round()).abs() * 2.0
}

pub fn apply(input: &Image, palette: &Palette, matcher: &Matcher, p: WoodcutParams) -> Image {
    let ink = palette.darkest().unwrap_or(Rgb(0, 0, 0));
    let ink_idx = palette.colors.iter().position(|&c| c == ink).unwrap_or(0);
    let spacing = p.spacing.max(2.0);
    let (w, h) = (input.width() as i64, input.height() as i64);
    let raw = Field::darkness(input);
    let d = raw.blurred(p.smoothing);
    // A much softer field, used to bend lines around forms.
    let coarse = raw.blurred(p.smoothing.max(1.0) + spacing * 1.5);
    let a = p.angle.to_radians();
    let (cos, sin) = (a.cos(), a.sin());

    let mut is_ink = vec![false; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let dk = d.at(x, y).clamp(0.0, 1.0);
            let (fx, fy) = (x as f32, y as f32);
            let u = fx * cos + fy * sin;
            let v = -fx * sin + fy * cos;
            let ink_here = match p.style {
                WoodcutStyle::Parallel => {
                    // Bend lines with the soft shape of the image; thickness = darkness.
                    let bend = coarse.at(x, y) * spacing * 2.5;
                    dk > 0.97 || line_dist(u + bend, spacing) < dk
                }
                WoodcutStyle::Crosshatch => {
                    let layers = [(0.0, 0.15), (90.0, 0.4), (45.0, 0.6), (-45.0, 0.8)];
                    dk > 0.94
                        || layers.iter().any(|&(off, start)| {
                            if dk <= start {
                                return false;
                            }
                            let b = (p.angle + off).to_radians();
                            let uu = fx * b.cos() + fy * b.sin();
                            // Lines start thin and thicken as the tone deepens past `start`.
                            let width = 0.18 + (dk - start) * 0.6;
                            line_dist(uu, spacing) < width
                        })
                }
                WoodcutStyle::Contour => {
                    // Iso-lines of the smoothed tone, at `levels` steps.
                    let levels = (64.0 / spacing).clamp(3.0, 24.0);
                    let val = coarse_mix(&d, &coarse, x, y) * levels;
                    let (gx, gy) = gradient_mix(&d, &coarse, x, y);
                    let g = (gx * gx + gy * gy).sqrt() * levels;
                    let frac = (val - val.round()).abs();
                    // Distance to the iso-line in pixels.
                    let px = if g > 1e-4 { frac / g } else { f32::INFINITY };
                    let width = 0.4 + dk * spacing * 0.35;
                    dk > 0.9 || px < width
                }
                WoodcutStyle::Outline => {
                    let (gx, gy) = d.gradient(x, y);
                    let edge = (gx * gx + gy * gy).sqrt();
                    let threshold = 0.012 / (spacing / 6.0).max(0.3);
                    // Outlines, thin hatching in the half tones, solid shadows.
                    let hatch = dk > 0.45 && line_dist(u, spacing) < 0.12 + (dk - 0.45) * 0.8;
                    dk > 0.8 || edge > threshold || hatch
                }
                WoodcutStyle::Block => {
                    // Bolder shapes: mix in the soft field, wider gouges.
                    let bd = coarse_mix(&d, &coarse, x, y);
                    let (gx, gy) = d.gradient(x, y);
                    let edge = (gx * gx + gy * gy).sqrt() > 0.02;
                    if bd > 0.72 || edge {
                        true
                    } else if bd < 0.32 {
                        false
                    } else {
                        // Mid tones: ink with long white gouges, broken into dashes.
                        let gs = spacing * 1.6;
                        let row = (u / gs).round();
                        let dash = ((v + row * gs * 2.3) / (gs * 4.0)).rem_euclid(1.0);
                        let gouge = (0.72 - bd) / 0.4 * 0.85;
                        !(dash < 0.85 && line_dist(u, gs) < gouge)
                    }
                }
            };
            is_ink[(y * w + x) as usize] = ink_here;
        }
    }

    // Paper colour: plain lightest colour, or nearest non-ink palette colour when tinting.
    let paper_cols: Vec<Rgb> = palette
        .colors
        .iter()
        .copied()
        .filter(|&c| c != ink)
        .collect();
    let tint = p.tint && paper_cols.len() >= 2;
    let plain_paper = palette
        .colors
        .iter()
        .copied()
        .max_by(|a, b| a.luma().total_cmp(&b.luma()))
        .unwrap_or(Rgb(255, 255, 255));
    let soft = if tint {
        Some(blur_rgb(input, p.smoothing + 2.0))
    } else {
        None
    };
    let mut out = input.clone();
    for (i, px) in out.pixels_mut().iter_mut().enumerate() {
        let c = if is_ink[i] {
            ink
        } else if let Some(soft) = &soft {
            let s = soft[i];
            let idx = matcher.nearest_excluding(s[0], s[1], s[2], ink_idx);
            palette.colors[idx]
        } else {
            plain_paper
        };
        *px = [c.0, c.1, c.2, px[3]];
    }
    out
}

fn coarse_mix(d: &Field, coarse: &Field, x: i64, y: i64) -> f32 {
    0.5 * (d.at(x, y) + coarse.at(x, y))
}

fn gradient_mix(d: &Field, coarse: &Field, x: i64, y: i64) -> (f32, f32) {
    let (a, b) = d.gradient(x, y);
    let (c, e) = coarse.gradient(x, y);
    (0.5 * (a + c), 0.5 * (b + e))
}

fn blur_rgb(img: &Image, radius: f32) -> Vec<[f32; 3]> {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let channel = |k: usize| {
        Field {
            w,
            h,
            v: img.pixels().iter().map(|p| p[k] as f32).collect(),
        }
        .blurred(radius)
    };
    let (r, g, b) = (channel(0), channel(1), channel(2));
    (0..w * h).map(|i| [r.v[i], g.v[i], b.v[i]]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ColorMetric;

    #[test]
    fn darker_input_gives_more_ink() {
        let pal = Palette::black_white();
        let m = Matcher::new(&pal.colors, ColorMetric::Redmean);
        for style in WoodcutStyle::ALL {
            let ink_ratio = |v: u8| {
                let img = Image::new(64, 64, [v, v, v, 255]);
                let out = apply(
                    &img,
                    &pal,
                    &m,
                    WoodcutParams {
                        style,
                        spacing: 6.0,
                        angle: 30.0,
                        smoothing: 1.0,
                        tint: false,
                    },
                );
                out.pixels().iter().filter(|p| p[0] == 0).count() as f32 / 4096.0
            };
            let (light, dark) = (ink_ratio(230), ink_ratio(25));
            assert!(dark > light, "{}: {dark} <= {light}", style.label());
            assert!(dark > 0.6, "{}: dark only {dark}", style.label());
        }
    }

    #[test]
    fn tint_uses_palette_colours_for_paper() {
        let pal = Palette::new(
            "t",
            vec![Rgb(0, 0, 0), Rgb(200, 40, 40), Rgb(250, 240, 220)],
        );
        let m = Matcher::new(&pal.colors, ColorMetric::Redmean);
        let img = Image::new(32, 32, [210, 50, 50, 255]);
        let out = apply(
            &img,
            &pal,
            &m,
            WoodcutParams {
                style: WoodcutStyle::Parallel,
                spacing: 6.0,
                angle: 0.0,
                smoothing: 1.0,
                tint: true,
            },
        );
        assert!(out.pixels().iter().any(|p| p[..3] == [200, 40, 40]));
    }
}
