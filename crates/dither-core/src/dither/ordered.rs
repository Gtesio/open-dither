//! Threshold-map (ordered) dithering and plain thresholding.

use crate::color::Matcher;
use crate::{Image, Palette};
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Matrix {
    Bayer2,
    Bayer4,
    Bayer8,
    Bayer16,
    /// Clustered-dot screen (dots grow from the cell centre, like a halftone).
    ClusterDot4,
    ClusterDot8,
    /// 64×64 blue-noise mask generated with the void-and-cluster method.
    BlueNoise,
    /// Interleaved gradient noise (Jimenez 2014): cheap, low-discrepancy, no visible tile.
    InterleavedGradient,
    /// Uncorrelated random thresholds.
    WhiteNoise,
}

impl Matrix {
    pub const ALL: [Matrix; 9] = [
        Matrix::Bayer2,
        Matrix::Bayer4,
        Matrix::Bayer8,
        Matrix::Bayer16,
        Matrix::ClusterDot4,
        Matrix::ClusterDot8,
        Matrix::BlueNoise,
        Matrix::InterleavedGradient,
        Matrix::WhiteNoise,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Matrix::Bayer2 => "Bayer 2×2",
            Matrix::Bayer4 => "Bayer 4×4",
            Matrix::Bayer8 => "Bayer 8×8",
            Matrix::Bayer16 => "Bayer 16×16",
            Matrix::ClusterDot4 => "Cluster dot 4×4",
            Matrix::ClusterDot8 => "Cluster dot 8×8",
            Matrix::BlueNoise => "Blue noise",
            Matrix::InterleavedGradient => "Interleaved gradient noise",
            Matrix::WhiteNoise => "White noise",
        }
    }

    /// Threshold offset for pixel `(x, y)`, in -0.5 ..< 0.5.
    pub fn map(self) -> ThresholdMap {
        match self {
            Matrix::Bayer2 => ThresholdMap::Tile(bayer(1)),
            Matrix::Bayer4 => ThresholdMap::Tile(bayer(2)),
            Matrix::Bayer8 => ThresholdMap::Tile(bayer(3)),
            Matrix::Bayer16 => ThresholdMap::Tile(bayer(4)),
            Matrix::ClusterDot4 => ThresholdMap::Tile(cluster_dot(4)),
            Matrix::ClusterDot8 => ThresholdMap::Tile(cluster_dot(8)),
            Matrix::BlueNoise => ThresholdMap::Tile(blue_noise().clone()),
            Matrix::InterleavedGradient => ThresholdMap::Ign,
            Matrix::WhiteNoise => ThresholdMap::White,
        }
    }
}

/// A source of per-pixel thresholds.
pub enum ThresholdMap {
    /// Square tile of side `n`, row-major, values in -0.5 ..< 0.5.
    Tile((usize, Vec<f32>)),
    Ign,
    White,
}

impl ThresholdMap {
    #[inline]
    pub fn at(&self, x: usize, y: usize) -> f32 {
        match self {
            ThresholdMap::Tile((n, t)) => t[(y % n) * n + (x % n)],
            ThresholdMap::Ign => {
                let v = 52.982_918 * (0.067_110_56 * x as f32 + 0.005_837_15 * y as f32).fract();
                v.fract() - 0.5
            }
            ThresholdMap::White => {
                // Stateless integer hash so results are deterministic and parallel-friendly.
                let mut h =
                    (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77);
                h ^= h >> 15;
                h = h.wrapping_mul(0x2C1B_3C6D);
                h ^= h >> 12;
                h = h.wrapping_mul(0x297A_2D39);
                h ^= h >> 15;
                (h >> 8) as f32 / (1u32 << 24) as f32 - 0.5
            }
        }
    }
}

/// Turn ranks 0..n² into centred thresholds.
fn ranks_to_thresholds(n: usize, ranks: &[usize]) -> (usize, Vec<f32>) {
    let total = (n * n) as f32;
    (
        n,
        ranks
            .iter()
            .map(|&r| (r as f32 + 0.5) / total - 0.5)
            .collect(),
    )
}

/// Bayer 4×4 ranks (0..16), row-major.
pub(crate) const BAYER4: [u8; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];

fn bayer(order: u32) -> (usize, Vec<f32>) {
    let n = 1usize << order;
    let ranks: Vec<usize> = (0..n * n).map(|i| bayer_index(i % n, i / n, n)).collect();
    ranks_to_thresholds(n, &ranks)
}

