//! Colours and palettes.
//!
//! ## Palette JSON
//! Palettes are written in this layout, which is also the layout used by the palette
//! packs that users download for the reference app, so files can be exchanged both ways:
//!
//! ```json
//! { "category": "Mine", "name": "Dusk", "color_count": 2,
//!   "colors": [ { "r": 10, "g": 10, "b": 12, "percentage": 50.0 },
//!               { "r": 255, "g": 122, "b": 26, "percentage": 50.0 } ] }
//! ```
//!
//! When reading, colours may also be `"#rrggbb"` strings or `[r, g, b]` arrays, and the
//! whole file may be a bare array of colours.

use crate::color::luma;
use crate::Image;

/// An sRGB colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// Parse `#rrggbb` or `rrggbb`.
    pub fn from_hex(s: &str) -> Option<Rgb> {
        let s = s.trim().trim_start_matches('#');
        if s.len() != 6 || !s.is_ascii() {
            return None;
        }
        let c = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).ok();
        Some(Rgb(c(0)?, c(2)?, c(4)?))
    }

    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }

    pub fn luma(self) -> f32 {
        luma(self.0 as f32, self.1 as f32, self.2 as f32)
    }
}

/// A named list of colours that the dither output is restricted to.
#[derive(Debug, Clone, PartialEq)]
pub struct Palette {
    pub name: String,
    /// Grouping in the palette library (e.g. the pack a palette came from).
    pub category: Option<String>,
    pub colors: Vec<Rgb>,
    /// Optional share of each colour in percent (same length as `colors`), as produced
    /// by [`Palette::extract`]. Informational only.
    pub shares: Option<Vec<f32>>,
}

impl Default for Palette {
    fn default() -> Self {
        Self::black_white()
    }
}

impl Palette {
    pub fn new(name: impl Into<String>, colors: Vec<Rgb>) -> Self {
        Self {
            name: name.into(),
            category: None,
            colors,
            shares: None,
        }
    }

    pub fn with_category(mut self, category: impl Into<String>) -> Self {
        self.category = Some(category.into());
        self
    }

    pub fn black_white() -> Self {
        Self::new("Black & White", vec![Rgb(0, 0, 0), Rgb(255, 255, 255)]).with_category("Built-in")
    }

    /// `n` evenly spaced greys from black to white (`n >= 2`).
    pub fn greyscale(n: usize) -> Self {
        let n = n.max(2);
        let colors = (0..n)
            .map(|i| {
                let v = ((i * 255 + (n - 1) / 2) / (n - 1)) as u8;
                Rgb(v, v, v)
            })
            .collect();
        Self::new(format!("{n} greys"), colors).with_category("Built-in")
    }

    /// The palettes shipped with the app. All are original or generic; third-party
    /// palettes are imported by the user, never bundled.
    pub fn builtins() -> Vec<Palette> {
        let hex = |name: &str, list: &[&str]| {
            Palette::new(
                name,
                list.iter().map(|h| Rgb::from_hex(h).unwrap()).collect(),
            )
            .with_category("Built-in")
        };
        vec![
            Self::black_white(),
            Self::greyscale(4),
            Self::greyscale(8),
            hex(
                "Handheld green",
                &["#0f380f", "#306230", "#8bac0f", "#9bbc0f"],
            ),
            hex("CGA 1", &["#000000", "#55ffff", "#ff55ff", "#ffffff"]),
            hex("Amber", &["#000000", "#ffb000"]),
            hex("Blueprint", &["#0b2a5b", "#e8f1ff"]),
            hex(
                "Sunset",
                &[
                    "#1a1423", "#3d1e6d", "#8e3b9e", "#e05d74", "#f7a072", "#fde2a8",
                ],
            ),
            hex(
                "RGB primaries",
                &["#000000", "#ff0000", "#00ff00", "#0000ff", "#ffffff"],
            ),
            hex(
                "CMYK",
                &["#ffffff", "#00aeef", "#ec008c", "#fff200", "#000000"],
            ),
        ]
    }

    /// The darkest colour (lowest luma), e.g. the "ink" for single-colour vector export.
    pub fn darkest(&self) -> Option<Rgb> {
        self.colors
            .iter()
            .copied()
            .min_by(|a, b| a.luma().total_cmp(&b.luma()))
    }

    /// The lightest colour (highest luma).
    pub fn lightest(&self) -> Option<Rgb> {
        self.colors
            .iter()
            .copied()
            .max_by(|a, b| a.luma().total_cmp(&b.luma()))
    }

    /// Darkest and lightest colours ("ink" and "paper"), black and white if empty.
    pub fn ink_and_paper(&self) -> (Rgb, Rgb) {
        (
            self.darkest().unwrap_or(Rgb(0, 0, 0)),
            self.lightest().unwrap_or(Rgb(255, 255, 255)),
        )
    }

