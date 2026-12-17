//! Digital glitches: JPEG damage, pixel sorting, row and wave shifts, CRT/VHS looks.

use super::{get_f, put_f};
use crate::color::{luma, pixel_luma};
use crate::noise::{hash, value_noise, Rng};
use crate::Image;

/// Standard JPEG luminance quantisation table.
const QTABLE: [f32; 64] = [
    16., 11., 10., 16., 24., 40., 51., 61., 12., 12., 14., 19., 26., 58., 60., 55., 14., 13., 16.,
    24., 40., 57., 69., 56., 14., 17., 22., 29., 51., 87., 80., 62., 18., 22., 37., 56., 68., 109.,
    103., 77., 24., 35., 55., 64., 81., 104., 113., 92., 49., 64., 78., 87., 103., 121., 120.,
    101., 72., 92., 95., 98., 112., 100., 103., 99.,
];

pub(super) fn dct_basis() -> [[f32; 8]; 8] {
    std::array::from_fn(|k| {
        std::array::from_fn(|n| {
            let c = if k == 0 {
                (1.0f32 / 8.0).sqrt()
            } else {
                (2.0f32 / 8.0).sqrt()
            };
            c * ((std::f32::consts::PI * (2 * n + 1) as f32 * k as f32) / 16.0).cos()
        })
    })
}

// Index loops mirror the DCT formulas, which reads better than iterator chains here.
#[allow(clippy::needless_range_loop)]
pub(super) fn jpeg_glitch(img: &mut Image, quality: f32, corruption: f32, seed: u32) {
    let q = quality.clamp(1.0, 100.0);
    let scale = if q < 50.0 {
        50.0 / q
    } else {
        (200.0 - 2.0 * q) / 100.0
    }
    .max(0.01);
    let qt: [f32; 64] = QTABLE.map(|v| (v * scale).max(1.0));
    let basis = dct_basis();
    let mut rng = Rng::new(seed);
    let (w, h) = (img.width() as usize, img.height() as usize);
    for by in (0..h).step_by(8) {
        for bx in (0..w).step_by(8) {
            let corrupt = rng.f() < corruption;
            let (ck, cf) = (rng.next() as usize % 63 + 1, 4.0 + rng.f() * 20.0);
            for ch in 0..3 {
                // Load the block (edges clamped), centred on 0.
                let mut blk = [[0f32; 8]; 8];
                for (y, row) in blk.iter_mut().enumerate() {
                    for (x, v) in row.iter_mut().enumerate() {
                        let p = img.get((bx + x).min(w - 1) as u32, (by + y).min(h - 1) as u32);
                        *v = p[ch] as f32 - 128.0;
                    }
                }
                // Forward DCT (separable).
                let mut tmp = [[0f32; 8]; 8];
                for y in 0..8 {
                    for k in 0..8 {
                        tmp[y][k] = (0..8).map(|n| basis[k][n] * blk[y][n]).sum();
                    }
                }
                let mut coef = [[0f32; 8]; 8];
                for k in 0..8 {
                    for x in 0..8 {
                        coef[k][x] = (0..8).map(|n| basis[k][n] * tmp[n][x]).sum();
                    }
                }
                // Quantise, then corrupt.
                for (i, c) in coef.iter_mut().flatten().enumerate() {
                    *c = (*c / qt[i]).round() * qt[i];
                }
                if corrupt {
                    coef[ck / 8][ck % 8] *= cf * if ch == 1 { -1.0 } else { 1.0 };
                }
                // Inverse DCT.
                for y in 0..8 {
                    for n in 0..8 {
                        tmp[y][n] = (0..8).map(|k| basis[k][y] * coef[k][n]).sum();
                    }
                }
                for y in 0..8 {
                    for x in 0..8 {
                        let v: f32 = (0..8).map(|k| basis[k][x] * tmp[y][k]).sum();
                        let (px, py) = (bx + x, by + y);
                        if px < w && py < h {
                            let mut p = img.get(px as u32, py as u32);
                            p[ch] = (v + 128.0).round().clamp(0.0, 255.0) as u8;
                            img.set(px as u32, py as u32, p);
                        }
                    }
                }
            }
        }
    }
}

/// Extra JPEG-style damage, each 0..1: shifted block rows, swapped channels per block,
/// offset scanlines, blocks copied from elsewhere, and interlaced line corruption.
pub(super) fn jpeg_damage(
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

pub(super) fn pixel_sort(img: &mut Image, low: f32, high: f32, vertical: bool, reverse: bool) {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let (lines, len) = if vertical { (w, h) } else { (h, w) };
    let idx = |line: usize, i: usize| if vertical { i * w + line } else { line * w + i };
    let (lo, hi) = (low.min(high), low.max(high));
    let mut run: Vec<(f32, [u8; 4])> = Vec::new();
    for line in 0..lines {
        // (luma 0..1, pixel) along the line.
        let px: Vec<(f32, [u8; 4])> = (0..len)
            .map(|i| {
                let p = img.pixels()[idx(line, i)];
                (pixel_luma(&p) / 255.0, p)
            })
            .collect();
        let mut i = 0;
        while i < len {
            if !(lo..=hi).contains(&px[i].0) {
                i += 1;
                continue;
            }
            let start = i;
            while i < len && (lo..=hi).contains(&px[i].0) {
                i += 1;
            }
            run.clear();
            run.extend_from_slice(&px[start..i]);
            run.sort_by(|a, b| a.0.total_cmp(&b.0));
            if reverse {
                run.reverse();
            }
            for (j, &(_, p)) in (start..i).zip(&run) {
                img.pixels_mut()[idx(line, j)] = p;
            }
        }
    }
}

pub(super) fn row_shift(img: &mut Image, max_shift: f32, probability: f32, band: u32, seed: u32) {
    let (w, h) = (img.width() as usize, img.height());
    let mut rng = Rng::new(seed);
    let band = band.max(1);
    for y0 in (0..h).step_by(band as usize) {
        let moves = rng.f() < probability;
        let shift = ((rng.f() * 2.0 - 1.0) * max_shift * w as f32).round() as i64;
        if !moves || shift == 0 {
            continue;
        }
        let rows = y0 as usize * w..(y0 + band).min(h) as usize * w;
        for row in img.pixels_mut()[rows].chunks_exact_mut(w) {
            row.rotate_right(shift.rem_euclid(w as i64) as usize);
        }
    }
}

/// Waveform glitch: rows pushed sideways by a sine wave, with noisy jitter and a
/// colour fringe where the signal tears. `amplitude` in pixels, `frequency` in waves
/// per image height, `phase` 0..1 (animate it to make the wave travel).
pub(super) fn waveform(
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
pub(super) fn scanlines(img: &mut Image, spacing: f32, darkness: f32, phosphor: f32, roll: f32) {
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
pub(super) fn bit_crush(img: &mut Image, bits: u32, corruption: f32, seed: u32) {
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
pub(super) fn vhs(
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
