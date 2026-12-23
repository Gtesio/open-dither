//! Light layers: lens flares, skies, auroras, particles and image
//! layers composited over the picture with blend modes, before or after dithering.
//! Positions and sizes are relative to the image (0..1, sizes in fractions of the
//! shorter side), so a layer looks the same at preview and export resolution, and every
//! number can be keyframed (animate `time` to move auroras and particles).

use crate::effects::BlendMode;
use crate::effects::Stage;
use crate::noise::{hash, value_noise};
use crate::{Image, Rgb};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ParticleShape {
    #[default]
    Dot,
    Star,
    Sparkle,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(tag = "type"))]
pub enum Generator {
    /// Lens flare: core glow, rays, anamorphic streak, halo ring and ghosts.
    LensFlare {
        x: f32,
        y: f32,
        /// Core size, fraction of the shorter side.
        size: f32,
        intensity: f32,
        /// `#rrggbb`.
        color: String,
        /// Number of star rays (0 = none).
        rays: u32,
        /// Horizontal streak length (0 = none).
        streak: f32,
        /// Strength of the halo ring.
        halo: f32,
        /// Number of ghost reflections.
        ghosts: u32,
        seed: u32,
    },
    /// Gradient sky with sun, haze and clouds.
    Sky {
        top: String,
        horizon: String,
        ground: String,
        /// Horizon height, 0 = top, 1 = bottom.
        horizon_y: f32,
        sun_x: f32,
        sun_y: f32,
        sun_size: f32,
        sun_color: String,
        haze: f32,
        /// Cloud cover 0..1.
        clouds: f32,
        cloud_scale: f32,
        time: f32,
        seed: u32,
    },
    /// Aurora curtains.
    Aurora {
        color_a: String,
        color_b: String,
        /// Base height of the curtain, 0 = top, 1 = bottom.
        y: f32,
        /// Curtain height, fraction of the image height.
        height: f32,
        amplitude: f32,
        frequency: f32,
        intensity: f32,
        time: f32,
        seed: u32,
    },
    /// Floating particles, dust, stars or sparkles.
    Particles {
        count: u32,
        size: f32,
        /// 0..1 random size variation.
        jitter: f32,
        color: String,
        shape: ParticleShape,
        /// 0..1, soft glow around each particle.
        glow: f32,
        /// Drift per unit of `time`, in image fractions.
        drift_x: f32,
        drift_y: f32,
        twinkle: f32,
        time: f32,
        seed: u32,
    },
    /// A picture from disk placed over the image.
    Picture {
        path: String,
        x: f32,
        y: f32,
        /// Width as a fraction of the image width.
        scale: f32,
    },
}

impl Generator {
    pub fn all() -> Vec<Generator> {
        vec![
            Generator::LensFlare {
                x: 0.7,
                y: 0.3,
                size: 0.05,
                intensity: 1.0,
                color: "#ffd9a0".into(),
                rays: 6,
                streak: 1.0,
                halo: 0.4,
                ghosts: 5,
                seed: 1,
            },
            Generator::Sky {
                top: "#0b1d4a".into(),
                horizon: "#f2a25c".into(),
                ground: "#1a1410".into(),
                horizon_y: 0.68,
                sun_x: 0.5,
                sun_y: 0.62,
                sun_size: 0.06,
                sun_color: "#fff1c4".into(),
                haze: 0.5,
                clouds: 0.35,
                cloud_scale: 1.0,
                time: 0.0,
                seed: 1,
            },
            Generator::Aurora {
                color_a: "#3dffa0".into(),
                color_b: "#9a5cff".into(),
                y: 0.55,
                height: 0.35,
                amplitude: 0.08,
                frequency: 2.0,
                intensity: 1.0,
                time: 0.0,
                seed: 1,
            },
            Generator::Particles {
                count: 300,
                size: 0.004,
                jitter: 0.6,
                color: "#ffffff".into(),
                shape: ParticleShape::Dot,
                glow: 0.5,
                drift_x: 0.0,
                drift_y: -0.05,
                twinkle: 0.5,
                time: 0.0,
                seed: 1,
            },
            Generator::Picture {
                path: String::new(),
                x: 0.5,
                y: 0.5,
                scale: 0.5,
            },
        ]
    }

