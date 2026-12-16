//! Shape art: the image is split into cells, and each cell's
//! brightness picks a band; every band has its own shape, size and colour. Band edges
//! can be feathered (ordered or random), shapes rotated and jittered, laid out on a
//! square or hexagonal grid, and drawn smooth or crisp. Custom shapes come from images.
//! A whole setup can be shared as a short "theme code".

use crate::color::{luma, Matcher};
use crate::{ColorMetric, Image, Palette, Rgb};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Shape {
    Empty,
    Dot,
    Circle,
    Ring,
    Square,
    Diamond,
    Triangle,
    Cross,
    Plus,
    Star,
    HLine,
    VLine,
    Slash,
    Full,
    Hexagon,
    Heart,
    /// One of [`ShapeSettings::custom`], by index.
    Custom(u16),
}

impl Shape {
    /// Built-in shapes (custom ones are listed in the settings).
    pub const ALL: [Shape; 16] = [
        Shape::Empty,
        Shape::Dot,
        Shape::Circle,
        Shape::Ring,
        Shape::Square,
        Shape::Diamond,
        Shape::Triangle,
        Shape::Cross,
        Shape::Plus,
        Shape::Star,
        Shape::HLine,
        Shape::VLine,
        Shape::Slash,
        Shape::Hexagon,
        Shape::Heart,
        Shape::Full,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Shape::Empty => "Empty",
            Shape::Dot => "Dot",
            Shape::Circle => "Circle",
            Shape::Ring => "Ring",
            Shape::Square => "Square",
            Shape::Diamond => "Diamond",
            Shape::Triangle => "Triangle",
            Shape::Cross => "Cross",
            Shape::Plus => "Plus",
            Shape::Star => "Star",
            Shape::HLine => "Horizontal line",
            Shape::VLine => "Vertical line",
            Shape::Slash => "Slash",
            Shape::Full => "Full",
            Shape::Hexagon => "Hexagon",
            Shape::Heart => "Heart",
            Shape::Custom(_) => "Custom",
        }
    }

    /// Signed distance at (x, y) in a unit cell centred on 0 (coordinates -0.5..0.5),
    /// for a shape of half-size `r`. Negative = inside. Custom shapes are not handled
    /// here.
    fn sdf(self, x: f32, y: f32, r: f32) -> f32 {
        let (ax, ay) = (x.abs(), y.abs());
        let bar = |w: f32, l: f32, px: f32, py: f32| {
            let dx = px.abs() - l;
            let dy = py.abs() - w;
            dx.max(dy).min(0.0) + (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt()
        };
        match self {
            Shape::Empty | Shape::Custom(_) => f32::INFINITY,
            Shape::Full => ax.max(ay) - r * 1.14,
            Shape::Dot => (x * x + y * y).sqrt() - r * 0.45,
            Shape::Circle => (x * x + y * y).sqrt() - r,
            Shape::Ring => ((x * x + y * y).sqrt() - r * 0.75).abs() - r * 0.22,
            Shape::Square => ax.max(ay) - r * 0.85,
            Shape::Diamond => (ax + ay) * std::f32::consts::FRAC_1_SQRT_2 - r * 0.75,
            Shape::Triangle => {
                // Equilateral triangle pointing up.
                let k = 3f32.sqrt();
                let y = y - r * 0.15;
                (ax * k * 0.5 - y * 0.5).max(y) - r * 0.5
            }
            Shape::Plus => bar(r * 0.22, r, x, y).min(bar(r * 0.22, r, y, x)),
            Shape::Cross => {
                let s = std::f32::consts::FRAC_1_SQRT_2;
                let (u, v) = ((x + y) * s, (x - y) * s);
                bar(r * 0.2, r, u, v).min(bar(r * 0.2, r, v, u))
            }
            Shape::Star => {
                // Five-pointed star via polar modulation.
                let a = y.atan2(x) + std::f32::consts::FRAC_PI_2;
                let d = (x * x + y * y).sqrt();
                let k = (a * 2.5).cos().abs();
                d - r * (0.45 + 0.55 * k.powi(3))
            }
            Shape::HLine => ay - r * 0.3,
            Shape::VLine => ax - r * 0.3,
            Shape::Slash => {
                let s = std::f32::consts::FRAC_1_SQRT_2;
                ((x + y) * s).abs() - r * 0.22
            }
            Shape::Hexagon => {
                let k = 3f32.sqrt() * 0.5;
                (ax * k + ay * 0.5).max(ay) - r * 0.85
            }
            Shape::Heart => {
                // Implicit heart curve, scaled into the cell (pointing down).
                let (u, v) = (x / (r * 1.1), -(y + r * 0.1) / (r * 1.1));
                let a = u * u + v * v - 1.0;
                a * a * a - u * u * v * v * v
            }
        }
    }
}

