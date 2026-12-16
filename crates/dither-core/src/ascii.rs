//! ASCII art: the image is split into character cells and each
//! cell gets a glyph. Most sets pick the glyph whose ink best matches the cell's
//! brightness; braille sets the dots of each cell one by one, arrows follow the
//! direction of the light, and text mode writes a phrase (a name, initials…) over the
//! lit cells. The result can be rendered back to an image (with a bundled font, or any
//! TTF/OTF file) or exported as plain text.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use ab_glyph::{Font, FontArc, PxScale, ScaleFont};

use crate::color::{luma, Matcher};
use crate::{ColorMetric, Image, Palette, Rgb};

/// JetBrains Mono Regular (SIL Open Font License 1.1, see `assets/OFL-JetBrainsMono.txt`).
pub const MONO_FONT: &[u8] = include_bytes!("../assets/JetBrainsMono_400Regular.ttf");
/// UnifrakturMaguntia, a blackletter face (SIL Open Font License 1.1, see
/// `assets/OFL-UnifrakturMaguntia.txt`).
pub const GOTHIC_FONT: &[u8] = include_bytes!("../assets/UnifrakturMaguntia-Book.ttf");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Charset {
    #[default]
    Standard,
    Detailed,
    Blocks,
    Binary,
    Dots,
    Letters,
    /// Unicode symbols (dots, circles, stars…).
    Symbols,
    /// Squares, diamonds, triangles, circles.
    Geometric,
    /// Box-drawing lines.
    Lines,
    /// Braille: each cell is 2×4 dots set from the image.
    Braille,
    /// Arrows that point towards the light.
    Arrows,
    /// Letters for a medieval look (pair it with the Gothic font).
    Medieval,
    /// The phrase in [`AsciiSettings::custom`] written over the lit cells.
    Text,
    /// The user's own characters ([`AsciiSettings::custom`]), least to most ink.
    Custom,
}

impl Charset {
    pub const ALL: [Charset; 14] = [
        Charset::Standard,
        Charset::Detailed,
        Charset::Blocks,
        Charset::Binary,
        Charset::Dots,
        Charset::Letters,
        Charset::Symbols,
        Charset::Geometric,
        Charset::Lines,
        Charset::Braille,
        Charset::Arrows,
        Charset::Medieval,
        Charset::Text,
        Charset::Custom,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Charset::Standard => "Standard",
            Charset::Detailed => "Detailed",
            Charset::Blocks => "Blocks",
            Charset::Binary => "Binary",
            Charset::Dots => "Dots",
            Charset::Letters => "Letters",
            Charset::Symbols => "Symbols",
            Charset::Geometric => "Geometric",
            Charset::Lines => "Lines",
            Charset::Braille => "Braille",
            Charset::Arrows => "Arrows",
            Charset::Medieval => "Medieval",
            Charset::Text => "Text",
            Charset::Custom => "Custom",
        }
    }
    /// Characters from least to most ink (sets with their own logic list what they use).
    pub fn chars(self) -> &'static str {
        match self {
            Charset::Standard => " .:-=+*#%@",
            Charset::Detailed => {
                " .'`^\",:;Il!i><~+_-?][}{1)(|\\/tfjrxnuvczXYUJCLQ0OZmwqpdbkhao*#MW&8%B@$"
            }
            Charset::Blocks => " ░▒▓█",
            Charset::Binary => " 01",
            Charset::Dots => " ·•●",
            Charset::Letters => " ilcoeaxkdbmwBMW",
            Charset::Symbols => " ·∙∘∗∷≈≡◌○◎●",
            Charset::Geometric => " ▫▪◇□◆△▲○■●",
            Charset::Lines => " ╌─┄┼╪╬╳▚▞",
            Charset::Braille => "⠀⠁⠃⠇⠏⠟⠿⡿⣿",
            Charset::Arrows => "→↗↑↖←↙↓↘",
            Charset::Medieval => " .'·:;ijlſftrxnuzvcaeoskhdbpqgwmæœAMWB",
            Charset::Text | Charset::Custom => "",
        }
    }
    /// True for sets whose text is the user's string.
    pub fn uses_custom(self) -> bool {
        matches!(self, Charset::Text | Charset::Custom)
    }
}

