//! Line-shaped and glitchy error diffusion: orb diffuse, contrast aware and artifact
//! modulation. The X/Y variants draw the image as lines along that axis; X is the Y code
//! run on the transposed image.

use super::diffusion::Kernel;
use crate::color::{luma, Matcher};
use crate::noise::{hash_u32, Rng};
use crate::{Image, Palette};

/// Direction of the lines drawn by [`orb_diffuse`] and [`contrast_aware`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum LineAxis {
    /// Horizontal lines.
    X,
    /// Vertical lines.
    #[default]
    Y,
}

/// Settings of [`orb_diffuse`]. Ranges follow the sliders (0..100 unless noted).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrbParams {
    pub axis: LineAxis,
    /// Decision threshold: higher gives a darker image with more gaps.
    pub threshold: f32,
    /// Line width in pixels (1..10).
    pub line_scale: f32,
    pub orb_count: u32,
    pub orb_size: f32,
    pub orb_intensity: f32,
    /// Variation of size and strength between orbs.
    pub orb_random: f32,
    /// Moves every orb along the lines (-100..100, % of the image), wrapping around.
    pub orb_offset: f32,
    /// Move orbs across the lines instead of along them.
    pub orb_direction: bool,
    pub seed: u32,
}

/// Swap rows and columns.
fn transpose(img: &Image) -> Image {
    let (w, h) = (img.width(), img.height());
    let mut out = Image::new(h, w, [0; 4]);
    for y in 0..h {
        for x in 0..w {
            out.set(y, x, img.get(x, y));
        }
    }
    out
}

/// Run `f` so that its vertical lines come out along `axis`.
fn along(axis: LineAxis, input: &Image, f: impl Fn(&Image) -> Image) -> Image {
    match axis {
        LineAxis::Y => f(input),
        LineAxis::X => transpose(&f(&transpose(input))),
    }
}

fn to_f32(img: &Image) -> Vec<[f32; 3]> {
    img.pixels()
        .iter()
        .map(|p| [p[0] as f32, p[1] as f32, p[2] as f32])
        .collect()
}

/// Line period in pixels: a line `line_scale` wide, then a gap as wide.
fn pitch(line_scale: f32) -> i32 {
    2 * line_scale.round().clamp(1.0, 32.0) as i32
}

/// Move light from each gap column into the line column beside it (whatever doesn't
/// fit stays in the gap), so dark tones become separate lines and only bright tones
/// fill the gaps.
fn gather_into_lines(buf: &mut [[f32; 3]], w: usize, line_scale: f32) {
    let p = pitch(line_scale) as usize;
    let half = p / 2;
    for row in buf.chunks_mut(w) {
        for x in (0..w).filter(|x| x % p < half && x + half < w) {
            let (line, gap) = (row[x], row[x + half]);
            let total: [f32; 3] = std::array::from_fn(|c| line[c] + gap[c]);
            row[x] = total.map(|t| t.min(255.0));
            row[x + half] = std::array::from_fn(|c| total[c] - row[x][c]);
        }
    }
}

/// Start every column with a random error, so lines don't all begin on the same row.
fn stagger_columns(buf: &mut [[f32; 3]], w: usize) {
    for (x, p) in buf.iter_mut().take(w).enumerate() {
        let e = (hash_u32(x as u32, 0, 0x51ed) >> 24) as f32 - 128.0;
        *p = p.map(|c| c + e);
    }
}

/// `threshold` (0..100, 50 = neutral) as an offset added to values before the decision.
fn threshold_bias(threshold: f32) -> f32 {
    (50.0 - threshold.clamp(0.0, 100.0)) * 2.55
}

/// One orb: centre, radius and strength (0..1).
struct Orb {
    x: f32,
    y: f32,
    r: f32,
    k: f32,
}

fn orbs(w: f32, h: f32, p: &OrbParams) -> Vec<Orb> {
    let mut rng = Rng::new(p.seed);
    let base = (p.orb_size.clamp(0.0, 100.0) / 100.0 * 0.25 * w.min(h)).max(1.0);
    let jitter = p.orb_random.clamp(0.0, 100.0) / 100.0;
    let k = p.orb_intensity.clamp(0.0, 100.0) / 100.0;
    let shift = p.orb_offset / 100.0;
    (0..p.orb_count.min(500))
        .map(|_| {
            let (mut x, mut y) = (rng.f() * w, rng.f() * h);
            let (rs, ks) = (rng.f() * 2.0 - 1.0, rng.f());
            if p.orb_direction {
                x = (x + shift * w).rem_euclid(w);
            } else {
                y = (y + shift * h).rem_euclid(h);
            }
            Orb {
                x,
                y,
                r: (base * (1.0 + 0.8 * jitter * rs)).max(1.0),
                k: k * (1.0 - 0.7 * jitter * ks),
            }
        })
        .collect()
}