/// A shape made from an image: an alpha mask, `size × size`, 0 = empty, 255 = ink.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct CustomShape {
    pub name: String,
    pub size: u32,
    pub mask: Vec<u8>,
}

impl CustomShape {
    /// Side of the stored mask.
    pub const SIDE: u32 = 32;

    /// Build a shape from an image. Transparent images use their alpha; opaque ones use
    /// darkness (dark = ink). The shape is centred and fitted in a square.
    pub fn from_image(name: impl Into<String>, img: &Image) -> Self {
        let has_alpha = img.pixels().iter().any(|p| p[3] < 250);
        let ink = |p: [u8; 4]| -> f32 {
            if has_alpha {
                p[3] as f32 / 255.0
            } else {
                1.0 - luma(p[0] as f32, p[1] as f32, p[2] as f32) / 255.0
            }
        };
        // Bounding box of the ink, then fit it in a square.
        let (w, h) = (img.width(), img.height());
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
        for y in 0..h {
            for x in 0..w {
                if ink(img.get(x, y)) > 0.5 {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x + 1);
                    y1 = y1.max(y + 1);
                }
            }
        }
        if x1 <= x0 || y1 <= y0 {
            (x0, y0, x1, y1) = (0, 0, w.max(1), h.max(1));
        }
        let side = (x1 - x0).max(y1 - y0) as f32;
        let (cx, cy) = ((x0 + x1) as f32 / 2.0, (y0 + y1) as f32 / 2.0);
        let n = Self::SIDE;
        let mut mask = vec![0u8; (n * n) as usize];
        for my in 0..n {
            for mx in 0..n {
                // Average a small block of source pixels for each mask pixel.
                let mut acc = 0.0;
                let mut cnt = 0.0;
                for sy in 0..3 {
                    for sx in 0..3 {
                        let u = (mx as f32 + (sx as f32 + 0.5) / 3.0) / n as f32 - 0.5;
                        let v = (my as f32 + (sy as f32 + 0.5) / 3.0) / n as f32 - 0.5;
                        let (px, py) = (cx + u * side, cy + v * side);
                        if px >= 0.0 && py >= 0.0 && (px as u32) < w && (py as u32) < h {
                            acc += ink(img.get(px as u32, py as u32));
                        }
                        cnt += 1.0;
                    }
                }
                mask[(my * n + mx) as usize] = (acc / cnt * 255.0).round() as u8;
            }
        }
        Self {
            name: name.into(),
            size: n,
            mask,
        }
    }

    /// Ink 0..1 at (u, v) in 0..1, bilinear.
    fn sample(&self, u: f32, v: f32) -> f32 {
        let n = self.size as usize;
        if n == 0 || self.mask.len() < n * n || !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v)
        {
            return 0.0;
        }
        let (fx, fy) = (u * n as f32 - 0.5, v * n as f32 - 0.5);
        let (ix, iy) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - ix, fy - iy);
        let at = |x: f32, y: f32| {
            let x = (x as i64).clamp(0, n as i64 - 1) as usize;
            let y = (y as i64).clamp(0, n as i64 - 1) as usize;
            self.mask[y * n + x] as f32 / 255.0
        };
        let a = at(ix, iy) * (1.0 - tx) + at(ix + 1.0, iy) * tx;
        let b = at(ix, iy + 1.0) * (1.0 - tx) + at(ix + 1.0, iy + 1.0) * tx;
        a * (1.0 - ty) + b * ty
    }
}