/// How cell brightness picks a character.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Distribution {
    /// Characters spread evenly over the brightness range, in charset order.
    Linear,
    /// Each cell gets the character whose rendered ink (with the current foreground and
    /// background) is closest to the cell's brightness.
    #[default]
    BrightnessMatched,
}

impl Distribution {
    pub const ALL: [Distribution; 2] = [Distribution::Linear, Distribution::BrightnessMatched];
    pub fn label(self) -> &'static str {
        match self {
            Distribution::Linear => "Linear",
            Distribution::BrightnessMatched => "Brightness matched",
        }
    }
}

/// Colour of the characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum GlyphColor {
    /// One colour: [`AsciiSettings::foreground`], or the lightest palette colour.
    #[default]
    Mono,
    /// Each character takes the nearest palette colour of its cell.
    Palette,
    /// Each character takes the cell's own average colour.
    Source,
}

impl GlyphColor {
    pub const ALL: [GlyphColor; 3] = [GlyphColor::Mono, GlyphColor::Palette, GlyphColor::Source];
    pub fn label(self) -> &'static str {
        match self {
            GlyphColor::Mono => "Mono",
            GlyphColor::Palette => "Palette",
            GlyphColor::Source => "Source",
        }
    }
}

/// Typeface used to draw the characters.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum AsciiFont {
    /// Bundled JetBrains Mono.
    #[default]
    Mono,
    /// Bundled blackletter (UnifrakturMaguntia).
    Gothic,
    /// A TTF/OTF file. Characters it lacks fall back to the mono font.
    File(String),
}