    /// Build a palette of up to `n` colours that represents `img`, using median cut.
    /// Colours are sorted from dark to light and carry their pixel share in `shares`.
    /// Fully transparent pixels are ignored; an image with none left gives black and white.
    pub fn extract(img: &Image, n: usize) -> Palette {
        let n = n.clamp(1, 256);
        // Sample at most ~200k pixels so this stays fast on large images.
        let step = (img.pixels().len() / 200_000).max(1);
        let pixels: Vec<[u8; 3]> = img
            .pixels()
            .iter()
            .step_by(step)
            .filter(|p| p[3] > 0)
            .map(|p| [p[0], p[1], p[2]])
            .collect();
        if pixels.is_empty() {
            return Palette::black_white();
        }
        let total = pixels.len().max(1) as f32;
        let mut boxes: Vec<Vec<[u8; 3]>> = vec![pixels];
        while boxes.len() < n {
            // Split the box with the widest channel range (weighted by population).
            let Some((idx, ch)) = boxes
                .iter()
                .enumerate()
                .filter(|(_, b)| b.len() > 1)
                .map(|(i, b)| {
                    let (ch, range) = widest_channel(b);
                    (i, ch, range as usize * b.len())
                })
                .filter(|&(_, _, score)| score > 0)
                .max_by_key(|&(_, _, score)| score)
                .map(|(i, ch, _)| (i, ch))
            else {
                break;
            };
            let mut b = boxes.swap_remove(idx);
            b.sort_unstable_by_key(|p| p[ch]);
            // Split at the value boundary closest to the median, so a box never ends
            // up holding two copies of one colour.
            let mid = b.len() / 2;
            let boundary = (0..b.len())
                .flat_map(|d| [mid + d, mid.wrapping_sub(d)])
                .find(|&i| i > 0 && i < b.len() && b[i - 1][ch] != b[i][ch])
                .unwrap_or(mid);
            let upper = b.split_off(boundary);
            boxes.push(b);
            boxes.push(upper);
        }
        let mut entries: Vec<(Rgb, f32)> = boxes
            .iter()
            .filter(|b| !b.is_empty())
            .map(|b| {
                let mut acc = [0u64; 3];
                for p in b {
                    for c in 0..3 {
                        acc[c] += p[c] as u64;
                    }
                }
                let len = b.len() as u64;
                let avg = acc.map(|v| ((v + len / 2) / len) as u8);
                (Rgb(avg[0], avg[1], avg[2]), b.len() as f32 * 100.0 / total)
            })
            .collect();
        entries.sort_by(|a, b| a.0.luma().total_cmp(&b.0.luma()));
        let mut p = Palette::new(
            format!("Extracted ({})", entries.len()),
            entries.iter().map(|e| e.0).collect(),
        );
        p.shares = Some(entries.iter().map(|e| e.1).collect());
        p.with_category("Extracted")
    }

    #[cfg(feature = "serde")]
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("palette is always serialisable")
    }

    /// Parse a palette from JSON (see the module docs for accepted layouts).
    #[cfg(feature = "serde")]
    pub fn from_json(s: &str) -> Result<Palette, serde_json::Error> {
        serde_json::from_str(s)
    }
}

fn widest_channel(pixels: &[[u8; 3]]) -> (usize, u8) {
    let mut lo = [255u8; 3];
    let mut hi = [0u8; 3];
    for p in pixels {
        for c in 0..3 {
            lo[c] = lo[c].min(p[c]);
            hi[c] = hi[c].max(p[c]);
        }
    }
    (0..3)
        .map(|c| (c, hi[c] - lo[c]))
        .max_by_key(|&(_, r)| r)
        .unwrap()
}

