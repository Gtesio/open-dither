//! Screen-based "dithers": halftones, line modulation and hexagonal (beehive) cells.
//! These draw shapes on a (rotated) grid instead of deciding pixel by pixel.

use crate::color::{luma, Matcher};
use crate::{Image, Palette, Rgb};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum DotShape {
    #[default]
    Round,
    Square,
    Diamond,
    Line,
}

impl DotShape {
    pub const ALL: [DotShape; 4] = [
        DotShape::Round,
        DotShape::Square,
        DotShape::Diamond,
        DotShape::Line,
    ];
    pub fn label(self) -> &'static str {
        match self {
            DotShape::Round => "Round",
            DotShape::Square => "Square",
            DotShape::Diamond => "Diamond",
            DotShape::Line => "Line",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ModulationMode {
    /// Line thickness follows darkness (engraving look).
    #[default]
    Thickness,
    /// Lines wave, with amplitude following darkness.
    Wave,
}

impl ModulationMode {
    pub const ALL: [ModulationMode; 2] = [ModulationMode::Thickness, ModulationMode::Wave];
    pub fn label(self) -> &'static str {
        match self {
            ModulationMode::Thickness => "Thickness",
            ModulationMode::Wave => "Wave",
        }
    }
}

/// Ink (darkest) and paper (lightest) colours of a palette.
fn ink_and_paper(palette: &Palette) -> (Rgb, Rgb) {
    let ink = palette.darkest().unwrap_or(Rgb(0, 0, 0));
    let paper = palette
        .colors
        .iter()
        .copied()
        .max_by(|a, b| a.luma().total_cmp(&b.luma()))
        .unwrap_or(Rgb(255, 255, 255));
    (ink, paper)
}

/// Darkness 0..=1 of the pixel nearest to (x, y), clamped to the image.
fn darkness_at(img: &Image, x: f32, y: f32) -> f32 {
    let xi = (x.round() as i64).clamp(0, img.width() as i64 - 1) as u32;
    let yi = (y.round() as i64).clamp(0, img.height() as i64 - 1) as u32;
    let p = img.get(xi, yi);
    1.0 - luma(p[0] as f32, p[1] as f32, p[2] as f32) / 255.0
}

/// Rotated grid helper: maps image coords to grid coords and back.
struct Grid {
    cos: f32,
    sin: f32,
    cell: f32,
}

impl Grid {
    fn new(cell: f32, angle_deg: f32) -> Self {
        let a = angle_deg.to_radians();
        Self {
            cos: a.cos(),
            sin: a.sin(),
            cell: cell.max(1.0),
        }
    }
    fn to_grid(&self, x: f32, y: f32) -> (f32, f32) {
        (x * self.cos + y * self.sin, -x * self.sin + y * self.cos)
    }
    fn to_image(&self, u: f32, v: f32) -> (f32, f32) {
        (u * self.cos - v * self.sin, u * self.sin + v * self.cos)
    }
    /// Position inside the cell, -0.5..0.5 on each axis, and the cell centre in image space.
    fn locate(&self, x: f32, y: f32) -> ((f32, f32), (f32, f32)) {
        let (u, v) = self.to_grid(x, y);
        let (cu, cv) = ((u / self.cell).floor() + 0.5, (v / self.cell).floor() + 0.5);
        let local = (u / self.cell - cu, v / self.cell - cv);
        (local, self.to_image(cu * self.cell, cv * self.cell))
    }
}

/// Coverage test: is a point at `local` (-0.5..0.5) inside a dot that covers `amount` (0..=1) of the cell?
fn inside(shape: DotShape, local: (f32, f32), amount: f32) -> bool {
    let (dx, dy) = local;
    match shape {
        DotShape::Round => {
            // Euclidean dot: a black disc up to 50% coverage, then white discs shrinking
            // in the corners, so 100% really is solid ink.
            if amount <= 0.5 {
                dx * dx + dy * dy <= amount / std::f32::consts::PI
            } else {
                let (cx, cy) = (0.5 - dx.abs(), 0.5 - dy.abs());
                cx * cx + cy * cy > (1.0 - amount) / std::f32::consts::PI
            }
        }
        DotShape::Square => {
            let h = amount.sqrt() * 0.5;
            dx.abs() <= h && dy.abs() <= h
        }
        DotShape::Diamond => {
            // Same idea as Round: ink diamond, then shrinking paper diamonds in the corners.
            if amount <= 0.5 {
                dx.abs() + dy.abs() <= (amount * 0.5).sqrt()
            } else {
                (0.5 - dx.abs()) + (0.5 - dy.abs()) > ((1.0 - amount) * 0.5).sqrt()
            }
        }
        DotShape::Line => dy.abs() <= amount * 0.5,
    }
}

pub fn halftone(input: &Image, palette: &Palette, shape: DotShape, cell: f32, angle: f32) -> Image {
    let (ink, paper) = ink_and_paper(palette);
    let grid = Grid::new(cell, angle);
    let mut out = input.clone();
    for y in 0..input.height() {
        for x in 0..input.width() {
            let (local, (cx, cy)) = grid.locate(x as f32 + 0.5, y as f32 + 0.5);
            let amount = darkness_at(input, cx - 0.5, cy - 0.5);
            let c = if inside(shape, local, amount) {
                ink
            } else {
                paper
            };
            let a = input.get(x, y)[3];
            out.set(x, y, [c.0, c.1, c.2, a]);
        }
    }
    out
}

/// Four-colour process halftone: cyan, magenta, yellow and black screens at the
/// classic angles (15°, 75°, 0°, 45°, plus `angle`), printed on white. The palette is
/// not used: the output colours are the ink overlaps.
pub fn cmyk_halftone(input: &Image, shape: DotShape, cell: f32, angle: f32) -> Image {
    let grids = [15.0, 75.0, 0.0, 45.0].map(|a| Grid::new(cell, a + angle));
    let mut out = input.clone();
    let cmyk_at = |x: f32, y: f32| {
        let xi = (x.round() as i64).clamp(0, input.width() as i64 - 1) as u32;
        let yi = (y.round() as i64).clamp(0, input.height() as i64 - 1) as u32;
        let p = input.get(xi, yi);
        let (r, g, b) = (
            p[0] as f32 / 255.0,
            p[1] as f32 / 255.0,
            p[2] as f32 / 255.0,
        );
        let k = 1.0 - r.max(g).max(b);
        if k >= 1.0 {
            return [0.0, 0.0, 0.0, 1.0];
        }
        let d = 1.0 - k;
        [(1.0 - r - k) / d, (1.0 - g - k) / d, (1.0 - b - k) / d, k]
    };
    for y in 0..input.height() {
        for x in 0..input.width() {
            let mut rgb = [1.0f32; 3];
            for (ch, grid) in grids.iter().enumerate() {
                let (local, (cx, cy)) = grid.locate(x as f32 + 0.5, y as f32 + 0.5);
                let amount = cmyk_at(cx - 0.5, cy - 0.5)[ch];
                if inside(shape, local, amount) {
                    match ch {
                        0 => rgb[0] = 0.0,   // cyan absorbs red
                        1 => rgb[1] = 0.0,   // magenta absorbs green
                        2 => rgb[2] = 0.0,   // yellow absorbs blue
                        _ => rgb = [0.0; 3], // black
                    }
                }
            }
            let a = input.get(x, y)[3];
            out.set(
                x,
                y,
                [
                    (rgb[0] * 255.0) as u8,
                    (rgb[1] * 255.0) as u8,
                    (rgb[2] * 255.0) as u8,
                    a,
                ],
            );
        }
    }
    out
}

pub fn modulation(
    input: &Image,
    palette: &Palette,
    mode: ModulationMode,
    spacing: f32,
    angle: f32,
    amplitude: f32,
    frequency: f32,
) -> Image {
    let (ink, paper) = ink_and_paper(palette);
    let grid = Grid::new(spacing, angle);
    let mut out = input.clone();
    for y in 0..input.height() {
        for x in 0..input.width() {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let dark = darkness_at(input, px - 0.5, py - 0.5);
            let (u, v) = grid.to_grid(px, py);
            let on = match mode {
                ModulationMode::Thickness => {
                    let local = v / grid.cell - (v / grid.cell).round();
                    local.abs() <= dark * 0.5
                }
                ModulationMode::Wave => {
                    let wave = (u * frequency * std::f32::consts::TAU / grid.cell).sin()
                        * amplitude
                        * dark;
                    let vv = v / grid.cell + wave;
                    let local = vv - vv.round();
                    // Fixed thin line so the wave displacement carries the image.
                    local.abs() <= 0.12 + 0.2 * dark
                }
            };
            let c = if on { ink } else { paper };
            let a = input.get(x, y)[3];
            out.set(x, y, [c.0, c.1, c.2, a]);
        }
    }
    out
}

/// Ordered dither on a hexagonal grid: each hexagonal cell is a clustered dot whose
/// thresholds grow from the centre, giving a honeycomb texture. Uses the full palette.
pub fn beehive(
    input: &Image,
    palette: &Palette,
    matcher: &Matcher,
    cell: f32,
    spread: f32,
    lines: f32,
) -> Image {
    const BAYER4: [f32; 16] = [
        0., 8., 2., 10., 12., 4., 14., 6., 3., 11., 1., 9., 15., 7., 13., 5.,
    ];
    let s = cell.max(2.0);
    // Glitched bitmap: mix in a Bayer pattern stretched vertically into dotted lines.
    let k = (lines / 20.0).clamp(0.0, 1.0);
    let stretch = 1.0 + lines.max(0.0) / 4.0;
    // Pointy-top hex grid with circumradius `s / 2`.
    let size = s / 2.0;
    let mut out = input.clone();
    for y in 0..input.height() {
        for x in 0..input.width() {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            // Pixel -> axial coordinates.
            let q = (3f32.sqrt() / 3.0 * px - py / 3.0) / size;
            let r = (2.0 / 3.0 * py) / size;
            let (cq, cr) = hex_round(q, r);
            let cx = size * 3f32.sqrt() * (cq + cr / 2.0);
            let cy = size * 1.5 * cr;
            // Normalised distance from the cell centre, 0 (centre) .. ~1 (corner).
            let d = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt() / size;
            let mut t = d.clamp(0.0, 1.0) - 0.5;
            if k > 0.0 {
                let by = (y as f32 / stretch) as u32;
                let b = (BAYER4[((by % 4) * 4 + x % 4) as usize] + 0.5) / 16.0 - 0.5;
                t = t * (1.0 - k) + b * k;
            }
            let p = input.get(x, y);
            let off = t * spread;
            let c = palette.colors
                [matcher.nearest(p[0] as f32 - off, p[1] as f32 - off, p[2] as f32 - off)];
            out.set(x, y, [c.0, c.1, c.2, p[3]]);
        }
    }
    out
}

/// Procedural pattern tiles used as a threshold map ("pattern" dithering).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum TilePattern {
    #[default]
    Bricks,
    Diamonds,
    Crosses,
    Waves,
    Checker,
    Rings,
    Scales,
    Weave,
}