/// One brightness band: its shape, size (1 = fills the cell) and colour (`#rrggbb`,
/// used by [`ShapeColor::Bands`]; empty = the ink colour).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(from = "BandRepr"))]
pub struct Band {
    pub shape: Shape,
    pub size: f32,
    pub color: String,
}

impl Band {
    pub fn new(shape: Shape) -> Self {
        Self {
            shape,
            size: 1.0,
            color: String::new(),
        }
    }
}

impl From<Shape> for Band {
    fn from(s: Shape) -> Self {
        Band::new(s)
    }
}

/// Older settings stored bands as bare shapes.
#[cfg(feature = "serde")]
#[derive(serde::Deserialize)]
#[serde(untagged)]
enum BandRepr {
    Full {
        shape: Shape,
        #[serde(default = "one")]
        size: f32,
        #[serde(default)]
        color: String,
    },
    Plain(Shape),
}

#[cfg(feature = "serde")]
fn one() -> f32 {
    1.0
}

#[cfg(feature = "serde")]
impl From<BandRepr> for Band {
    fn from(r: BandRepr) -> Self {
        match r {
            BandRepr::Full { shape, size, color } => Band { shape, size, color },
            BandRepr::Plain(s) => Band::new(s),
        }
    }
}

/// How large shapes are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum SizeMode {
    /// Every shape has its band's size.
    #[default]
    Fixed,
    /// Shapes also grow with the amount of ink the cell needs.
    ByBrightness,
}

impl SizeMode {
    pub const ALL: [SizeMode; 2] = [SizeMode::Fixed, SizeMode::ByBrightness];
    pub fn label(self) -> &'static str {
        match self {
            SizeMode::Fixed => "Fixed",
            SizeMode::ByBrightness => "By brightness",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ShapeColor {
    #[default]
    Mono,
    Palette,
    Source,
    /// Each band's own colour.
    Bands,
}

impl ShapeColor {
    pub const ALL: [ShapeColor; 4] = [
        ShapeColor::Mono,
        ShapeColor::Palette,
        ShapeColor::Source,
        ShapeColor::Bands,
    ];
    pub fn label(self) -> &'static str {
        match self {
            ShapeColor::Mono => "Mono",
            ShapeColor::Palette => "Palette",
            ShapeColor::Source => "Source",
            ShapeColor::Bands => "Bands",
        }
    }
}

/// How cells near a band edge are mixed between the two bands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Feather {
    /// Bayer pattern: even, regular mix.
    #[default]
    Ordered,
    /// Random mix.
    Random,
}

/// Grid the cells sit on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Layout {
    #[default]
    Square,
    /// Every other row shifted by half a cell (honeycomb).
    Hex,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct ShapeSettings {
    /// Bands from the one needing the least ink to the most.
    pub bands: Vec<Band>,
    /// Where each band starts (0..1, one value per band edge, ascending). Empty or
    /// the wrong length = even bands.
    pub stops: Vec<f32>,
    /// Cell size in pixels.
    pub cell: u32,
    /// Size of every shape (1 = 100 %).
    pub scale: f32,
    pub size: SizeMode,
    pub color: ShapeColor,
    /// Background colour as `#rrggbb`; empty = from the palette.
    pub background: String,
    /// Dark shapes on a light background instead of light on dark.
    pub invert: bool,
    /// Rotation of every shape, degrees.
    pub rotation: f32,
    /// Random extra rotation per cell, up to ± this many degrees.
    pub rotation_jitter: f32,
    /// Mix of neighbouring bands near band edges, 0..1.
    pub feather: f32,
    pub feather_style: Feather,
    /// Tone curve before picking bands: > 0 pushes cells to denser bands, < 0 lighter.
    pub tone: f32,
    pub layout: Layout,
    /// No anti-aliasing: hard pixel edges.
    pub crisp: bool,
    pub seed: u32,
    /// Shapes made from images, used by [`Shape::Custom`].
    pub custom: Vec<CustomShape>,
}