/// Bayer index via bit interleaving: the lowest coordinate bits decide the highest
/// rank bits, so consecutive thresholds land as far apart as possible.
fn bayer_index(x: usize, y: usize, n: usize) -> usize {
    let mut v = 0;
    let mut bit = 1;
    while bit < n {
        let xb = (x & bit != 0) as usize;
        let yb = (y & bit != 0) as usize;
        v = (v << 2) | ((xb ^ yb) << 1) | yb;
        bit <<= 1;
    }
    v
}

/// Clustered dot: cells ranked by a round spot function, so the dot grows from the centre.
fn cluster_dot(n: usize) -> (usize, Vec<f32>) {
    use std::f32::consts::TAU;
    let spot = |i: usize| {
        let (x, y) = ((i % n) as f32 + 0.5, (i / n) as f32 + 0.5);
        (TAU * x / n as f32).cos() + (TAU * y / n as f32).cos()
    };
    // Lowest spot value (cell centre) lights first.
    let mut order: Vec<usize> = (0..n * n).collect();
    order.sort_by(|&a, &b| spot(a).total_cmp(&spot(b)).then(a.cmp(&b)));
    let mut ranks = vec![0; n * n];
    for (rank, &i) in order.iter().enumerate() {
        ranks[i] = rank;
    }
    ranks_to_thresholds(n, &ranks)
}

fn blue_noise() -> &'static (usize, Vec<f32>) {
    static MASK: OnceLock<(usize, Vec<f32>)> = OnceLock::new();
    MASK.get_or_init(|| {
        let n = 64;
        ranks_to_thresholds(n, &void_and_cluster(n, 1.5))
    })
}

/// Ulichney's void-and-cluster algorithm. Returns a rank for every cell of an n×n
/// toroidal tile. Deterministic (fixed seed).
fn void_and_cluster(n: usize, sigma: f32) -> Vec<usize> {
    let size = n * n;
    // Toroidal Gaussian kernel, indexed by (dy * n + dx).
    let kernel: Vec<f32> = (0..size)
        .map(|i| {
            let wrap = |d: usize| d.min(n - d) as f32;
            let (dx, dy) = (wrap(i % n), wrap(i / n));
            (-(dx * dx + dy * dy) / (2.0 * sigma * sigma)).exp()
        })
        .collect();
    let mut energy = vec![0.0f32; size];
    let mut on = vec![false; size];
    let toggle = |energy: &mut [f32], on: &mut [bool], p: usize, set: bool| {
        on[p] = set;
        let (px, py) = (p % n, p / n);
        let sign = if set { 1.0 } else { -1.0 };
        for (q, e) in energy.iter_mut().enumerate() {
            let dx = (q % n + n - px) % n;
            let dy = (q / n + n - py) % n;
            *e += sign * kernel[dy * n + dx];
        }
    };
    let tightest = |energy: &[f32], on: &[bool]| {
        (0..size)
            .filter(|&i| on[i])
            .max_by(|&a, &b| energy[a].total_cmp(&energy[b]))
            .unwrap()
    };
    let largest_void = |energy: &[f32], on: &[bool]| {
        (0..size)
            .filter(|&i| !on[i])
            .min_by(|&a, &b| energy[a].total_cmp(&energy[b]))
            .unwrap()
    };

    // Initial random pattern (~10% on).
    let mut seed = 0x2545_F491_u32;
    let ones = size / 10;
    let mut placed = 0;
    while placed < ones {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let p = seed as usize % size;
        if !on[p] {
            toggle(&mut energy, &mut on, p, true);
            placed += 1;
        }
    }
    // Relax into a well-spread prototype pattern.
    loop {
        let c = tightest(&energy, &on);
        toggle(&mut energy, &mut on, c, false);
        let v = largest_void(&energy, &on);
        toggle(&mut energy, &mut on, v, true);
        if v == c {
            break;
        }
    }
    let proto_on = on.clone();
    let proto_energy = energy.clone();
    let mut rank = vec![0usize; size];

    // Phase 1: remove the tightest clusters, ranking downwards.
    for r in (0..ones).rev() {
        let c = tightest(&energy, &on);
        toggle(&mut energy, &mut on, c, false);
        rank[c] = r;
    }
    // Phases 2 and 3: from the prototype, fill the largest voids, ranking upwards.
    on = proto_on;
    energy = proto_energy;
    for r in ones..size {
        let v = largest_void(&energy, &on);
        toggle(&mut energy, &mut on, v, true);
        rank[v] = r;
    }
    rank
}

