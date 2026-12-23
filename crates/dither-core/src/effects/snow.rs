//! Pixelated snowfall. Flakes live on a coarse cell grid and are turned into on/off cells
//! by a threshold pattern, so soft and distant flakes break up into dither dots.

use crate::dither::Matrix;
use crate::noise::hash;
use crate::{Image, Rgb};
use std::f32::consts::TAU;

pub(super) struct Snow<'a> {
    pub pattern: Matrix,
    pub shape: FlakeShape,
    pub color: &'a str,
    pub more_colors: &'a [String],
    pub opacity: f32,
    pub density: f32,
    pub size: f32,
    pub depth: f32,
    pub softness: f32,
    pub speed: f32,
    pub direction: f32,
    pub wind: f32,
    pub sway: f32,
    pub pixel: f32,
    pub loop_frames: u32,
    pub seed: u32,
    pub frame: u32,
    pub travel: Option<[f32; 2]>,
}

/// Colours one snow layer can mix.
pub const MAX_COLORS: usize = 8;

/// Outline of the flakes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum FlakeShape {
    #[default]
    Round,
    Crystal,
    Heart,
    Star,
    Diamond,
    Square,
    Petal,
}

impl FlakeShape {
    pub const ALL: [FlakeShape; 7] = [
        FlakeShape::Round,
        FlakeShape::Crystal,
        FlakeShape::Heart,
        FlakeShape::Star,
        FlakeShape::Diamond,
        FlakeShape::Square,
        FlakeShape::Petal,
    ];

    /// Smallest radius, in cells, at which the shape can still be told apart.
    fn min_radius(self) -> f32 {
        match self {
            FlakeShape::Round => 0.5,
            _ => 3.5,
        }
    }

    /// Distance from the centre to the edge in direction `a` (0 = right, a quarter turn = up).
    fn edge(self, a: f32) -> f32 {
        let (s, c) = a.sin_cos();
        match self {
            FlakeShape::Round => 1.0,
            // Eight thin arms: diagonals stay clean on the cell grid.
            FlakeShape::Crystal => {
                let step = TAU / 8.0;
                let off = (a - (a / step).round() * step).abs();
                let arm = if (a / step).round() as i32 % 2 == 0 {
                    1.0
                } else {
                    0.85
                };
                (0.13 / off.sin().max(1e-3)).min(arm)
            }
            // Two round lobes with a deep notch, and straight sides down to the tip.
            FlakeShape::Heart => {
                const LOBE: (f32, f32, f32) = (0.5, 0.35, 0.56); // x, y, radius
                const SIDE: (f32, f32) = (0.729, 0.6845); // normal of the tangent from the tip
                let c = c.abs();
                if s < -0.036 * c {
                    SIDE.1 / (c * SIDE.0 - s * SIDE.1)
                } else {
                    let along = c * LOBE.0 + s * LOBE.1;
                    let gap = LOBE.0 * LOBE.0 + LOBE.1 * LOBE.1 - LOBE.2 * LOBE.2;
                    along + (along * along - gap).max(0.0).sqrt()
                }
            }
            // Straight sides between five tips and five notches.
            FlakeShape::Star => {
                let half = TAU / 10.0;
                let off = (a - TAU / 4.0).rem_euclid(2.0 * half);
                let off = off.min(2.0 * half - off);
                let notch = 0.45;
                notch * half.sin() / (notch * (half - off).sin() + off.sin())
            }
            FlakeShape::Diamond => 1.0 / (s.abs() + c.abs()),
            FlakeShape::Square => 1.0 / s.abs().max(c.abs()),
            // Two arcs meeting at a tip on each end, tilted by 45°.
            FlakeShape::Petal => {
                let (s, c) = (a - TAU / 8.0).sin_cos();
                let (s, k) = (s.abs(), 0.5);
                // Circle of radius (1 + k²) / 2k centred k-ward of the axis.
                let r = (1.0 + k * k) / (2.0 * k);
                let d = r - k;
                -d * s + (r * r - d * d * c * c).sqrt()
            }
        }
    }

    /// [`edge`](Self::edge) for every direction, scaled so that the farthest point is at 1.
    fn outline(self) -> Vec<f32> {
        let mut t: Vec<f32> = (0..STEPS)
            .map(|i| self.edge(i as f32 / STEPS as f32 * TAU))
            .collect();
        let far = t.iter().copied().fold(0.0, f32::max);
        t.iter_mut().for_each(|v| *v /= far);
        t
    }
}