impl AsciiFont {
    fn load(&self) -> FontArc {
        static BUNDLED: OnceLock<(FontArc, FontArc)> = OnceLock::new();
        static FILES: OnceLock<Mutex<HashMap<String, Option<FontArc>>>> = OnceLock::new();
        let (mono, gothic) = BUNDLED.get_or_init(|| {
            (
                FontArc::try_from_slice(MONO_FONT).expect("bundled font is valid"),
                FontArc::try_from_slice(GOTHIC_FONT).expect("bundled font is valid"),
            )
        });
        match self {
            AsciiFont::Mono => mono.clone(),
            AsciiFont::Gothic => gothic.clone(),
            AsciiFont::File(path) => {
                let mut cache = FILES
                    .get_or_init(Default::default)
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                cache
                    .entry(path.clone())
                    .or_insert_with(|| {
                        let font = std::fs::read(path)
                            .ok()
                            .and_then(|b| FontArc::try_from_vec(b).ok());
                        if font.is_none() {
                            log::warn!("font {path} could not be loaded, using the mono font");
                        }
                        font
                    })
                    .clone()
                    .unwrap_or_else(|| mono.clone())
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct AsciiSettings {
    pub charset: Charset,
    /// Characters for [`Charset::Custom`] (least to most ink), or the phrase for
    /// [`Charset::Text`].
    pub custom: String,
    /// Cell width in pixels.
    pub cell: u32,
    /// Cell height ÷ width (2 suits most monospace fonts; 1 gives square cells).
    pub aspect: f32,
    pub distribution: Distribution,
    pub color: GlyphColor,
    pub font: AsciiFont,
    /// Character colour for [`GlyphColor::Mono`] as `#rrggbb`; empty = from the palette.
    pub foreground: String,
    /// Background colour as `#rrggbb`; empty = from the palette.
    pub background: String,
    /// Dark characters on a light background instead of light on dark.
    pub invert: bool,
    /// Contrast boost before picking characters, 0 = none.
    pub contrast: f32,
    /// Cells darker than this stay blank in text, arrow and braille modes (0..1).
    pub threshold: f32,
    /// Shifts the characters along the set (the phrase in text mode). Animate it to make
    /// the characters cycle or the text scroll.
    pub offset: f32,
    /// Share of cells (0..1) that show a random character, for a flickering look.
    /// Change [`seed`](Self::seed) over time (timeline "new seeds") to animate it.
    pub flicker: f32,
    pub seed: u32,
}

impl Default for AsciiSettings {
    fn default() -> Self {
        Self {
            charset: Charset::Standard,
            custom: " .oO@".into(),
            cell: 8,
            aspect: 2.0,
            distribution: Distribution::BrightnessMatched,
            color: GlyphColor::Mono,
            font: AsciiFont::Mono,
            foreground: String::new(),
            background: String::new(),
            invert: false,
            contrast: 0.0,
            threshold: 0.15,
            offset: 0.0,
            flicker: 0.0,
            seed: 1,
        }
    }
}

impl AsciiSettings {
    fn chars(&self) -> Vec<char> {
        let s = match self.charset {
            Charset::Custom | Charset::Text => self.custom.as_str(),
            c => c.chars(),
        };
        let mut v: Vec<char> = s.chars().filter(|c| !c.is_control()).collect();
        if v.is_empty() {
            v = vec![' ', '#'];
        }
        v
    }

    /// Cell size in pixels.
    pub fn cell_size(&self) -> (u32, u32) {
        let w = self.cell.max(2);
        (
            w,
            ((w as f32 * self.aspect.clamp(0.5, 4.0)).round() as u32).max(2),
        )
    }
}

/// A grid of characters with one colour each.
#[derive(Debug, Clone, PartialEq)]
pub struct AsciiArt {
    pub cols: u32,
    pub rows: u32,
    pub cell_w: u32,
    pub cell_h: u32,
    pub chars: Vec<char>,
    pub colors: Vec<Rgb>,
    pub background: Rgb,
    pub font: AsciiFont,
}

impl AsciiArt {
    /// Plain text, one line per row (trailing spaces kept so columns stay aligned).
    pub fn to_text(&self) -> String {
        let mut s = String::with_capacity(self.chars.len() + self.rows as usize);
        for row in self.chars.chunks(self.cols as usize) {
            s.extend(row);
            s.push('\n');
        }
        s
    }

    /// Render to an image of `width × height` (the grid is drawn from the top-left).
    pub fn render(&self, width: u32, height: u32) -> Image {
        let bg = self.background;
        let mut out = Image::new(width, height, [bg.0, bg.1, bg.2, 255]);
        let atlas = GlyphAtlas::new(&self.font, self.cell_w, self.cell_h);
        let mut masks: HashMap<char, Vec<f32>> = Default::default();
        for (i, (&ch, &fg)) in self.chars.iter().zip(&self.colors).enumerate() {
            if ch == ' ' || ch == '\u{2800}' {
                continue;
            }
            let (cx, cy) = (
                (i as u32 % self.cols) * self.cell_w,
                (i as u32 / self.cols) * self.cell_h,
            );
            let mask = masks.entry(ch).or_insert_with(|| atlas.mask(ch));
            for y in 0..self.cell_h {
                for x in 0..self.cell_w {
                    let (px, py) = (cx + x, cy + y);
                    if px >= width || py >= height {
                        continue;
                    }
                    let a = mask[(y * self.cell_w + x) as usize];
                    if a > 0.0 {
                        let mix =
                            |f: u8, b: u8| (b as f32 + (f as f32 - b as f32) * a).round() as u8;
                        out.set(
                            px,
                            py,
                            [mix(fg.0, bg.0), mix(fg.1, bg.1), mix(fg.2, bg.2), 255],
                        );
                    }
                }
            }
        }
        out
    }
}

/// Glyph coverage masks for one font and cell size.
struct GlyphAtlas {
    font: FontArc,
    fallback: FontArc,
    w: u32,
    h: u32,
}

impl GlyphAtlas {
    fn new(font: &AsciiFont, w: u32, h: u32) -> Self {
        Self {
            font: font.load(),
            fallback: AsciiFont::Mono.load(),
            w,
            h,
        }
    }

    /// Font size that fits one advance of `font` in the cell width and a line in its height.
    fn scale_for(&self, font: &FontArc) -> PxScale {
        let unit = font.as_scaled(PxScale::from(100.0));
        let adv = unit.h_advance(font.glyph_id('M')).max(1.0);
        let line = (unit.ascent() - unit.descent()).max(1.0);
        PxScale::from((self.w as f32 * 100.0 / adv).min(self.h as f32 * 100.0 / line))
    }

    /// Coverage 0..=1 for each pixel of the cell.
    fn mask(&self, ch: char) -> Vec<f32> {
        let mut m = vec![0.0f32; (self.w * self.h) as usize];
        // Full block: fill exactly, so solid areas have no seams.
        if ch == '█' {
            m.fill(1.0);
            return m;
        }
        // Braille is drawn as dots, so it works with every font.
        if let Some(bits) = braille_bits(ch) {
            self.braille(&mut m, bits);
            return m;
        }
        let font = if self.font.glyph_id(ch).0 != 0 {
            &self.font
        } else {
            &self.fallback
        };
        let scale = self.scale_for(font);
        let scaled = font.as_scaled(scale);
        let line = scaled.ascent() - scaled.descent();
        let baseline = (self.h as f32 - line) * 0.5 + scaled.ascent();
        let x0 = (self.w as f32 - scaled.h_advance(font.glyph_id(ch))) * 0.5;
        let glyph = font
            .glyph_id(ch)
            .with_scale_and_position(scale, ab_glyph::point(x0, baseline));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let b = outlined.px_bounds();
            outlined.draw(|gx, gy, c| {
                let x = b.min.x as i32 + gx as i32;
                let y = b.min.y as i32 + gy as i32;
                if x >= 0 && y >= 0 && (x as u32) < self.w && (y as u32) < self.h {
                    let i = (y as u32 * self.w + x as u32) as usize;
                    m[i] = (m[i] + c).min(1.0);
                }
            });
        }
        m
    }

    fn braille(&self, m: &mut [f32], bits: u8) {
        let (w, h) = (self.w as f32, self.h as f32);
        let r = (w / 2.0).min(h / 4.0) * 0.36;
        for (bit, (dx, dy)) in BRAILLE_DOTS.iter().enumerate() {
            if bits & (1 << bit) == 0 {
                continue;
            }
            let (cx, cy) = ((*dx as f32 + 0.5) * w / 2.0, (*dy as f32 + 0.5) * h / 4.0);
            for y in 0..self.h {
                for x in 0..self.w {
                    let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                    let a = (r + 0.5 - d).clamp(0.0, 1.0);
                    let i = (y * self.w + x) as usize;
                    m[i] = m[i].max(a);
                }
            }
        }
    }

    fn coverage(&self, ch: char) -> f32 {
        let m = self.mask(ch);
        m.iter().sum::<f32>() / m.len() as f32
    }
}

/// Position (column, row) of each braille dot, in Unicode bit order.
const BRAILLE_DOTS: [(u8, u8); 8] = [
    (0, 0),
    (0, 1),
    (0, 2),
    (1, 0),
    (1, 1),
    (1, 2),
    (0, 3),
    (1, 3),
];

fn braille_bits(ch: char) -> Option<u8> {
    let c = ch as u32;
    (0x2800..=0x28FF).contains(&c).then(|| (c - 0x2800) as u8)
}

/// Bayer 2×4 thresholds for the braille dots, in the same order as [`BRAILLE_DOTS`].
const BRAILLE_ORDER: [f32; 8] = [0.0, 4.0, 2.0, 6.0, 3.0, 7.0, 1.0, 5.0];

fn hash(x: u32, y: u32, seed: u32) -> u32 {
    let mut h =
        x.wrapping_mul(0x8DA6_B343) ^ y.wrapping_mul(0xD816_3841) ^ seed.wrapping_mul(0xCB1A_B31F);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5BD1_E995);
    h ^ (h >> 15)
}

/// Convert `input` to ASCII art.
pub fn convert(
    input: &Image,
    settings: &AsciiSettings,
    palette: &Palette,
    metric: ColorMetric,
) -> AsciiArt {
    let (cell_w, cell_h) = settings.cell_size();
    let cols = input.width().div_ceil(cell_w).max(1);
    let rows = input.height().div_ceil(cell_h).max(1);

    // Foreground and background: chosen colours, otherwise from the palette.
    let dark = palette.darkest().unwrap_or(Rgb(0, 0, 0));
    let light = palette
        .colors
        .iter()
        .copied()
        .max_by(|a, b| a.luma().total_cmp(&b.luma()))
        .unwrap_or(Rgb(255, 255, 255));
    let (mut fg, mut bg) = if settings.invert {
        (dark, light)
    } else {
        (light, dark)
    };
    if let Some(c) = Rgb::from_hex(&settings.foreground) {
        fg = c;
    }
    if let Some(c) = Rgb::from_hex(&settings.background) {
        bg = c;
    }
    let ink_is_light = fg.luma() >= bg.luma();

    // Average colour and wanted ink of every cell.
    let contrast = 1.0 + settings.contrast.max(-0.9);
    let level = |l: f32| {
        let l = ((l / 255.0 - 0.5) * contrast + 0.5).clamp(0.0, 1.0);
        if ink_is_light {
            l
        } else {
            1.0 - l
        }
    };
    let n_cells = (cols * rows) as usize;
    let mut avg = Vec::with_capacity(n_cells);
    let mut want = Vec::with_capacity(n_cells);
    for r in 0..rows {
        for c in 0..cols {
            let (mut sr, mut sg, mut sb, mut n) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for y in r * cell_h..((r + 1) * cell_h).min(input.height()) {
                for x in c * cell_w..((c + 1) * cell_w).min(input.width()) {
                    let p = input.get(x, y);
                    sr += p[0] as f32;
                    sg += p[1] as f32;
                    sb += p[2] as f32;
                    n += 1.0;
                }
            }
            let n = n.max(1.0);
            let (ar, ag, ab) = (sr / n, sg / n, sb / n);
            avg.push((ar, ag, ab));
            want.push(level(luma(ar, ag, ab)));
        }
    }

    let chars = settings.chars();
    let atlas = GlyphAtlas::new(&settings.font, cell_w, cell_h);
    let threshold = settings.threshold.clamp(0.0, 1.0);
    let offset = settings.offset;
    let mut out_chars = Vec::with_capacity(n_cells);

    match settings.charset {
        Charset::Braille => {
            // Each of the 2×4 dots looks at its own part of the cell.
            for r in 0..rows {
                for c in 0..cols {
                    let mut bits = 0u8;
                    for (bit, (dx, dy)) in BRAILLE_DOTS.iter().enumerate() {
                        let x0 = c * cell_w + *dx as u32 * cell_w / 2;
                        let y0 = r * cell_h + *dy as u32 * cell_h / 4;
                        let (mut s, mut n) = (0.0f32, 0.0f32);
                        for y in y0..(y0 + (cell_h / 4).max(1)).min(input.height()) {
                            for x in x0..(x0 + (cell_w / 2).max(1)).min(input.width()) {
                                let p = input.get(x, y);
                                s += luma(p[0] as f32, p[1] as f32, p[2] as f32);
                                n += 1.0;
                            }
                        }
                        let v = level(s / n.max(1.0));
                        let t = (BRAILLE_ORDER[bit] + 0.5) / 8.0;
                        if v > t.max(threshold * 0.5) {
                            bits |= 1 << bit;
                        }
                    }
                    out_chars.push(char::from_u32(0x2800 + bits as u32).unwrap_or(' '));
                }
            }
        }
        Charset::Arrows => {
            // Point each arrow up the brightness slope; flat lit areas get a dot.
            let at = |c: i64, r: i64| {
                let c = c.clamp(0, cols as i64 - 1) as u32;
                let r = r.clamp(0, rows as i64 - 1) as u32;
                want[(r * cols + c) as usize]
            };
            let arrows: Vec<char> = Charset::Arrows.chars().chars().collect();
            let turn = (offset.rem_euclid(8.0)).round() as usize;
            for r in 0..rows as i64 {
                for c in 0..cols as i64 {
                    let w = at(c, r);
                    if w < threshold {
                        out_chars.push(' ');
                        continue;
                    }
                    let gx = at(c + 1, r) - at(c - 1, r);
                    let gy = at(c, r + 1) - at(c, r - 1);
                    if gx.abs() + gy.abs() < 0.04 {
                        out_chars.push('·');
                        continue;
                    }
                    let a = (-gy).atan2(gx).rem_euclid(std::f32::consts::TAU);
                    let k = ((a / (std::f32::consts::TAU / 8.0)).round() as usize + turn) % 8;
                    out_chars.push(arrows[k]);
                }
            }
        }
        Charset::Text => {
            // The phrase, in reading order, over the lit cells.
            let phrase: Vec<char> = chars.iter().copied().filter(|c| *c != '\n').collect();
            let len = phrase.len().max(1) as i64;
            let mut k = offset.round() as i64;
            for &w in &want {
                if w < threshold {
                    out_chars.push(' ');
                } else {
                    out_chars.push(phrase[k.rem_euclid(len) as usize]);
                    k += 1;
                }
            }
        }
        _ => {
            // Characters ordered by ink, and the brightness each one shows on screen.
            let ramp: Vec<(char, f32)> = match settings.distribution {
                Distribution::Linear => {
                    let n = chars.len().max(2) as f32 - 1.0;
                    chars
                        .iter()
                        .enumerate()
                        .map(|(i, &c)| (c, i as f32 / n))
                        .collect()
                }
                Distribution::BrightnessMatched => {
                    let mut v: Vec<(char, f32)> =
                        chars.iter().map(|&c| (c, atlas.coverage(c))).collect();
                    v.sort_by(|a, b| a.1.total_cmp(&b.1));
                    v.dedup_by(|a, b| a.0 == b.0);
                    let max = v.last().map(|x| x.1).unwrap_or(1.0).max(1e-3);
                    v.into_iter().map(|(c, k)| (c, k / max)).collect()
                }
            };
            // Offset cycles the inked characters; blanks stay blank.
            let inked = ramp.len().saturating_sub(1).max(1) as i64;
            let shift = offset.round() as i64;
            for &w in &want {
                let i = ramp
                    .iter()
                    .enumerate()
                    .min_by(|a, b| (a.1 .1 - w).abs().total_cmp(&(b.1 .1 - w).abs()))
                    .map(|x| x.0)
                    .unwrap_or(0);
                let i = if i == 0 || shift == 0 || ramp.len() < 2 {
                    i
                } else {
                    1 + ((i as i64 - 1 + shift).rem_euclid(inked)) as usize
                };
                out_chars.push(ramp.get(i).map(|x| x.0).unwrap_or(' '));
            }
        }
    }

    // Flicker: some inked cells show a random character of the set.
    if settings.flicker > 0.0 {
        let pool: Vec<char> = match settings.charset {
            Charset::Braille => (1..=255u32)
                .filter_map(|b| char::from_u32(0x2800 + b))
                .collect(),
            Charset::Arrows => Charset::Arrows.chars().chars().collect(),
            _ => chars
                .iter()
                .copied()
                .filter(|c| !c.is_whitespace())
                .collect(),
        };
        if !pool.is_empty() {
            let p = (settings.flicker.clamp(0.0, 1.0) * u32::MAX as f32) as u32;
            for (i, ch) in out_chars.iter_mut().enumerate() {
                if *ch == ' ' || *ch == '\u{2800}' {
                    continue;
                }
                let (x, y) = (i as u32 % cols, i as u32 / cols);
                if hash(x, y, settings.seed) < p {
                    *ch = pool[hash(y, x, settings.seed ^ 0x9E37) as usize % pool.len()];
                }
            }
        }
    }

    let matcher = Matcher::new(&palette.colors, metric);
    let bg_idx = palette
        .colors
        .iter()
        .position(|&c| c == bg)
        .unwrap_or(usize::MAX);
    let colors = avg
        .iter()
        .map(|&(ar, ag, ab)| match settings.color {
            GlyphColor::Mono => fg,
            GlyphColor::Palette if bg_idx == usize::MAX => {
                palette.colors[matcher.nearest(ar, ag, ab)]
            }
            GlyphColor::Palette => palette.colors[matcher.nearest_excluding(ar, ag, ab, bg_idx)],
            GlyphColor::Source => Rgb(ar as u8, ag as u8, ab as u8),
        })
        .collect();
    AsciiArt {
        cols,
        rows,
        cell_w,
        cell_h,
        chars: out_chars,
        colors,
        background: bg,
        font: settings.font.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn halves() -> Image {
        let mut img = Image::new(160, 32, [0, 0, 0, 255]);
        for y in 0..32 {
            for x in 80..160 {
                img.set(x, y, [255, 255, 255, 255]);
            }
        }
        img
    }

    fn bw(s: &AsciiSettings, img: &Image) -> AsciiArt {
        convert(img, s, &Palette::black_white(), ColorMetric::Redmean)
    }

    #[test]
    fn brightness_maps_to_ink() {
        let art = bw(&AsciiSettings::default(), &halves());
        assert_eq!((art.cols, art.rows), (20, 2));
        let text = art.to_text();
        let first = text.lines().next().unwrap();
        // Light on dark: black cells are blank, white cells get the densest glyph.
        assert!(first.starts_with("          "), "{first:?}");
        assert!(first.ends_with('@'), "{first:?}");
        let out = art.render(160, 32);
        let lit = |x0: u32| {
            (0..32)
                .flat_map(|y| (x0..x0 + 80).map(move |x| (x, y)))
                .filter(|&(x, y)| out.get(x, y)[0] > 128)
                .count()
        };
        assert_eq!(lit(0), 0);
        assert!(lit(80) > 400);
    }

    #[test]
    fn every_charset_and_font_renders() {
        let img = Image::new(64, 64, [120, 90, 60, 255]);
        for font in [
            AsciiFont::Mono,
            AsciiFont::Gothic,
            AsciiFont::File("/nope.ttf".into()),
        ] {
            for charset in Charset::ALL {
                let s = AsciiSettings {
                    charset,
                    font: font.clone(),
                    flicker: 0.3,
                    ..Default::default()
                };
                let art = convert(&img, &s, &Palette::greyscale(4), ColorMetric::Redmean);
                assert_eq!(art.chars.len(), (art.cols * art.rows) as usize);
                let _ = art.render(64, 64);
            }
        }
    }

    #[test]
    fn braille_follows_the_image() {
        let s = AsciiSettings {
            charset: Charset::Braille,
            ..Default::default()
        };
        let art = bw(&s, &halves());
        let first: Vec<char> = art.to_text().lines().next().unwrap().chars().collect();
        assert_eq!(first[0], '\u{2800}');
        assert_eq!(first[19], '⣿');
        let out = art.render(160, 32);
        assert!(out.pixels()[..80].iter().all(|p| p[0] == 0));
        assert!(out.pixels().iter().any(|p| p[0] > 200));
    }

    #[test]
    fn arrows_point_to_the_light() {
        let mut img = Image::new(160, 32, [0, 0, 0, 255]);
        for y in 0..32 {
            for x in 0..160 {
                let v = (x * 255 / 159) as u8;
                img.set(x, y, [v, v, v, 255]);
            }
        }
        let s = AsciiSettings {
            charset: Charset::Arrows,
            ..Default::default()
        };
        let art = bw(&s, &img);
        let row: String = art.to_text().lines().next().unwrap().into();
        assert!(row.starts_with(' '), "{row:?}");
        assert!(row.trim_start().chars().all(|c| c == '→'), "{row:?}");
    }

    #[test]
    fn text_writes_the_phrase_on_lit_cells() {
        let s = AsciiSettings {
            charset: Charset::Text,
            custom: "ABC".into(),
            ..Default::default()
        };
        let art = bw(&s, &halves());
        let first = art.to_text().lines().next().unwrap().to_string();
        assert_eq!(first, format!("{}ABCABCABCA", " ".repeat(10)));
        let shifted = bw(&AsciiSettings { offset: 1.0, ..s }, &halves());
        assert!(shifted
            .to_text()
            .starts_with(&format!("{}BCA", " ".repeat(10))));
    }

    #[test]
    fn colours_and_aspect() {
        let s = AsciiSettings {
            foreground: "#7bff00".into(),
            background: "#101010".into(),
            aspect: 1.0,
            ..Default::default()
        };
        let art = bw(&s, &halves());
        assert_eq!((art.cell_w, art.cell_h), (8, 8));
        assert_eq!(art.background, Rgb(16, 16, 16));
        assert!(art.colors.iter().all(|&c| c == Rgb(0x7b, 0xff, 0)));
    }

    #[test]
    fn offset_and_flicker_change_characters() {
        let mut img = Image::new(160, 32, [0, 0, 0, 255]);
        for y in 0..32 {
            for x in 0..160 {
                let v = (x * 255 / 159) as u8;
                img.set(x, y, [v, v, v, 255]);
            }
        }
        let base = bw(&AsciiSettings::default(), &img);
        let off = bw(
            &AsciiSettings {
                offset: 2.0,
                ..Default::default()
            },
            &img,
        );
        assert_ne!(base.chars, off.chars);
        let blanks = |a: &AsciiArt| a.chars.iter().filter(|c| **c == ' ').count();
        assert_eq!(blanks(&base), blanks(&off));
        let f1 = bw(
            &AsciiSettings {
                flicker: 0.5,
                seed: 1,
                ..Default::default()
            },
            &img,
        );
        let f2 = bw(
            &AsciiSettings {
                flicker: 0.5,
                seed: 2,
                ..Default::default()
            },
            &img,
        );
        assert_ne!(f1.chars, f2.chars);
    }
}