pub fn apply(
    input: &Image,
    palette: &Palette,
    matcher: &Matcher,
    matrix: Matrix,
    spread: f32,
) -> Image {
    let map = matrix.map();
    let w = input.width() as usize;
    let mut out = input.clone();
    for (i, p) in out.pixels_mut().iter_mut().enumerate() {
        let d = map.at(i % w, i / w) * spread;
        let c = palette.colors[matcher.nearest(p[0] as f32 + d, p[1] as f32 + d, p[2] as f32 + d)];
        *p = [c.0, c.1, c.2, p[3]];
    }
    out
}

pub fn threshold(input: &Image, palette: &Palette, matcher: &Matcher) -> Image {
    let mut out = input.clone();
    for p in out.pixels_mut() {
        let c = palette.colors[matcher.nearest(p[0] as f32, p[1] as f32, p[2] as f32)];
        *p = [c.0, c.1, c.2, p[3]];
    }
    out
}

/// Wave dither: an ordered threshold matrix sampled through a wave distortion, so the
/// pattern ripples across the image. `amplitude` in pixels, `wavelength` in pixels,
/// `phase` 0..1 (animate it to make the waves move), `spread` 0..255.
#[allow(clippy::too_many_arguments)]
pub fn wave(
    input: &Image,
    palette: &Palette,
    matcher: &Matcher,
    matrix: Matrix,
    amplitude: f32,
    wavelength: f32,
    phase: f32,
    spread: f32,
) -> Image {
    let map = matrix.map();
    let wl = wavelength.max(2.0);
    let tau = std::f32::consts::TAU;
    let mut out = input.clone();
    for y in 0..input.height() {
        for x in 0..input.width() {
            let (fx, fy) = (x as f32, y as f32);
            let sx = fx + amplitude * (tau * (fy / wl + phase)).sin();
            let sy = fy + amplitude * (tau * (fx / wl + phase * 0.7)).sin();
            let t = map.at(
                sx.rem_euclid(4096.0) as usize,
                sy.rem_euclid(4096.0) as usize,
            );
            let p = input.get(x, y);
            let off = t * spread;
            let c = palette.colors
                [matcher.nearest(p[0] as f32 + off, p[1] as f32 + off, p[2] as f32 + off)];
            out.set(x, y, [c.0, c.1, c.2, p[3]]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bayer4_matches_reference() {
        let got: Vec<u8> = (0..16)
            .map(|i| bayer_index(i % 4, i / 4, 4) as u8)
            .collect();
        assert_eq!(got, BAYER4);
    }

    #[test]
    fn bayer2_matches_reference() {
        // Classic 2x2: [[0, 2], [3, 1]]
        let got: Vec<usize> = (0..4).map(|i| bayer_index(i % 2, i / 2, 2)).collect();
        assert_eq!(got, vec![0, 2, 3, 1]);
    }

    /// Every tiled map must use each threshold level exactly once.
    #[test]
    fn tiles_are_permutations() {
        for m in Matrix::ALL {
            if let ThresholdMap::Tile((n, t)) = m.map() {
                let mut ranks: Vec<usize> = t
                    .iter()
                    .map(|v| ((v + 0.5) * (n * n) as f32 - 0.5).round() as usize)
                    .collect();
                ranks.sort_unstable();
                assert_eq!(ranks, (0..n * n).collect::<Vec<_>>(), "{}", m.label());
            }
        }
    }

    #[test]
    fn procedural_maps_stay_in_range() {
        for m in [Matrix::InterleavedGradient, Matrix::WhiteNoise] {
            let map = m.map();
            for y in 0..50 {
                for x in 0..50 {
                    let v = map.at(x, y);
                    assert!((-0.5..0.5).contains(&v), "{} {v}", m.label());
                }
            }
        }
    }

    #[test]
    fn blue_noise_has_little_low_frequency_energy() {
        // In a blue-noise mask, any 8x8 window averages close to the global mean (0).
        let (n, t) = blue_noise();
        for wy in (0..*n).step_by(8) {
            for wx in (0..*n).step_by(8) {
                let mean: f32 = (0..64)
                    .map(|i| t[(wy + i / 8) * n + wx + i % 8])
                    .sum::<f32>()
                    / 64.0;
                assert!(mean.abs() < 0.08, "window ({wx},{wy}) mean {mean}");
            }
        }
    }
}
