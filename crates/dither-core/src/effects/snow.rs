//! Pixelated snowfall. Flakes live on a coarse cell grid and are turned into on/off cells
//! by a threshold pattern, so soft and distant flakes break up into dither dots.

use crate::dither::Matrix;
use crate::noise::hash;
use crate::{Image, Rgb};
use std::f32::consts::TAU;

pub(super) struct Snow<'a> {
    pub pattern: Matrix,
    pub color: &'a str,
    pub opacity: f32,
    pub density: f32,
    pub size: f32,
    pub depth: f32,
    pub softness: f32,
    pub speed: f32,
    pub wind: f32,
    pub sway: f32,
    pub pixel: f32,
    pub loop_frames: u32,
    pub seed: u32,
    pub frame: u32,
}

/// One flake's motion, in cells per frame. `copies` flakes evenly spaced along the same
/// path let a loop close before a slow flake has crossed the whole field.
struct Motion {
    vx: f32,
    vy: f32,
    copies: u32,
}

impl Snow<'_> {
    pub fn draw(&self, img: &mut Image) {
        let opacity = self.opacity.clamp(0.0, 1.0);
        if opacity == 0.0 || self.density <= 0.0 {
            return;
        }
        // Below 1 when a reduced preview stands in for the full image: the cell grid stays
        // the same and pixels sample it.
        let cell = self.pixel.max(0.05);
        let cols = (img.width() as f32 / cell).ceil().max(1.0) as usize;
        let rows = (img.height() as f32 / cell).ceil().max(1.0) as usize;
        let cover = self.coverage(cols, rows);
        let map = self.pattern.map();
        let c = Rgb::from_hex(self.color).unwrap_or(Rgb(255, 255, 255));
        let flake = [c.0 as f32, c.1 as f32, c.2 as f32];
        let w = img.width() as usize;
        for (i, p) in img.pixels_mut().iter_mut().enumerate() {
            let cx = (((i % w) as f32 / cell) as usize).min(cols - 1);
            let cy = (((i / w) as f32 / cell) as usize).min(rows - 1);
            if cover[cy * cols + cx] <= map.at(cx, cy) + 0.5 {
                continue;
            }
            // "Over" compositing: snow also shows on transparent areas.
            let under = p[3] as f32 / 255.0 * (1.0 - opacity);
            let a = opacity + under;
            for k in 0..3 {
                p[k] = ((flake[k] * opacity + p[k] as f32 * under) / a).round() as u8;
            }
            p[3] = (a * 255.0).round() as u8;
        }
    }

    /// How much snow covers each cell, 0..1.
    fn coverage(&self, cols: usize, rows: usize) -> Vec<f32> {
        let mut cover = vec![0.0f32; cols * rows];
        let size = self.size.clamp(1.0, 64.0);
        let soft = self.softness.clamp(0.0, 1.0);
        let depth = self.depth.clamp(0.0, 1.0);
        // The field is larger than the picture by one flake per side: flakes enter and
        // leave out of sight.
        let margin = size + 1.0;
        let (fw, fh) = (cols as f32 + 2.0 * margin, rows as f32 + 2.0 * margin);
        let frame = match self.loop_frames {
            0 => self.frame,
            n => self.frame % n,
        } as f32;
        // Density sets the covered area, so larger flakes are fewer.
        let area = 1.0 + 0.35 * size * size;
        let count = (fw * fh * self.density.clamp(0.0, 1.0) * 0.25 / area).ceil() as u32;

        let mut drawn = 0;
        let mut i = 0;
        while drawn < count {
            let rnd = |k| hash(i, k, self.seed);
            // 1 = nearest: large, fast and solid. Most flakes are far away.
            let near = 1.0 - depth * (1.0 - rnd(3).powi(2));
            let r = (size * 0.5 * (0.2 + 0.8 * near)).max(0.5);
            let solid = 0.45 + 0.55 * near;
            let m = self.motion(0.25 + 0.75 * near, fw, fh);
            let mut cycles = 0.008 + 0.017 * rnd(4);
            if self.loop_frames > 0 {
                let n = self.loop_frames as f32;
                cycles = (cycles * n).round().max(1.0) / n;
            }
            let swing = self.sway * near * (TAU * (cycles * frame + rnd(5))).sin();
            for copy in 0..m.copies.min(count - drawn) {
                let t = frame + copy as f32 * self.loop_frames as f32;
                let x = (rnd(1) * fw + m.vx * t + swing).rem_euclid(fw) - margin;
                let y = (rnd(2) * fh + m.vy * t).rem_euclid(fh) - margin;
                stamp(&mut cover, cols, rows, (x, y), r, soft, solid);
            }
            drawn += m.copies;
            i += 1;
        }
        cover
    }

    /// Speed of a flake whose distance scales it by `k`, adjusted so that a loop closes.
    fn motion(&self, k: f32, fw: f32, fh: f32) -> Motion {
        let (vx, vy) = (self.wind * k, self.speed.max(0.0) * k);
        if self.loop_frames == 0 {
            return Motion { vx, vy, copies: 1 };
        }
        let n = self.loop_frames as f32;
        // Either whole crossings per loop, or 1/copies of a crossing.
        let crossings = vy * n / fh;
        let (copies, dy) = if crossings >= 1.0 {
            (1.0, crossings.round() * fh)
        } else if crossings > 0.0 {
            let c = (1.0 / crossings).round().min(64.0);
            (c, fh / c)
        } else {
            (1.0, 0.0)
        };
        let dx = (vx * n * copies / fw).round() * fw / copies;
        Motion {
            vx: dx / n,
            vy: dy / n,
            copies: copies as u32,
        }
    }
}

/// Draw one round flake, centred on the cell that contains `(x, y)`.
fn stamp(
    cover: &mut [f32],
    cols: usize,
    rows: usize,
    (x, y): (f32, f32),
    r: f32,
    soft: f32,
    solid: f32,
) {
    let (cx, cy) = (x.floor() as i64, y.floor() as i64);
    let blur = r * soft;
    let reach = (r + blur).ceil() as i64;
    for py in (cy - reach).max(0)..(cy + reach + 1).min(rows as i64) {
        for px in (cx - reach).max(0)..(cx + reach + 1).min(cols as i64) {
            let d = (((px - cx).pow(2) + (py - cy).pow(2)) as f32).sqrt();
            let v = if d <= r - blur {
                solid
            } else if blur > 0.0 {
                solid * ((r + blur - d) / (2.0 * blur)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let c = &mut cover[py as usize * cols + px as usize];
            *c = c.max(v);
        }
    }
}
