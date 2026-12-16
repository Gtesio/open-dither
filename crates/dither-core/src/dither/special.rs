//! Error diffusion variants: Riemersma (along a Hilbert curve), Ostromoukhov (variable
//! coefficients) and Atkinson line
//! modulation (Atkinson diffusion with a line-shaped threshold and a horizontal bias).

use crate::color::Matcher;
use crate::{Image, Palette};

/// Position `d` along a Hilbert curve covering an `n × n` square (`n` a power of two).
fn hilbert_d2xy(n: u32, mut d: u32) -> (u32, u32) {
    let (mut x, mut y) = (0u32, 0u32);
    let mut s = 1;
    while s < n {
        let rx = 1 & (d / 2);
        let ry = 1 & (d ^ rx);
        if ry == 0 {
            if rx == 1 {
                x = s - 1 - x;
                y = s - 1 - y;
            }
            std::mem::swap(&mut x, &mut y);
        }
        x += s * rx;
        y += s * ry;
        d /= 4;
        s *= 2;
    }
    (x, y)
}

/// Riemersma dithering: pixels are visited along a Hilbert curve and each one carries
/// the last `history` errors, weighted so recent ones count most (the oldest weighs
/// `1/16` of the newest). No directional artefacts.
pub fn riemersma(input: &Image, palette: &Palette, matcher: &Matcher, strength: f32) -> Image {
    const HISTORY: usize = 16;
    let (w, h) = (input.width(), input.height());
    let mut out = input.clone();
    if w == 0 || h == 0 {
        return out;
    }
    let n = w.max(h).next_power_of_two();
    let ratio: f32 = 1.0 / 16.0;
    // weights[0] = newest.
    let weights: Vec<f32> = (0..HISTORY)
        .map(|i| (ratio.ln() * i as f32 / (HISTORY - 1) as f32).exp())
        .collect();
    let norm: f32 = weights.iter().sum();
    let k = strength.clamp(0.0, 1.0) / norm;
    let mut errors: std::collections::VecDeque<[f32; 3]> =
        std::collections::VecDeque::from(vec![[0.0; 3]; HISTORY]);
    for d in 0..(n as u64 * n as u64) {
        let (x, y) = hilbert_d2xy(n, d as u32);
        if x >= w || y >= h {
            continue;
        }
        let p = input.get(x, y);
        let mut acc = [0f32; 3];
        for (e, wgt) in errors.iter().zip(&weights) {
            for c in 0..3 {
                acc[c] += e[c] * wgt;
            }
        }
        let v: [f32; 3] = std::array::from_fn(|c| (p[c] as f32 + acc[c] * k).clamp(0.0, 255.0));
        let q = palette.colors[matcher.nearest(v[0], v[1], v[2])];
        out.set(x, y, [q.0, q.1, q.2, p[3]]);
        errors.pop_back();
        errors.push_front([v[0] - q.0 as f32, v[1] - q.1 as f32, v[2] - q.2 as f32]);
    }
    out
}