/// Draw the orbs into the working buffer: each one magnifies what is under it (bending
/// the lines) and adds a bright rim and core.
fn draw_orbs(buf: &mut [[f32; 3]], w: usize, h: usize, orbs: &[Orb]) {
    for o in orbs {
        let (x0, x1) = (
            (o.x - o.r).floor().max(0.0) as usize,
            ((o.x + o.r).ceil() as usize).min(w),
        );
        let (y0, y1) = (
            (o.y - o.r).floor().max(0.0) as usize,
            ((o.y + o.r).ceil() as usize).min(h),
        );
        if x0 >= x1 || y0 >= y1 {
            continue;
        }
        let snap: Vec<[f32; 3]> = buf.to_vec();
        for y in y0..y1 {
            for x in x0..x1 {
                let (dx, dy) = (x as f32 + 0.5 - o.x, y as f32 + 0.5 - o.y);
                let d = dx.hypot(dy) / o.r;
                if d >= 1.0 {
                    continue;
                }
                let t = 1.0 - d;
                // Sample nearer the centre: a lens bulge.
                let pull = 1.0 - 0.5 * o.k * t;
                let sx = (o.x + dx * pull).clamp(0.0, w as f32 - 1.0) as usize;
                let sy = (o.y + dy * pull).clamp(0.0, h as f32 - 1.0) as usize;
                let rim = (-((d - 0.85) / 0.12).powi(2)).exp();
                let glow = 255.0 * o.k * (0.6 * rim + 0.25 * t);
                buf[y * w + x] = snap[sy * w + sx].map(|c| c + glow);
            }
        }
    }
}

/// Orb diffuse: error diffusion that runs mostly along the line axis, so tones become
/// broken lines, with round "orbs" that bend and light up the lines under them.
pub fn orb_diffuse(input: &Image, palette: &Palette, matcher: &Matcher, p: &OrbParams) -> Image {
    along(p.axis, input, |img| {
        let (w, h) = (img.width() as usize, img.height() as usize);
        let mut buf = to_f32(img);
        gather_into_lines(&mut buf, w, p.line_scale);
        stagger_columns(&mut buf, w);
        draw_orbs(&mut buf, w, h, &orbs(w as f32, h as f32, p));
        let lp = pitch(p.line_scale);
        let taps = [
            (lp, 0, 0.45),
            (2 * lp, 0, 0.15),
            (0, 1, 0.25),
            (-lp, 1, 0.075),
            (lp, 1, 0.075),
        ];
        let bias = threshold_bias(p.threshold);
        diffuse(img, &mut buf, palette, matcher, &taps, HOLD, |_, _| bias)
    })
}

/// How strongly line diffusion repeats the pixel above (0..255 units).
const HOLD: f32 = 70.0;

/// Serpentine error diffusion of `buf` with `taps` (weights summing to 1 or less);
/// `offset(x, y)` moves only the decision, not the carried value. With `hold` > 0 a
/// pixel leans towards the one above it, so runs become lines down the columns while
/// the error, sent mostly sideways, keeps the tone.
#[allow(clippy::too_many_arguments)]
fn diffuse(
    img: &Image,
    buf: &mut [[f32; 3]],
    palette: &Palette,
    matcher: &Matcher,
    taps: &[(i32, i32, f32)],
    hold: f32,
    offset: impl Fn(i32, i32) -> f32,
) -> Image {
    let (w, h) = (img.width() as i32, img.height() as i32);
    let mut out = img.clone();
    for y in 0..h {
        let rev = y % 2 == 1;
        for i in 0..w {
            let x = if rev { w - 1 - i } else { i };
            let idx = (y * w + x) as usize;
            let v = buf[idx].map(|c| c.clamp(0.0, 255.0));
            let mut o = offset(x, y);
            if hold > 0.0 && y > 0 {
                let up = out.pixels()[idx - w as usize];
                o += hold * (luma(up[0] as f32, up[1] as f32, up[2] as f32) / 127.5 - 1.0);
            }
            let q = palette.colors[matcher.nearest(v[0] + o, v[1] + o, v[2] + o)];
            out.pixels_mut()[idx] = [q.0, q.1, q.2, img.pixels()[idx][3]];
            let err = [v[0] - q.0 as f32, v[1] - q.1 as f32, v[2] - q.2 as f32];
            for &(dx, dy, wgt) in taps {
                let (nx, ny) = (if rev { x - dx } else { x + dx }, y + dy);
                if nx < 0 || nx >= w || ny >= h {
                    continue;
                }
                let n = &mut buf[(ny * w + nx) as usize];
                for c in 0..3 {
                    n[c] += err[c] * wgt;
                }
            }
        }
    }
    out
}