impl Default for ShapeSettings {
    fn default() -> Self {
        Self {
            bands: [
                Shape::Empty,
                Shape::Dot,
                Shape::Plus,
                Shape::Diamond,
                Shape::Circle,
                Shape::Square,
            ]
            .into_iter()
            .map(Band::new)
            .collect(),
            stops: Vec::new(),
            cell: 12,
            scale: 1.0,
            size: SizeMode::Fixed,
            color: ShapeColor::Mono,
            background: String::new(),
            invert: false,
            rotation: 0.0,
            rotation_jitter: 0.0,
            feather: 0.0,
            feather_style: Feather::Ordered,
            tone: 0.0,
            layout: Layout::Square,
            crisp: false,
            seed: 1,
            custom: Vec::new(),
        }
    }
}

impl ShapeSettings {
    /// Band edges in 0..1 (`bands.len() - 1` values, ascending).
    pub fn edges(&self) -> Vec<f32> {
        let n = self.bands.len().max(1);
        if self.stops.len() == n - 1 {
            let mut v: Vec<f32> = self.stops.iter().map(|s| s.clamp(0.0, 1.0)).collect();
            v.sort_by(f32::total_cmp);
            v
        } else {
            (1..n).map(|i| i as f32 / n as f32).collect()
        }
    }
}

fn hash(x: u32, y: u32, seed: u32) -> f32 {
    let mut h =
        x.wrapping_mul(0x8DA6_B343) ^ y.wrapping_mul(0xD816_3841) ^ seed.wrapping_mul(0xCB1A_B31F);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5BD1_E995);
    h ^= h >> 15;
    (h >> 8) as f32 / (1u32 << 24) as f32
}

const BAYER4: [u8; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];