/// Directions in an outline table.
const STEPS: usize = 720;

/// One flake ready to be drawn; lengths in cells.
struct Flake {
    x: f32,
    y: f32,
    r: f32,
    /// Cover of the flake's inside, 0..1.
    solid: f32,
    color: u8,
}

/// Cover (0..1) and colour index of a cell.
type Cell = (f32, u8);

/// One flake's motion, in cells per frame. `copies` flakes evenly spaced along the same
/// path let a loop close before a slow flake has crossed the whole field.
struct Motion {
    vx: f32,
    vy: f32,
    copies: u32,
}

/// Movement of the nearest flakes in one frame, in cells (right, down).
pub(crate) fn velocity(speed: f32, direction: f32, wind: f32) -> [f32; 2] {
    let (across, down) = direction.to_radians().sin_cos();
    let speed = speed.max(0.0);
    [speed * across + wind, speed * down]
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
        let cells = self.cells(cols, rows);
        let map = self.pattern.map();
        let colors: Vec<[f32; 3]> = std::iter::once(self.color)
            .chain(self.more_colors.iter().map(String::as_str))
            .take(MAX_COLORS)
            .map(|c| {
                let c = Rgb::from_hex(c).unwrap_or(Rgb(255, 255, 255));
                [c.0 as f32, c.1 as f32, c.2 as f32]
            })
            .collect();
        let w = img.width() as usize;
        for (i, p) in img.pixels_mut().iter_mut().enumerate() {
            let cx = (((i % w) as f32 / cell) as usize).min(cols - 1);
            let cy = (((i / w) as f32 / cell) as usize).min(rows - 1);
            let (cover, color) = cells[cy * cols + cx];
            if cover <= map.at(cx, cy) + 0.5 {
                continue;
            }
            // "Over" compositing: snow also shows on transparent areas.
            let under = p[3] as f32 / 255.0 * (1.0 - opacity);
            let a = opacity + under;
            for (v, c) in p.iter_mut().zip(colors[color as usize]) {
                *v = ((c * opacity + *v as f32 * under) / a).round() as u8;
            }
            p[3] = (a * 255.0).round() as u8;
        }
    }

    fn cells(&self, cols: usize, rows: usize) -> Vec<Cell> {
        let mut cells = vec![(0.0, 0); cols * rows];
        let min_r = self.shape.min_radius();
        let size = self.size.clamp(1.0, 64.0).max(2.0 * min_r);
        let depth = self.depth.clamp(0.0, 1.0);
        // Distant flakes thin out into dots; shapes less so, to stay recognisable.
        let far_solid = match self.shape {
            FlakeShape::Round => 0.45,
            _ => 0.8,
        };
        let outline = self.shape.outline();
        let colors = (1 + self.more_colors.len()).min(MAX_COLORS);
        let (across, down) = self.direction.to_radians().sin_cos();
        // The field is larger than the picture by one flake per side: flakes enter and
        // leave out of sight.
        let margin = size + 1.0;
        let (fw, fh) = (cols as f32 + 2.0 * margin, rows as f32 + 2.0 * margin);
        let loop_frames = match self.travel {
            Some(_) => 0,
            None => self.loop_frames,
        };
        let frame = match loop_frames {
            0 => self.frame,
            n => self.frame % n,
        } as f32;
        let [vx, vy] = velocity(self.speed, self.direction, self.wind);
        // Density sets the covered area, so larger flakes are fewer.
        let area = 1.0 + 0.35 * size * size;
        let count = (fw * fh * self.density.clamp(0.0, 1.0) * 0.25 / area).ceil() as u32;

        // Copies follow one another in a row: with few flakes around it would show, so
        // sparse snow gets fewer copies and falls faster instead.
        let max_copies = count / 40;

        let mut drawn = 0;
        let mut i = 0;
        while drawn < count {
            let rnd = |k| hash(i, k, self.seed);
            // 1 = nearest: large, fast and solid. Most flakes are far away.
            let near = 1.0 - depth * (1.0 - rnd(3).powi(2));
            let k = 0.25 + 0.75 * near;
            let m = if loop_frames > 0 {
                loop_motion(
                    vx * k,
                    vy * k,
                    loop_frames,
                    (fw, fh),
                    max_copies.min(count - drawn),
                )
            } else {
                Motion {
                    vx: vx * k,
                    vy: vy * k,
                    copies: 1,
                }
            };
            let mut cycles = 0.008 + 0.017 * rnd(4);
            if loop_frames > 0 {
                let n = loop_frames as f32;
                cycles = (cycles * n).round().max(1.0) / n;
            }
            // Swing at right angles to the fall.
            let swing = self.sway * near * (TAU * (cycles * frame + rnd(5))).sin();
            for copy in 0..m.copies {
                let t = frame + (copy * loop_frames) as f32;
                let [dx, dy] = match self.travel {
                    Some(d) => d.map(|v| v * k),
                    None => [m.vx * t, m.vy * t],
                };
                let x = rnd(1) * fw + dx + swing * down;
                let y = rnd(2) * fh + dy - swing * across;
                let flake = Flake {
                    x: x.rem_euclid(fw) - margin,
                    y: y.rem_euclid(fh) - margin,
                    r: (size * 0.5 * (0.2 + 0.8 * near)).max(min_r),
                    solid: far_solid + (1.0 - far_solid) * near,
                    color: (rnd(6) * colors as f32) as u8,
                };
                self.stamp(&mut cells, cols, rows, &flake, &outline);
            }
            drawn += m.copies;
            i += 1;
        }
        cells
    }

    /// Draw one flake, centred on the cell that contains its position.
    fn stamp(&self, cells: &mut [Cell], cols: usize, rows: usize, f: &Flake, outline: &[f32]) {
        let (cx, cy) = (f.x.floor() as i64, f.y.floor() as i64);
        let blur = f.r * self.softness.clamp(0.0, 1.0);
        let reach = (f.r + blur).ceil() as i64;
        for py in (cy - reach).max(0)..(cy + reach + 1).min(rows as i64) {
            for px in (cx - reach).max(0)..(cx + reach + 1).min(cols as i64) {
                let (dx, dy) = ((px - cx) as f32, (cy - py) as f32);
                let mut d = dx.hypot(dy);
                if self.shape != FlakeShape::Round && d > 0.0 {
                    let turn = dy.atan2(dx).rem_euclid(TAU) / TAU;
                    d /= outline[(turn * STEPS as f32).round() as usize % STEPS];
                }
                let v = if d <= f.r - blur + 1e-3 {
                    f.solid
                } else if blur > 0.0 {
                    f.solid * ((f.r + blur - d) / (2.0 * blur)).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let c = &mut cells[py as usize * cols + px as usize];
                if v > c.0 {
                    *c = (v, f.color);
                }
            }
        }
    }
}