/// Contrast-aware error diffusion (after Li & Mould, "Contrast-aware halftoning",
/// 2010): the error goes to the unprocessed neighbours in a 7×7 mask, weighted by
/// how far each one already is from the error's direction (`I / rᵏ` for positive error,
/// `(255 − I) / rᵏ` for negative), which sharpens edges. Here the mask is stretched
/// over line columns, light is first gathered into them and pixels lean towards the one
/// above, so the result is drawn as lines.
/// `falloff` is the exponent k (0.5..4, the paper uses 2.6).
pub fn contrast_aware(
    input: &Image,
    palette: &Palette,
    matcher: &Matcher,
    axis: LineAxis,
    threshold: f32,
    line_scale: f32,
    falloff: f32,
) -> Image {
    along(axis, input, |img| {
        let (w, h) = (img.width() as i32, img.height() as i32);
        let k = falloff.clamp(0.5, 4.0);
        // Future half of the mask (raster order), with 1/rᵏ, over columns of the same
        // kind (line or gap).
        let lp = pitch(line_scale);
        let mask: Vec<(i32, i32, f32)> = (0..=3)
            .flat_map(|dy| (-3..=3).map(move |m| (m, dy)))
            .filter(|&(m, dy)| dy > 0 || m > 0)
            .map(|(m, dy)| (m * lp, dy, (m as f32).hypot(dy as f32).powf(-k)))
            .collect();
        let bias = threshold_bias(threshold);
        let mut buf = to_f32(img);
        gather_into_lines(&mut buf, w as usize, line_scale);
        stagger_columns(&mut buf, w as usize);
        let mut out = img.clone();
        let mut carry = [0f32; 3];
        for y in 0..h {
            for x in 0..w {
                let idx = (y * w + x) as usize;
                let v: [f32; 3] =
                    std::array::from_fn(|c| (buf[idx][c] + carry[c]).clamp(0.0, 255.0));
                carry = [0.0; 3];
                let mut o = bias;
                if y > 0 {
                    let up = out.pixels()[idx - w as usize];
                    o += HOLD * (luma(up[0] as f32, up[1] as f32, up[2] as f32) / 127.5 - 1.0);
                }
                let q = palette.colors[matcher.nearest(v[0] + o, v[1] + o, v[2] + o)];
                out.pixels_mut()[idx] = [q.0, q.1, q.2, img.pixels()[idx][3]];
                let err = [v[0] - q.0 as f32, v[1] - q.1 as f32, v[2] - q.2 as f32];
                let positive = luma(err[0], err[1], err[2]) > 0.0;
                let mut total = 0.0;
                let mut weights = [(0usize, 0f32); 32];
                let mut n = 0;
                for &(dx, dy, inv_r) in &mask {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx < 0 || nx >= w || ny >= h {
                        continue;
                    }
                    let ni = (ny * w + nx) as usize;
                    let l = luma(buf[ni][0], buf[ni][1], buf[ni][2]).clamp(0.0, 255.0);
                    let wgt = if positive { l } else { 255.0 - l } * inv_r;
                    if wgt > 0.0 {
                        weights[n] = (ni, wgt);
                        n += 1;
                        total += wgt;
                    }
                }
                if total <= 0.0 {
                    carry = err;
                    continue;
                }
                for &(ni, wgt) in &weights[..n] {
                    for c in 0..3 {
                        let nv = buf[ni][c] + err[c] * wgt / total;
                        // What doesn't fit in the neighbour moves on with the scan.
                        let clamped = nv.clamp(-32.0, 287.0);
                        carry[c] += nv - clamped;
                        buf[ni][c] = clamped;
                    }
                }
            }
        }
        out
    })
}