#[cfg(feature = "serde")]
mod serde_impl {
    use super::{Palette, Rgb};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Serialize)]
    struct ColorOut {
        r: u8,
        g: u8,
        b: u8,
        percentage: f32,
    }

    #[derive(Serialize)]
    struct PaletteOut<'a> {
        category: &'a str,
        name: &'a str,
        color_count: usize,
        colors: Vec<ColorOut>,
    }

    impl Serialize for Palette {
        fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            let n = self.colors.len();
            let colors = self
                .colors
                .iter()
                .enumerate()
                .map(|(i, c)| ColorOut {
                    r: c.0,
                    g: c.1,
                    b: c.2,
                    percentage: self
                        .shares
                        .as_ref()
                        .and_then(|v| v.get(i).copied())
                        .unwrap_or(100.0 / n.max(1) as f32),
                })
                .collect();
            PaletteOut {
                category: self.category.as_deref().unwrap_or("Custom"),
                name: &self.name,
                color_count: n,
                colors,
            }
            .serialize(s)
        }
    }

    #[derive(Deserialize)]
    #[serde(untagged)]
    enum ColorIn {
        Obj {
            r: u8,
            g: u8,
            b: u8,
            #[serde(default)]
            percentage: Option<f32>,
        },
        Hex(String),
        Arr([u8; 3]),
    }

    #[derive(Deserialize)]
    #[serde(untagged)]
    enum PaletteIn {
        Full {
            #[serde(default)]
            name: Option<String>,
            #[serde(default)]
            category: Option<String>,
            colors: Vec<ColorIn>,
        },
        Bare(Vec<ColorIn>),
    }

    impl<'de> Deserialize<'de> for Palette {
        fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            let (name, category, list) = match PaletteIn::deserialize(d)? {
                PaletteIn::Full {
                    name,
                    category,
                    colors,
                } => (name, category, colors),
                PaletteIn::Bare(colors) => (None, None, colors),
            };
            let mut colors = Vec::with_capacity(list.len());
            let mut shares = Vec::with_capacity(list.len());
            for c in list {
                match c {
                    ColorIn::Obj {
                        r,
                        g,
                        b,
                        percentage,
                    } => {
                        colors.push(Rgb(r, g, b));
                        shares.push(percentage);
                    }
                    ColorIn::Hex(h) => {
                        let c = Rgb::from_hex(&h).ok_or_else(|| {
                            serde::de::Error::custom(format!("invalid colour {h:?}"))
                        })?;
                        colors.push(c);
                        shares.push(None);
                    }
                    ColorIn::Arr([r, g, b]) => {
                        colors.push(Rgb(r, g, b));
                        shares.push(None);
                    }
                }
            }
            if colors.is_empty() {
                return Err(serde::de::Error::custom("palette has no colours"));
            }
            let shares = shares.into_iter().collect::<Option<Vec<f32>>>();
            Ok(Palette {
                name: name.unwrap_or_else(|| "Imported".into()),
                category,
                colors,
                shares,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_roundtrip() {
        let c = Rgb::from_hex("#1A2b3C").unwrap();
        assert_eq!(c, Rgb(0x1a, 0x2b, 0x3c));
        assert_eq!(c.to_hex(), "#1a2b3c");
        assert!(Rgb::from_hex("#12345").is_none());
    }

    #[cfg(feature = "serde")]
    #[test]
    fn json_roundtrip() {
        let p = Palette::builtins()[3].clone();
        let back = Palette::from_json(&p.to_json()).unwrap();
        assert_eq!(
            (back.name, back.category, back.colors),
            (p.name, p.category, p.colors)
        );
    }

    #[cfg(feature = "serde")]
    #[test]
    fn reads_library_layout_hex_and_bare_arrays() {
        // Same layout as downloadable palette packs (colours here are made up).
        let pack = r#"{ "category": "Test pack", "name": "Two tone", "color_count": 2,
            "colors": [ {"r": 10, "g": 20, "b": 30, "percentage": 25.0},
                        {"r": 200, "g": 100, "b": 50, "percentage": 75} ] }"#;
        let p = Palette::from_json(pack).unwrap();
        assert_eq!(p.name, "Two tone");
        assert_eq!(p.category.as_deref(), Some("Test pack"));
        assert_eq!(p.colors, vec![Rgb(10, 20, 30), Rgb(200, 100, 50)]);
        assert_eq!(p.shares, Some(vec![25.0, 75.0]));

        let bare = Palette::from_json(r##"["#000000", [255, 255, 255]]"##).unwrap();
        assert_eq!(bare.colors, Palette::black_white().colors);
        assert!(Palette::from_json(r#"{"colors": []}"#).is_err());
    }

    #[test]
    fn extract_from_transparent_image_is_not_empty() {
        let p = Palette::extract(&Image::new(4, 4, [0, 0, 0, 0]), 8);
        assert!(!p.colors.is_empty());
    }

    #[test]
    fn extract_finds_the_dominant_colours() {
        let mut img = Image::new(10, 10, [200, 30, 30, 255]);
        for x in 0..10 {
            for y in 0..3 {
                img.set(x, y, [20, 20, 200, 255]);
            }
        }
        let p = Palette::extract(&img, 2);
        assert_eq!(p.colors.len(), 2);
        assert!(p.colors.contains(&Rgb(200, 30, 30)) && p.colors.contains(&Rgb(20, 20, 200)));
        let shares = p.shares.unwrap();
        assert!((shares.iter().sum::<f32>() - 100.0).abs() < 0.01);
        // Only two distinct colours: asking for more must not invent any.
        assert_eq!(Palette::extract(&img, 8).colors.len(), 2);
    }
}