impl TilePattern {
    pub const ALL: [TilePattern; 8] = [
        TilePattern::Bricks,
        TilePattern::Diamonds,
        TilePattern::Crosses,
        TilePattern::Waves,
        TilePattern::Checker,
        TilePattern::Rings,
        TilePattern::Scales,
        TilePattern::Weave,
    ];

    /// Threshold in 0..1 at pixel (`x`, `y`) for a tile of `s` pixels: dark tones only
    /// light up where the value is low, so the shape grows with brightness.
    pub fn threshold(self, x: f32, y: f32, s: f32) -> f32 {
        let fr = |v: f32| v - v.floor();
        let (u, v) = (fr(x / s), fr(y / s));
        match self {
            TilePattern::Bricks => {
                let row = (y / (s * 0.5)).floor();
                let u = fr(x / s + if row as i64 % 2 == 0 { 0.0 } else { 0.5 });
                let v = fr(y / (s * 0.5));
                // Distance to the mortar lines, 0 on the joints.
                let d = (u.min(1.0 - u) * 2.0).min(v.min(1.0 - v) * 4.0);
                1.0 - d.clamp(0.0, 1.0)
            }
            TilePattern::Diamonds => ((u - 0.5).abs() + (v - 0.5).abs()).clamp(0.0, 1.0),
            TilePattern::Crosses => {
                let (a, b) = ((u - 0.5).abs() * 2.0, (v - 0.5).abs() * 2.0);
                a.min(b) * 0.7 + a.max(b) * 0.3
            }
            TilePattern::Waves => {
                let w = fr(y / s + 0.25 * (x / s * std::f32::consts::TAU).sin());
                (w - 0.5).abs() * 2.0
            }
            TilePattern::Checker => {
                let c = ((x / s).floor() + (y / s).floor()) as i64 % 2 == 0;
                let d = ((u - 0.5).abs().max((v - 0.5).abs())) * 2.0;
                if c {
                    d * 0.5
                } else {
                    0.5 + (1.0 - d) * 0.5
                }
            }
            TilePattern::Rings => {
                let r = ((u - 0.5).powi(2) + (v - 0.5).powi(2)).sqrt() * 3.0;
                (fr(r) - 0.5).abs() * 2.0
            }
            TilePattern::Scales => {
                let row = (y / s).floor();
                let u = fr(x / s + if row as i64 % 2 == 0 { 0.0 } else { 0.5 });
                let d = ((u - 0.5).powi(2) + (v - 1.0).powi(2)).sqrt();
                d.clamp(0.0, 1.0)
            }
            TilePattern::Weave => {
                let cell = ((x / s).floor() + (y / s).floor()) as i64 % 2 == 0;
                let t = if cell { u } else { v };
                let across = if cell { v } else { u };
                (((t * 3.0).fract() - 0.5).abs() * 1.2 + (across - 0.5).abs() * 0.8).min(1.0)
            }
        }
    }
}