/// Artifact modulation: Atkinson diffusion whose threshold is shaped, block by block,
/// by a random JPEG-style cosine pattern, so blocky compression textures appear in the
/// tones. `glitch` (0..1) is the share of blocks that also take their pixels from a
/// shifted place, like a damaged stream.
pub fn artifact_modulation(
    input: &Image,
    palette: &Palette,
    matcher: &Matcher,
    strength: f32,
    block: f32,
    glitch: f32,
    seed: u32,
) -> Image {
    use std::f32::consts::PI;
    let (w, h) = (input.width() as usize, input.height() as usize);
    let b = block.clamp(2.0, 64.0).round() as usize;
    let amp = strength.clamp(0.0, 10.0) * 12.0;
    let g = glitch.clamp(0.0, 1.0);
    let block_hash = |x: usize, y: usize| hash_u32((x / b) as u32, (y / b) as u32, seed);
    let mut buf = to_f32(input);
    if g > 0.0 {
        let src = buf.clone();
        for y in 0..h {
            for x in 0..w {
                let hb = block_hash(x, y);
                if ((hb >> 20) & 0xff) as f32 / 255.0 < g {
                    let shift = ((hb >> 4) & 0xf) as usize * b / 4 + b;
                    buf[y * w + x] = src[y * w + (x + shift) % w];
                }
            }
        }
    }
    let (taps, div) = Kernel::Atkinson.taps();
    let taps: Vec<(i32, i32, f32)> = taps.iter().map(|&(x, y, v)| (x, y, v / div)).collect();
    diffuse(input, &mut buf, palette, matcher, &taps, 0.0, |x, y| {
        let (x, y) = (x as usize, y as usize);
        let hb = block_hash(x, y);
        // One DCT basis function per block (never the flat one).
        let (u, v) = ((hb & 7) as f32, ((hb >> 3) & 7).max(1) as f32);
        let (lx, ly) = ((x % b) as f32, (y % b) as f32);
        let bf = b as f32;
        amp * (PI * (2.0 * lx + 1.0) * u / (2.0 * bf)).cos()
            * (PI * (2.0 * ly + 1.0) * v / (2.0 * bf)).cos()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ColorMetric;

    fn grey(v: u8) -> Image {
        Image::new(64, 48, [v, v, v, 255])
    }

    fn mean(img: &Image) -> f32 {
        img.pixels().iter().map(|p| p[0] as f32).sum::<f32>() / img.pixels().len() as f32
    }

    fn orb(axis: LineAxis) -> OrbParams {
        OrbParams {
            axis,
            threshold: 50.0,
            line_scale: 1.0,
            orb_count: 0,
            orb_size: 20.0,
            orb_intensity: 60.0,
            orb_random: 0.0,
            orb_offset: 0.0,
            orb_direction: false,
            seed: 1,
        }
    }

    #[test]
    fn transpose_round_trips() {
        let mut img = Image::new(3, 2, [0; 4]);
        img.set(2, 1, [9, 9, 9, 9]);
        let t = transpose(&img);
        assert_eq!((t.width(), t.height()), (2, 3));
        assert_eq!(t.get(1, 2), [9, 9, 9, 9]);
        assert_eq!(transpose(&t), img);
    }

    #[test]
    fn keep_average_brightness() {
        let pal = Palette::black_white();
        let m = Matcher::new(&pal.colors, ColorMetric::Redmean);
        for v in [64u8, 128, 192] {
            for axis in [LineAxis::X, LineAxis::Y] {
                let o = orb_diffuse(&grey(v), &pal, &m, &orb(axis));
                assert!((mean(&o) - v as f32).abs() < 25.0, "orb {v}: {}", mean(&o));
                let c = contrast_aware(&grey(v), &pal, &m, axis, 50.0, 1.0, 2.6);
                assert!((mean(&c) - v as f32).abs() < 25.0, "ca {v}: {}", mean(&c));
            }
            let a = artifact_modulation(&grey(v), &pal, &m, 4.0, 8.0, 0.2, 1);
            assert!((mean(&a) - v as f32).abs() < 30.0, "am {v}: {}", mean(&a));
        }
    }

    /// Y draws vertical lines: columns differ much more than rows.
    #[test]
    fn y_axis_draws_columns() {
        let pal = Palette::black_white();
        let m = Matcher::new(&pal.colors, ColorMetric::Redmean);
        let out = orb_diffuse(&grey(110), &pal, &m, &orb(LineAxis::Y));
        let col = |x: u32| (0..48).map(|y| out.get(x, y)[0] as u32).sum::<u32>();
        let row = |y: u32| (0..64).map(|x| out.get(x, y)[0] as u32).sum::<u32>();
        let spread = |v: Vec<u32>| v.iter().max().unwrap() - v.iter().min().unwrap();
        let cols = spread((0..64).map(col).collect()) as f32 / 48.0;
        let rows = spread((0..48).map(row).collect()) as f32 / 64.0;
        assert!(cols > rows * 2.0, "columns {cols} rows {rows}");
    }

    #[test]
    fn orbs_light_up_and_follow_the_offset() {
        let pal = Palette::black_white();
        let m = Matcher::new(&pal.colors, ColorMetric::Redmean);
        let mut p = orb(LineAxis::Y);
        p.orb_count = 6;
        p.orb_intensity = 100.0;
        p.orb_size = 100.0;
        let plain = mean(&orb_diffuse(&grey(40), &pal, &m, &orb(LineAxis::Y)));
        let lit = mean(&orb_diffuse(&grey(40), &pal, &m, &p));
        assert!(lit > plain + 3.0, "{lit} vs {plain}");
        let a = orbs(64.0, 48.0, &p);
        p.orb_offset = 25.0;
        let b = orbs(64.0, 48.0, &p);
        for (a, b) in a.iter().zip(&b) {
            assert_eq!(a.x, b.x);
            assert!(((a.y + 12.0) % 48.0 - b.y).abs() < 1e-3);
        }
    }
}