    pub fn label(&self) -> &'static str {
        match self {
            Generator::LensFlare { .. } => "Lens flare",
            Generator::Sky { .. } => "Sky",
            Generator::Aurora { .. } => "Aurora",
            Generator::Particles { .. } => "Particles",
            Generator::Picture { .. } => "Picture",
        }
    }

    /// Default blend for a new layer: lights add, skies and pictures cover.
    pub fn default_blend(&self) -> BlendMode {
        match self {
            Generator::Sky { .. } | Generator::Picture { .. } => BlendMode::Normal,
            _ => BlendMode::Screen,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LightLayer {
    pub generator: Generator,
    pub blend: BlendMode,
    pub opacity: f32,
    pub enabled: bool,
}

impl LightLayer {
    pub fn new(generator: Generator) -> Self {
        Self {
            blend: generator.default_blend(),
            generator,
            opacity: 1.0,
            enabled: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct LightSettings {
    pub layers: Vec<LightLayer>,
    /// Before: the light is dithered with the image. After: clean light on top.
    pub stage: Stage,
}

impl Default for LightSettings {
    fn default() -> Self {
        Self {
            layers: Vec::new(),
            stage: Stage::Before,
        }
    }
}

impl LightSettings {
    pub fn is_active(&self) -> bool {
        self.layers.iter().any(|l| l.enabled && l.opacity > 0.0)
    }

    /// [`apply`](Self::apply) if the light belongs to `stage`.
    pub fn apply_stage(&self, stage: Stage, img: &mut Image) {
        if self.stage == stage {
            self.apply(img);
        }
    }

    /// Composite every enabled layer over `img`, in order.
    pub fn apply(&self, img: &mut Image) {
        for l in self.layers.iter().filter(|l| l.enabled && l.opacity > 0.0) {
            let buf = render(&l.generator, img.width(), img.height());
            composite(img, &buf, l.blend, l.opacity);
        }
    }
}

fn hex(s: &str, fallback: Rgb) -> [f32; 3] {
    let c = Rgb::from_hex(s).unwrap_or(fallback);
    [c.0 as f32 / 255.0, c.1 as f32 / 255.0, c.2 as f32 / 255.0]
}

/// RGBA buffer, straight (not premultiplied) colour, 0..1.
type Buf = Vec<[f32; 4]>;

fn composite(img: &mut Image, buf: &Buf, mode: BlendMode, opacity: f32) {
    let o = opacity.clamp(0.0, 1.0);
    for (p, s) in img.pixels_mut().iter_mut().zip(buf) {
        let a = s[3].clamp(0.0, 1.0) * o;
        if a <= 0.0 {
            continue;
        }
        let b = [
            p[0] as f32 / 255.0,
            p[1] as f32 / 255.0,
            p[2] as f32 / 255.0,
        ];
        let m = mode.blend(b, [s[0], s[1], s[2]]);
        // Over transparency the layer shows its own colour and makes the pixel visible.
        let under = p[3] as f32 / 255.0;
        let out_a = a + under * (1.0 - a);
        for c in 0..3 {
            let top = s[c] + (m[c] - s[c]) * under;
            let v = (top * a + b[c] * under * (1.0 - a)) / out_a;
            p[c] = (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
        p[3] = (out_a * 255.0).round() as u8;
    }
}

/// Light (additive) colour → straight colour + alpha.
fn light(rgb: [f32; 3]) -> [f32; 4] {
    let a = rgb[0].max(rgb[1]).max(rgb[2]).min(1.0);
    if a <= 1e-4 {
        return [0.0; 4];
    }
    [
        (rgb[0] / a).min(1.0),
        (rgb[1] / a).min(1.0),
        (rgb[2] / a).min(1.0),
        a,
    ]
}

fn fbm(x: f32, y: f32, seed: u32) -> f32 {
    let mut v = 0.0;
    let mut amp = 0.5;
    let mut f = 1.0;
    for o in 0..4 {
        v += amp * value_noise(x * f, y * f, seed.wrapping_add(o * 131));
        f *= 2.0;
        amp *= 0.5;
    }
    v / 0.9375
}

fn render(g: &Generator, w: u32, h: u32) -> Buf {
    let n = (w * h) as usize;
    let unit = w.min(h).max(1) as f32;
    let (wf, hf) = (w as f32, h as f32);
    let mut out = vec![[0f32; 4]; n];
    match g {
        Generator::LensFlare {
            x,
            y,
            size,
            intensity,
            color,
            rays,
            streak,
            halo,
            ghosts,
            seed,
        } => {
            let col = hex(color, Rgb(255, 220, 160));
            let (fx, fy) = (x * wf, y * hf);
            let s = (size * unit).max(1.0);
            let (cx, cy) = (wf / 2.0, hf / 2.0);
            // Ghosts along the line from the flare through the centre.
            let gs: Vec<(f32, f32, f32, [f32; 3])> = (0..*ghosts)
                .map(|i| {
                    let t = -1.4 + 2.4 * hash(i as i32, 3, *seed);
                    let r = s * (0.4 + 2.2 * hash(i as i32, 5, *seed));
                    let hue = hash(i as i32, 9, *seed);
                    let tint = [
                        0.5 + 0.5 * (hue * std::f32::consts::TAU).cos(),
                        0.5 + 0.5 * (hue * std::f32::consts::TAU + 2.1).cos(),
                        0.5 + 0.5 * (hue * std::f32::consts::TAU + 4.2).cos(),
                    ];
                    (cx + (fx - cx) * t, cy + (fy - cy) * t, r, tint)
                })
                .collect();
            let phase = hash(1, 1, *seed) * std::f32::consts::TAU;
            for py in 0..h {
                for px in 0..w {
                    let (dx, dy) = (px as f32 + 0.5 - fx, py as f32 + 0.5 - fy);
                    let d = (dx * dx + dy * dy).sqrt();
                    let mut v = (-d / s).exp() * 1.2 + (-d / (s * 4.0)).exp() * 0.25;
                    if *rays > 0 {
                        let a = dy.atan2(dx);
                        let r = ((a * *rays as f32 / 2.0 + phase).cos().abs()).powf(40.0);
                        v += r * (-d / (s * 6.0)).exp() * 0.8;
                    }
                    if *streak > 0.0 {
                        v += (-dy.abs() / (s * 0.06)).exp()
                            * (-dx.abs() / (s * 8.0 * streak)).exp()
                            * 0.9;
                    }
                    let mut rgb = col.map(|c| c * v * intensity);
                    if *halo > 0.0 {
                        for (c, k) in [0.97f32, 1.0, 1.03].iter().enumerate() {
                            let rr = s * 5.0 * k;
                            let q = (d - rr) / (s * 0.35);
                            rgb[c] += (-q * q).exp() * halo * 0.35 * intensity;
                        }
                    }
                    for &(gx, gy, r, tint) in &gs {
                        let gd = ((px as f32 - gx).powi(2) + (py as f32 - gy).powi(2)).sqrt();
                        let e = ((r - gd) / (r * 0.15)).clamp(0.0, 1.0);
                        if e > 0.0 {
                            for c in 0..3 {
                                rgb[c] += tint[c] * e * 0.12 * intensity;
                            }
                        }
                    }
                    out[(py * w + px) as usize] = light(rgb);
                }
            }
        }
        Generator::Sky {
            top,
            horizon,
            ground,
            horizon_y,
            sun_x,
            sun_y,
            sun_size,
            sun_color,
            haze,
            clouds,
            cloud_scale,
            time,
            seed,
        } => {
            let (t, hz, gr, sc) = (
                hex(top, Rgb(11, 29, 74)),
                hex(horizon, Rgb(242, 162, 92)),
                hex(ground, Rgb(26, 20, 16)),
                hex(sun_color, Rgb(255, 241, 196)),
            );
            let hy = horizon_y.clamp(0.0, 1.0) * hf;
            let (sx, sy) = (sun_x * wf, sun_y * hf);
            let sr = (sun_size * unit).max(1.0);
            let cs = (cloud_scale.max(0.05) * unit / 3.0).max(1.0);
            for py in 0..h {
                for px in 0..w {
                    let yy = py as f32 + 0.5;
                    let mut c: [f32; 3] = if yy < hy {
                        let k = (yy / hy.max(1.0)).powf(1.6);
                        std::array::from_fn(|i| t[i] + (hz[i] - t[i]) * k)
                    } else {
                        let k = ((yy - hy) / (hf - hy).max(1.0)).powf(0.5);
                        std::array::from_fn(|i| hz[i] + (gr[i] - hz[i]) * k)
                    };
                    // Sun disc and glow.
                    let d = ((px as f32 + 0.5 - sx).powi(2) + (yy - sy).powi(2)).sqrt();
                    if yy < hy + 1.0 {
                        let disc = ((sr - d) / 1.5).clamp(0.0, 1.0);
                        let glow = (-d / (sr * 3.0)).exp() * haze;
                        for i in 0..3 {
                            c[i] = c[i] + (sc[i] - c[i]) * disc + sc[i] * glow * 0.6;
                        }
                    }
                    // Haze near the horizon.
                    let near = (-(yy - hy).abs() / (hf * 0.08)).exp() * haze * 0.5;
                    for i in 0..3 {
                        c[i] += (hz[i] - c[i]) * near;
                    }
                    // Clouds above the horizon.
                    if *clouds > 0.0 && yy < hy {
                        let n = fbm(px as f32 / cs + time, yy / (cs * 0.45), *seed);
                        let cov = ((n - (1.0 - clouds)) * 3.0).clamp(0.0, 1.0);
                        let lit = 0.55 + 0.45 * (1.0 - yy / hy.max(1.0));
                        let cc: [f32; 3] = std::array::from_fn(|i| hz[i] * 0.5 + lit * 0.5);
                        for i in 0..3 {
                            c[i] += (cc[i] - c[i]) * cov * 0.85;
                        }
                    }
                    out[(py * w + px) as usize] = [
                        c[0].clamp(0.0, 1.0),
                        c[1].clamp(0.0, 1.0),
                        c[2].clamp(0.0, 1.0),
                        1.0,
                    ];
                }
            }
        }
        Generator::Aurora {
            color_a,
            color_b,
            y,
            height,
            amplitude,
            frequency,
            intensity,
            time,
            seed,
        } => {
            let (a, b) = (
                hex(color_a, Rgb(61, 255, 160)),
                hex(color_b, Rgb(154, 92, 255)),
            );
            let ch = (height * hf).max(1.0);
            for px in 0..w {
                let u = px as f32 / wf;
                let base = (y + amplitude
                    * (fbm(u * frequency + time * 0.2, 0.5, *seed) * 2.0 - 1.0))
                    * hf;
                // Vertical rays flicker along the curtain.
                let rays = 0.45
                    + 0.55 * value_noise(u * 90.0 + time * 1.5, time * 0.3, seed.wrapping_add(7));
                for py in 0..h {
                    let up = base - py as f32;
                    if up < -ch * 0.08 {
                        continue;
                    }
                    let k = if up < 0.0 {
                        (1.0 + up / (ch * 0.08)).max(0.0)
                    } else {
                        (-up / (ch * 0.45)).exp()
                    };
                    if k <= 0.0 || up > ch * 1.5 {
                        continue;
                    }
                    let m = (up / ch).clamp(0.0, 1.0);
                    let v = k * rays * intensity;
                    let rgb = std::array::from_fn(|i| (a[i] + (b[i] - a[i]) * m) * v);
                    out[(py * w + px) as usize] = light(rgb);
                }
            }
        }
        Generator::Particles {
            count,
            size,
            jitter,
            color,
            shape,
            glow,
            drift_x,
            drift_y,
            twinkle,
            time,
            seed,
        } => {
            let col = hex(color, Rgb(255, 255, 255));
            let mut acc = vec![[0f32; 3]; n];
            for i in 0..(*count).min(20_000) {
                let i = i as i32;
                let x = (hash(i, 1, *seed) + drift_x * time).rem_euclid(1.0) * wf;
                let y = (hash(i, 2, *seed) + drift_y * time).rem_euclid(1.0) * hf;
                let r = (size * unit * (1.0 - jitter * hash(i, 3, *seed))).max(0.5);
                let tw = 1.0
                    - twinkle.clamp(0.0, 1.0)
                        * (0.5
                            + 0.5 * (time * 6.0 + hash(i, 4, *seed) * std::f32::consts::TAU).sin());
                let reach = (r * (2.0 + glow * 6.0)
                    + if *shape == ParticleShape::Dot {
                        0.0
                    } else {
                        r * 6.0
                    })
                .ceil() as i64;
                let (ix, iy) = (x as i64, y as i64);
                for py in (iy - reach).max(0)..(iy + reach + 1).min(h as i64) {
                    for px in (ix - reach).max(0)..(ix + reach + 1).min(w as i64) {
                        let (dx, dy) = (px as f32 + 0.5 - x, py as f32 + 0.5 - y);
                        let d = (dx * dx + dy * dy).sqrt();
                        let mut v =
                            ((r - d) + 0.5).clamp(0.0, 1.0) + (-d / (r * 1.5)).exp() * glow * 0.6;
                        if *shape != ParticleShape::Dot {
                            let arm = |a: f32, b: f32| {
                                (-a.abs() / (r * 0.25)).exp() * (-b.abs() / (r * 5.0)).exp()
                            };
                            v += arm(dx, dy) + arm(dy, dx);
                            if *shape == ParticleShape::Sparkle {
                                let s = std::f32::consts::FRAC_1_SQRT_2;
                                let (u, w2) = ((dx + dy) * s, (dx - dy) * s);
                                v += 0.5 * (arm(u, w2) + arm(w2, u));
                            }
                        }
                        let a = &mut acc[(py as u32 * w + px as u32) as usize];
                        for c in 0..3 {
                            a[c] += col[c] * v * tw;
                        }
                    }
                }
            }
            for (o, a) in out.iter_mut().zip(acc) {
                *o = light(a);
            }
        }
        Generator::Picture { path, x, y, scale } => {
            #[cfg(feature = "io")]
            if let Some(pic) = picture(path) {
                let pw = (scale.max(0.01) * wf).max(1.0);
                let ph = pw * pic.height() as f32 / pic.width().max(1) as f32;
                let (x0, y0) = (x * wf - pw / 2.0, y * hf - ph / 2.0);
                for py in 0..h {
                    for px in 0..w {
                        let u = (px as f32 + 0.5 - x0) / pw;
                        let v = (py as f32 + 0.5 - y0) / ph;
                        if (0.0..1.0).contains(&u) && (0.0..1.0).contains(&v) {
                            let p = pic.get(
                                (u * pic.width() as f32) as u32,
                                (v * pic.height() as f32) as u32,
                            );
                            out[(py * w + px) as usize] = [
                                p[0] as f32 / 255.0,
                                p[1] as f32 / 255.0,
                                p[2] as f32 / 255.0,
                                p[3] as f32 / 255.0,
                            ];
                        }
                    }
                }
            }
            #[cfg(not(feature = "io"))]
            let _ = (path, x, y, scale);
        }
    }
    out
}

/// Pictures loaded from disk, cached by path.
#[cfg(feature = "io")]
fn picture(path: &str) -> Option<std::sync::Arc<Image>> {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<String, Option<Arc<Image>>>>> = OnceLock::new();
    if path.is_empty() {
        return None;
    }
    CACHE
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(path.to_string())
        .or_insert_with(|| crate::io::load(path).ok().map(Arc::new))
        .clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sum(img: &Image) -> u64 {
        img.pixels()
            .iter()
            .map(|p| p[0] as u64 + p[1] as u64 + p[2] as u64)
            .sum()
    }

    #[test]
    fn every_generator_draws() {
        for g in Generator::all() {
            if matches!(g, Generator::Picture { .. }) {
                continue;
            }
            let mut img = Image::new(96, 64, [0, 0, 0, 255]);
            let s = LightSettings {
                layers: vec![LightLayer::new(g.clone())],
                ..Default::default()
            };
            assert!(s.is_active());
            s.apply(&mut img);
            assert!(sum(&img) > 0, "{}", g.label());
        }
    }

    #[test]
    fn flare_is_brightest_at_its_centre() {
        let mut img = Image::new(100, 100, [0, 0, 0, 255]);
        let mut g = Generator::all().remove(0);
        if let Generator::LensFlare { x, y, ghosts, .. } = &mut g {
            (*x, *y, *ghosts) = (0.3, 0.4, 0);
        }
        LightSettings {
            layers: vec![LightLayer::new(g)],
            ..Default::default()
        }
        .apply(&mut img);
        assert!(img.get(30, 40)[0] > 240);
        assert!(img.get(90, 95)[0] < 60);
    }

    #[test]
    fn opacity_and_disabled_layers() {
        let base = Image::new(40, 40, [50, 50, 50, 255]);
        let sky = Generator::all().remove(1);
        let mut l = LightLayer::new(sky);
        l.enabled = false;
        let mut img = base.clone();
        LightSettings {
            layers: vec![l.clone()],
            ..Default::default()
        }
        .apply(&mut img);
        assert_eq!(img, base);
        l.enabled = true;
        l.opacity = 0.5;
        LightSettings {
            layers: vec![l],
            ..Default::default()
        }
        .apply(&mut img);
        assert_ne!(img, base);
    }

    #[test]
    fn particles_move_with_time() {
        let mut g = Generator::all().remove(3);
        let render_at = |g: &Generator| {
            let mut img = Image::new(64, 64, [0, 0, 0, 255]);
            LightSettings {
                layers: vec![LightLayer::new(g.clone())],
                ..Default::default()
            }
            .apply(&mut img);
            img
        };
        let a = render_at(&g);
        if let Generator::Particles { time, .. } = &mut g {
            *time = 1.0;
        }
        assert_ne!(a, render_at(&g));
    }
}