pub fn render(input: &Image, s: &ShapeSettings, palette: &Palette, metric: ColorMetric) -> Image {
    let cell = s.cell.max(3);
    let dark = palette.darkest().unwrap_or(Rgb(0, 0, 0));
    let light = palette
        .colors
        .iter()
        .copied()
        .max_by(|a, b| a.luma().total_cmp(&b.luma()))
        .unwrap_or(Rgb(255, 255, 255));
    let (fg, mut bg) = if s.invert {
        (dark, light)
    } else {
        (light, dark)
    };
    let palette_bg = bg;
    if let Some(c) = Rgb::from_hex(&s.background) {
        bg = c;
    }
    let ink_is_light = fg.luma() >= palette_bg.luma();
    let bg_idx = palette.colors.iter().position(|&c| c == palette_bg);
    let matcher = Matcher::new(&palette.colors, metric);
    let fallback = [Band::new(Shape::Empty), Band::new(Shape::Circle)];
    let bands: &[Band] = if s.bands.is_empty() {
        &fallback
    } else {
        &s.bands
    };
    let band_colors: Vec<Rgb> = bands
        .iter()
        .map(|b| Rgb::from_hex(&b.color).unwrap_or(fg))
        .collect();
    let edges = {
        let mut e = s.edges();
        e.truncate(bands.len() - 1);
        e
    };
    let tone = 2f32.powf(-s.tone.clamp(-3.0, 3.0));
    let (w, h) = (input.width(), input.height());
    let mut out = Image::new(w, h, [bg.0, bg.1, bg.2, 255]);
    let ss: u32 = if s.crisp { 1 } else { 4 };
    let row_h = match s.layout {
        Layout::Square => cell as f32,
        Layout::Hex => cell as f32 * 0.866,
    };
    let rows = (h as f32 / row_h).ceil() as u32 + 1;
    let cols = w.div_ceil(cell) + 1;
    for cy in 0..rows {
        let shift = if s.layout == Layout::Hex && cy % 2 == 1 {
            cell as f32 * 0.5
        } else {
            0.0
        };
        for cx in 0..cols {
            // Cell centre, and the pixels it samples / may draw into.
            let (ccx, ccy) = (
                cx as f32 * cell as f32 + cell as f32 * 0.5 - shift,
                cy as f32 * row_h + row_h * 0.5,
            );
            let half = cell as f32 * 0.5;
            let sx0 = (ccx - half).max(0.0) as u32;
            let sy0 = (ccy - row_h * 0.5).max(0.0) as u32;
            let sx1 = ((ccx + half).ceil() as u32).min(w);
            let sy1 = ((ccy + row_h * 0.5).ceil() as u32).min(h);
            if sx0 >= sx1 || sy0 >= sy1 {
                continue;
            }
            let (mut sr, mut sg, mut sb, mut n) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for y in sy0..sy1 {
                for x in sx0..sx1 {
                    let p = input.get(x, y);
                    sr += p[0] as f32;
                    sg += p[1] as f32;
                    sb += p[2] as f32;
                    n += 1.0;
                }
            }
            let (ar, ag, ab) = (sr / n, sg / n, sb / n);
            let l = luma(ar, ag, ab) / 255.0;
            let mut want = if ink_is_light { l } else { 1.0 - l };
            want = want.clamp(0.0, 1.0).powf(tone);
            // Feather: shift the value by a pattern before picking the band.
            if s.feather > 0.0 {
                let t = match s.feather_style {
                    Feather::Ordered => {
                        (BAYER4[((cy % 4) * 4 + cx % 4) as usize] as f32 + 0.5) / 16.0
                    }
                    Feather::Random => hash(cx, cy, s.seed),
                };
                let span = 1.0 / bands.len() as f32;
                want += (t - 0.5) * s.feather.clamp(0.0, 1.0) * span * 2.0;
            }
            let band = edges
                .iter()
                .filter(|&&e| want >= e)
                .count()
                .min(bands.len() - 1);
            let b = &bands[band];
            if b.shape == Shape::Empty || b.size <= 0.0 {
                continue;
            }
            let custom = match b.shape {
                Shape::Custom(i) => match s.custom.get(i as usize) {
                    Some(c) => Some(c),
                    None => continue,
                },
                _ => None,
            };
            let mut radius = 0.44 * b.size * s.scale.max(0.0);
            if s.size == SizeMode::ByBrightness {
                radius *= 0.35 + 0.8 * want.clamp(0.0, 1.0).sqrt();
            }
            let col = match s.color {
                ShapeColor::Mono => fg,
                ShapeColor::Palette => match bg_idx {
                    Some(i) => palette.colors[matcher.nearest_excluding(ar, ag, ab, i)],
                    None => palette.colors[matcher.nearest(ar, ag, ab)],
                },
                ShapeColor::Source => Rgb(ar as u8, ag as u8, ab as u8),
                ShapeColor::Bands => band_colors[band],
            };
            let mut rot = s.rotation;
            if s.rotation_jitter != 0.0 {
                rot += (hash(cx, cy, s.seed ^ 0xA5A5) * 2.0 - 1.0) * s.rotation_jitter;
            }
            let rot = rot.to_radians();
            let (cr, sn) = (rot.cos(), rot.sin());
            // Draw area: the shape may grow past its cell when scaled up.
            let reach = (half * (radius / 0.44).max(1.0) * 1.5).ceil();
            let dx0 = (ccx - reach).max(0.0) as u32;
            let dy0 = (ccy - reach).max(0.0) as u32;
            let dx1 = ((ccx + reach).ceil() as u32).min(w);
            let dy1 = ((ccy + reach).ceil() as u32).min(h);
            for y in dy0..dy1 {
                for x in dx0..dx1 {
                    let mut hit = 0.0f32;
                    for sy in 0..ss {
                        for sx in 0..ss {
                            let lx = (x as f32 + (sx as f32 + 0.5) / ss as f32 - ccx) / cell as f32;
                            let ly = (y as f32 + (sy as f32 + 0.5) / ss as f32 - ccy) / cell as f32;
                            let (rx, ry) = (lx * cr + ly * sn, -lx * sn + ly * cr);
                            hit += match custom {
                                Some(c) => {
                                    let k = 2.0 * radius * 1.14;
                                    let v = c.sample(rx / k + 0.5, ry / k + 0.5);
                                    if s.crisp {
                                        (v >= 0.5) as u8 as f32
                                    } else {
                                        v
                                    }
                                }
                                None => (b.shape.sdf(rx, ry, radius) <= 0.0) as u8 as f32,
                            };
                        }
                    }
                    if hit > 0.0 {
                        let a = hit / (ss * ss) as f32;
                        let cur = out.get(x, y);
                        let mix =
                            |f: u8, b: u8| (b as f32 + (f as f32 - b as f32) * a).round() as u8;
                        out.set(
                            x,
                            y,
                            [
                                mix(col.0, cur[0]),
                                mix(col.1, cur[1]),
                                mix(col.2, cur[2]),
                                255,
                            ],
                        );
                    }
                }
            }
        }
    }
    out
}