/// The motion closest to `(vx, vy)` cells per frame that closes a loop of `frames`: over a
/// loop, all copies of a flake together cross the field `(fw, fh)` a whole number of times
/// each way.
fn loop_motion(vx: f32, vy: f32, frames: u32, (fw, fh): (f32, f32), max_copies: u32) -> Motion {
    let n = frames as f32;
    let dist = (vx * n).hypot(vy * n);
    if dist < 1e-3 {
        return Motion { vx, vy, copies: 1 };
    }
    let mut best = f32::MAX;
    let mut motion = Motion { vx, vy, copies: 1 };
    for copies in 1..=max_copies.clamp(1, 64) {
        let c = copies as f32;
        // With few copies, a faster flake may be the only one to keep the direction.
        let hurry: &[f32] = if copies <= 4 {
            &[1.0, 1.5, 2.0, 3.0]
        } else {
            &[1.0]
        };
        for q in hurry {
            // Crossings by all copies in a loop; never none, the flake would stand still.
            let (cx, cy) = (vx * n / fw * c * q, vy * n / fh * c * q);
            let (mut kx, mut ky) = (cx.round(), cy.round());
            if kx == 0.0 && ky == 0.0 {
                if cx.abs() > cy.abs() {
                    kx = cx.signum();
                } else {
                    ky = cy.signum();
                }
            }
            let (dx, dy) = (kx * fw / c, ky * fh / c);
            let turn = (vx * dy - vy * dx).atan2(vx * dx + vy * dy).abs();
            let rush = (dx.hypot(dy) / dist).ln().abs();
            let cost = 2.0 * turn + 0.5 * rush + 0.003 * c;
            if cost < best {
                best = cost;
                motion = Motion {
                    vx: dx / n,
                    vy: dy / n,
                    copies,
                };
            }
        }
    }
    motion
}