pub fn tile(
    input: &Image,
    palette: &Palette,
    matcher: &Matcher,
    pattern: TilePattern,
    cell: f32,
    spread: f32,
) -> Image {
    let s = cell.max(2.0);
    let mut out = input.clone();
    for y in 0..input.height() {
        for x in 0..input.width() {
            let t = pattern.threshold(x as f32 + 0.5, y as f32 + 0.5, s) - 0.5;
            let p = input.get(x, y);
            let off = t * spread;
            let c = palette.colors
                [matcher.nearest(p[0] as f32 - off, p[1] as f32 - off, p[2] as f32 - off)];
            out.set(x, y, [c.0, c.1, c.2, p[3]]);
        }
    }
    out
}

fn hex_round(q: f32, r: f32) -> (f32, f32) {
    let s = -q - r;
    let (mut rq, mut rr, rs) = (q.round(), r.round(), s.round());
    let (dq, dr, ds) = ((rq - q).abs(), (rr - r).abs(), (rs - s).abs());
    if dq > dr && dq > ds {
        rq = -rr - rs;
    } else if dr > ds {
        rr = -rq - rs;
    }
    (rq, rr)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn coverage(img: &Image, ink: Rgb) -> f32 {
        img.pixels()
            .iter()
            .filter(|p| [p[0], p[1], p[2]] == [ink.0, ink.1, ink.2])
            .count() as f32
            / img.pixels().len() as f32
    }

    #[test]
    fn halftone_coverage_tracks_darkness() {
        let pal = Palette::black_white();
        for shape in DotShape::ALL {
            for (grey, expected) in [(255u8, 0.0), (128, 0.5), (0, 1.0)] {
                let img = Image::new(96, 96, [grey, grey, grey, 255]);
                let out = halftone(&img, &pal, shape, 16.0, 0.0);
                let cov = coverage(&out, Rgb(0, 0, 0));
                assert!(
                    (cov - expected).abs() < 0.1,
                    "{} grey {grey}: {cov}",
                    shape.label()
                );
            }
        }
    }

    #[test]
    fn cmyk_of_white_is_white_and_black_is_black() {
        let white = cmyk_halftone(
            &Image::new(32, 32, [255, 255, 255, 255]),
            DotShape::Round,
            6.0,
            0.0,
        );
        assert!(white.pixels().iter().all(|p| p[..3] == [255, 255, 255]));
        let black = cmyk_halftone(
            &Image::new(32, 32, [0, 0, 0, 255]),
            DotShape::Round,
            6.0,
            0.0,
        );
        assert!(coverage(&black, Rgb(0, 0, 0)) > 0.95);
    }

    #[test]
    fn modulation_lines_follow_darkness() {
        let pal = Palette::black_white();
        let light = modulation(
            &Image::new(64, 64, [230, 230, 230, 255]),
            &pal,
            ModulationMode::Thickness,
            8.0,
            0.0,
            0.0,
            0.0,
        );
        let dark = modulation(
            &Image::new(64, 64, [30, 30, 30, 255]),
            &pal,
            ModulationMode::Thickness,
            8.0,
            0.0,
            0.0,
            0.0,
        );
        assert!(coverage(&dark, Rgb(0, 0, 0)) > coverage(&light, Rgb(0, 0, 0)) + 0.4);
    }
}