/// Shareable "theme codes": the whole shape setup as one line of text.
#[cfg(feature = "serde")]
pub mod theme_code {
    use super::ShapeSettings;

    const PREFIX: &str = "DFSHAPES1:";
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

    /// Encode settings as a theme code.
    pub fn encode(s: &ShapeSettings) -> String {
        let json = serde_json::to_vec(s).unwrap_or_default();
        let mut out = String::from(PREFIX);
        for chunk in json.chunks(3) {
            let b = [
                chunk[0],
                *chunk.get(1).unwrap_or(&0),
                *chunk.get(2).unwrap_or(&0),
            ];
            let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
            for i in 0..=chunk.len() {
                out.push(ALPHABET[(n >> (18 - 6 * i) & 63) as usize] as char);
            }
        }
        out
    }

    /// Decode a theme code (whitespace is ignored).
    pub fn decode(code: &str) -> Result<ShapeSettings, String> {
        let body: String = code.split_whitespace().collect();
        let body = body
            .strip_prefix(PREFIX)
            .ok_or("non è un codice tema di Dither Forge")?;
        let mut bytes = Vec::with_capacity(body.len() * 3 / 4);
        let (mut acc, mut bits) = (0u32, 0u32);
        for c in body.bytes() {
            let v = ALPHABET
                .iter()
                .position(|&a| a == c)
                .ok_or("carattere non valido nel codice")? as u32;
            acc = acc << 6 | v;
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                bytes.push((acc >> bits & 0xFF) as u8);
            }
        }
        serde_json::from_slice(&bytes).map_err(|e| format!("codice tema non valido: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ink(img: &Image) -> u32 {
        img.pixels().iter().map(|p| p[0] as u32).sum::<u32>()
    }

    #[test]
    fn brighter_cells_get_denser_shapes() {
        let s = ShapeSettings::default();
        let pal = Palette::black_white();
        let ink_at = |v: u8| {
            let img = Image::new(48, 48, [v, v, v, 255]);
            ink(&render(&img, &s, &pal, ColorMetric::Redmean))
        };
        assert_eq!(ink_at(0), 0, "black cells stay empty");
        assert!(ink_at(250) > ink_at(120));
        assert!(ink_at(120) > ink_at(40));
    }

    #[test]
    fn every_shape_draws_something() {
        for shape in Shape::ALL.into_iter().filter(|&s| s != Shape::Empty) {
            for crisp in [false, true] {
                let s = ShapeSettings {
                    bands: vec![Band::new(shape)],
                    crisp,
                    ..Default::default()
                };
                let img = Image::new(24, 24, [255, 255, 255, 255]);
                let out = render(&img, &s, &Palette::black_white(), ColorMetric::Redmean);
                assert!(out.pixels().iter().any(|p| p[0] > 0), "{}", shape.label());
            }
        }
    }

    #[test]
    fn band_sizes_colours_and_background() {
        let img = Image::new(48, 48, [255, 255, 255, 255]);
        let pal = Palette::black_white();
        let mk = |size: f32| ShapeSettings {
            bands: vec![Band {
                shape: Shape::Circle,
                size,
                color: "#ff0000".into(),
            }],
            color: ShapeColor::Bands,
            background: "#0000ff".into(),
            ..Default::default()
        };
        let small = render(&img, &mk(0.4), &pal, ColorMetric::Redmean);
        let big = render(&img, &mk(1.0), &pal, ColorMetric::Redmean);
        assert!(ink(&big) > ink(&small) * 2);
        assert_eq!(big.get(0, 0), [0, 0, 255, 255]);
        assert_eq!(big.get(6, 6), [255, 0, 0, 255]);
    }

    #[test]
    fn stops_move_band_edges() {
        let img = Image::new(36, 36, [128, 128, 128, 255]);
        let pal = Palette::black_white();
        let mut s = ShapeSettings {
            bands: vec![Band::new(Shape::Empty), Band::new(Shape::Full)],
            ..Default::default()
        };
        s.stops = vec![0.9];
        assert_eq!(ink(&render(&img, &s, &pal, ColorMetric::Redmean)), 0);
        s.stops = vec![0.1];
        assert!(ink(&render(&img, &s, &pal, ColorMetric::Redmean)) > 0);
        // Feathering mixes the two bands around the edge.
        s.stops = vec![0.5];
        s.feather = 1.0;
        let out = render(&img, &s, &pal, ColorMetric::Redmean);
        let lit = out.pixels().iter().filter(|p| p[0] > 128).count();
        assert!(lit > 100 && lit < 36 * 36 - 100, "{lit}");
    }

    #[test]
    fn custom_shape_from_image() {
        // A black "L" on white.
        let mut src = Image::new(20, 20, [255, 255, 255, 255]);
        for y in 2..18 {
            for x in 2..6 {
                src.set(x, y, [0, 0, 0, 255]);
            }
        }
        for y in 14..18 {
            for x in 2..16 {
                src.set(x, y, [0, 0, 0, 255]);
            }
        }
        let c = CustomShape::from_image("L", &src);
        assert_eq!(c.mask.len(), 32 * 32);
        assert!(c.mask[(16 * 32 + 2) as usize] > 200, "left bar is ink");
        assert!(c.mask[(4 * 32 + 28) as usize] < 50, "top right is empty");
        let s = ShapeSettings {
            bands: vec![Band::new(Shape::Custom(0))],
            custom: vec![c],
            cell: 24,
            ..Default::default()
        };
        let img = Image::new(24, 24, [255, 255, 255, 255]);
        let out = render(&img, &s, &Palette::black_white(), ColorMetric::Redmean);
        assert!(out.get(4, 12)[0] > 128);
        assert!(out.get(20, 4)[0] < 64);
    }

    #[test]
    fn hex_layout_and_jitter_render() {
        let img = Image::new(60, 60, [200, 200, 200, 255]);
        let s = ShapeSettings {
            layout: Layout::Hex,
            rotation_jitter: 45.0,
            feather_style: Feather::Random,
            feather: 0.5,
            tone: 1.0,
            ..Default::default()
        };
        let out = render(&img, &s, &Palette::black_white(), ColorMetric::Redmean);
        assert!(ink(&out) > 0);
    }

    #[cfg(feature = "serde")]
    #[test]
    fn theme_codes_and_old_bands() {
        let s = ShapeSettings {
            rotation: 15.0,
            stops: vec![0.2, 0.4, 0.5, 0.7, 0.9],
            ..Default::default()
        };
        let code = theme_code::encode(&s);
        assert!(code.starts_with("DFSHAPES1:"));
        assert_eq!(theme_code::decode(&code).unwrap(), s);
        assert!(theme_code::decode("DFSHAPES1:%%").is_err());
        let old: ShapeSettings =
            serde_json::from_str(r#"{"bands":["Empty","Dot",{"Custom":0}],"cell":9}"#).unwrap();
        assert_eq!(old.bands[1], Band::new(Shape::Dot));
        assert_eq!(old.bands[2].shape, Shape::Custom(0));
    }
}