/// Atkinson diffusion whose threshold is modulated by horizontal lines (`strength`
/// 0..10, line period `spacing` pixels) and whose error leans sideways (`bias` 0..10),
/// which draws the image as broken scan lines.
pub fn atkinson_lines(
    input: &Image,
    palette: &Palette,
    matcher: &Matcher,
    strength: f32,
    bias: f32,
    spacing: f32,
) -> Image {
    let (w, h) = (input.width() as i32, input.height() as i32);
    let b = bias.clamp(0.0, 10.0);
    let horiz = 1.0 + b / 2.0;
    let vert = 1.0 / (1.0 + b / 4.0);
    // Atkinson spreads 6/8 of the error; keep that total after biasing.
    let raw: [(i32, i32, f32); 6] = [
        (1, 0, horiz),
        (2, 0, horiz),
        (-1, 1, vert),
        (0, 1, vert),
        (1, 1, vert),
        (0, 2, vert),
    ];
    let sum: f32 = raw.iter().map(|t| t.2).sum();
    let taps: Vec<(i32, i32, f32)> = raw
        .iter()
        .map(|&(x, y, v)| (x, y, v / sum * 0.75))
        .collect();
    let period = spacing.max(2.0);
    let amp = strength.clamp(0.0, 10.0) * 12.0;
    let mut buf: Vec<[f32; 3]> = input
        .pixels()
        .iter()
        .map(|p| [p[0] as f32, p[1] as f32, p[2] as f32])
        .collect();
    let mut out = input.clone();
    for y in 0..h {
        let off = amp * (std::f32::consts::TAU * y as f32 / period).cos();
        for x in 0..w {
            let idx = (y * w + x) as usize;
            let v = buf[idx].map(|c| c.clamp(0.0, 255.0));
            // The line pattern only moves the decision, not the carried value.
            let q = palette.colors[matcher.nearest(v[0] - off, v[1] - off, v[2] - off)];
            out.pixels_mut()[idx] = [q.0, q.1, q.2, input.pixels()[idx][3]];
            let err = [v[0] - q.0 as f32, v[1] - q.1 as f32, v[2] - q.2 as f32];
            for &(dx, dy, wgt) in &taps {
                let (nx, ny) = (x + dx, y + dy);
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

/// Ostromoukhov's variable-coefficient error diffusion (SIGGRAPH 2001): the three
/// weights (right, below-behind, below) depend on the input tone, which removes the
/// worm and texture artefacts of fixed kernels. Rows are `[right, below-left, below]`
/// for tones 0..=127; tones above mirror them.
#[rustfmt::skip]
const OSTROMOUKHOV: [[u32; 3]; 128] = [
    [13, 0, 5], [13, 0, 5], [21, 0, 10], [7, 0, 4], [8, 0, 5], [47, 3, 28], [23, 3, 13],
    [15, 3, 8], [22, 6, 11], [43, 15, 20], [7, 3, 3], [501, 224, 211], [249, 116, 103],
    [165, 80, 67], [123, 62, 49], [489, 256, 191], [81, 44, 31], [483, 272, 181],
    [60, 35, 22], [53, 32, 19], [237, 148, 83], [471, 304, 161], [3, 2, 1],
    [481, 314, 185], [354, 226, 155], [1389, 866, 685], [227, 138, 125], [267, 158, 163],
    [327, 188, 220], [61, 34, 45], [627, 338, 505], [1227, 638, 1075], [20, 10, 19],
    [1937, 1000, 1767], [977, 520, 855], [657, 360, 551], [71, 40, 57], [2005, 1160, 1539],
    [337, 200, 247], [2039, 1240, 1425], [257, 160, 171], [691, 440, 437],
    [1045, 680, 627], [301, 200, 171], [177, 120, 95], [2141, 1480, 1083],
    [1079, 760, 513], [725, 520, 323], [137, 100, 57], [2209, 1640, 855], [53, 40, 19],
    [2243, 1720, 741], [565, 440, 171], [759, 600, 209], [1147, 920, 285],
    [2311, 1880, 513], [97, 80, 19], [335, 280, 57], [1181, 1000, 171], [793, 680, 95],
    [599, 520, 57], [2413, 2120, 171], [405, 360, 19], [2447, 2200, 57], [11, 10, 0],
    [158, 151, 3], [178, 179, 7], [1030, 1091, 63], [248, 277, 21], [318, 375, 35],
    [458, 571, 63], [878, 1159, 147], [5, 7, 1], [172, 181, 37], [97, 76, 22],
    [72, 41, 17], [119, 47, 29], [4, 1, 1], [4, 1, 1], [4, 1, 1], [4, 1, 1], [4, 1, 1],
    [4, 1, 1], [4, 1, 1], [4, 1, 1], [4, 1, 1], [65, 18, 17], [95, 29, 26], [185, 62, 53],
    [30, 11, 9], [35, 14, 11], [85, 37, 28], [55, 26, 19], [80, 41, 29], [155, 86, 59],
    [5, 3, 2], [5, 3, 2], [5, 3, 2], [5, 3, 2], [5, 3, 2], [5, 3, 2], [5, 3, 2], [5, 3, 2],
    [5, 3, 2], [5, 3, 2], [5, 3, 2], [5, 3, 2], [5, 3, 2], [305, 176, 119], [155, 86, 59],
    [105, 56, 39], [80, 41, 29], [65, 32, 23], [55, 26, 19], [335, 152, 113], [85, 37, 28],
    [115, 48, 37], [35, 14, 11], [355, 136, 109], [30, 11, 9], [365, 128, 107],
    [185, 62, 53], [25, 8, 7], [95, 29, 26], [385, 112, 103], [65, 18, 17],
    [395, 104, 101], [4, 1, 1],
];

pub fn ostromoukhov(input: &Image, palette: &Palette, matcher: &Matcher, strength: f32) -> Image {
    let (w, h) = (input.width() as usize, input.height() as usize);
    let mut out = input.clone();
    if w == 0 || h == 0 {
        return out;
    }
    let k = strength.clamp(0.0, 1.0);
    let mut cur = vec![[0f32; 3]; w + 2];
    let mut next = vec![[0f32; 3]; w + 2];
    for y in 0..h {
        let rtl = y % 2 == 1;
        for i in 0..w {
            let x = if rtl { w - 1 - i } else { i };
            let p = input.get(x as u32, y as u32);
            let tone = crate::color::luma(p[0] as f32, p[1] as f32, p[2] as f32)
                .round()
                .clamp(0.0, 255.0) as usize;
            let row = OSTROMOUKHOV[if tone > 127 { 255 - tone } else { tone }];
            let sum = (row[0] + row[1] + row[2]) as f32;
            let e = cur[x + 1];
            let v: [f32; 3] = std::array::from_fn(|c| (p[c] as f32 + e[c]).clamp(-64.0, 319.0));
            let q = palette.colors[matcher.nearest(
                v[0].clamp(0.0, 255.0),
                v[1].clamp(0.0, 255.0),
                v[2].clamp(0.0, 255.0),
            )];
            out.set(x as u32, y as u32, [q.0, q.1, q.2, p[3]]);
            let err = [v[0] - q.0 as f32, v[1] - q.1 as f32, v[2] - q.2 as f32];
            // Buffers are offset by one so x - 1 and x + 1 are always in range.
            let (ahead, behind) = if rtl { (x, x + 2) } else { (x + 2, x) };
            for c in 0..3 {
                let e = err[c] * k / sum;
                cur[ahead][c] += e * row[0] as f32;
                next[behind][c] += e * row[1] as f32;
                next[x + 1][c] += e * row[2] as f32;
            }
        }
        std::mem::swap(&mut cur, &mut next);
        next.iter_mut().for_each(|e| *e = [0.0; 3]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ColorMetric;

    fn grey(v: u8) -> Image {
        Image::new(64, 64, [v, v, v, 255])
    }

    fn mean(img: &Image) -> f32 {
        img.pixels().iter().map(|p| p[0] as f32).sum::<f32>() / img.pixels().len() as f32
    }

    #[test]
    fn hilbert_visits_every_cell_once() {
        let n = 8;
        let mut seen = [false; 64];
        for d in 0..64 {
            let (x, y) = hilbert_d2xy(n, d);
            assert!(!seen[(y * n + x) as usize]);
            seen[(y * n + x) as usize] = true;
        }
        assert!(seen.iter().all(|s| *s));
    }

    #[test]
    fn diffusion_variants_keep_average_brightness() {
        let pal = Palette::black_white();
        let m = Matcher::new(&pal.colors, ColorMetric::Redmean);
        for v in [64u8, 128, 192] {
            let r = riemersma(&grey(v), &pal, &m, 1.0);
            assert!(
                (mean(&r) - v as f32).abs() < 30.0,
                "riemersma {v}: {}",
                mean(&r)
            );
            let o = ostromoukhov(&grey(v), &pal, &m, 1.0);
            assert!(
                (mean(&o) - v as f32).abs() < 6.0,
                "ostromoukhov {v}: {}",
                mean(&o)
            );
            let a = atkinson_lines(&grey(v), &pal, &m, 3.0, 6.0, 4.0);
            assert!(
                (mean(&a) - v as f32).abs() < 40.0,
                "lines {v}: {}",
                mean(&a)
            );
        }
    }

    #[test]
    fn line_modulation_makes_rows_differ() {
        let pal = Palette::black_white();
        let m = Matcher::new(&pal.colors, ColorMetric::Redmean);
        let out = atkinson_lines(&grey(128), &pal, &m, 8.0, 6.0, 4.0);
        let row = |y: u32| (0..64).map(|x| out.get(x, y)[0] as u32).sum::<u32>();
        assert!(row(0).abs_diff(row(2)) > 2000, "{} vs {}", row(0), row(2));
    }
}
