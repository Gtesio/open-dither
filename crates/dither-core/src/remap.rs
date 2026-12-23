//! Colour remapping: replace chosen palette colours in the finished image, or fade them
//! out to transparency.

use crate::{Image, Palette, Rgb};
use std::collections::HashMap;

/// A replacement for one palette colour. `amount` 0..=1 blends from the original colour
/// (0) to `color` (1).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Entry {
    pub color: [u8; 3],
    pub amount: f32,
}

/// Replaces every palette colour whose hue (degrees, may wrap past 360) and lightness
/// (0..=1) fall in the given ranges. Explicit per-colour entries win over ranges.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RangeRule {
    pub hue_from: f32,
    pub hue_to: f32,
    pub light_from: f32,
    pub light_to: f32,
    pub color: [u8; 3],
    pub amount: f32,
}

impl RangeRule {
    pub fn new(color: [u8; 3]) -> Self {
        Self {
            hue_from: 0.0,
            hue_to: 360.0,
            light_from: 0.0,
            light_to: 1.0,
            color,
            amount: 1.0,
        }
    }

    pub fn matches(&self, c: Rgb) -> bool {
        let (h, s, l) = hsl(c);
        if l < self.light_from || l > self.light_to {
            return false;
        }
        if self.hue_to - self.hue_from >= 360.0 {
            return true;
        }
        // Greys have no hue, so a hue-restricted rule skips them.
        if s < 0.08 {
            return false;
        }
        let span = (self.hue_to - self.hue_from).rem_euclid(360.0);
        (h - self.hue_from).rem_euclid(360.0) <= span
    }
}

/// Hue (degrees), saturation and lightness (0..=1) of an sRGB colour.
pub fn hsl(c: Rgb) -> (f32, f32, f32) {
    let (r, g, b) = (c.0 as f32 / 255.0, c.1 as f32 / 255.0, c.2 as f32 / 255.0);
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    let l = (mx + mn) / 2.0;
    let d = mx - mn;
    if d < 1e-6 {
        return (0.0, 0.0, l);
    }
    let s = d / (1.0 - (2.0 * l - 1.0).abs());
    let h = if mx == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if mx == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    } * 60.0;
    (h, s, l)
}

/// Per palette colour (same index) optional replacement, applied after dithering.
#[derive(Debug, Clone, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Remap {
    pub entries: Vec<Option<Entry>>,
    pub ranges: Vec<RangeRule>,
    /// Opacity 0..=1 of each palette colour (same index); missing means opaque.
    #[cfg_attr(feature = "serde", serde(default))]
    pub opacity: Vec<f32>,
}

impl Remap {
    pub fn is_identity(&self) -> bool {
        !self.recolours() && !self.fades()
    }

    /// Whether any colour is replaced.
    pub fn recolours(&self) -> bool {
        !self.ranges.is_empty() || self.entries.iter().any(Option::is_some)
    }

    /// Whether any colour is less than fully opaque.
    pub fn fades(&self) -> bool {
        self.opacity.iter().any(|&o| o < 1.0)
    }

    /// Opacity of palette entry `i`, 0..=1.
    pub fn opacity(&self, i: usize) -> f32 {
        self.opacity.get(i).map_or(1.0, |o| o.clamp(0.0, 1.0))
    }

    pub fn set_opacity(&mut self, i: usize, o: f32) {
        if self.opacity.len() <= i {
            self.opacity.resize(i + 1, 1.0);
        }
        self.opacity[i] = o.clamp(0.0, 1.0);
        while self.opacity.last() == Some(&1.0) {
            self.opacity.pop();
        }
    }

    /// Alpha (0..=255) of `c` when it is one of `palette`'s colours, else opaque.
    pub fn alpha_of(&self, palette: &Palette, c: Rgb) -> u8 {
        let i = palette.colors.iter().position(|&p| p == c);
        (i.map_or(1.0, |i| self.opacity(i)) * 255.0).round() as u8
    }

    /// Multiply the alpha of every pixel that is exactly a palette colour by that colour's
    /// opacity. Call before [`Remap::apply`], which changes the colours.
    pub fn fade(&self, palette: &Palette, img: &mut Image) {
        if !self.fades() {
            return;
        }
        let mut map: HashMap<[u8; 3], u32> = HashMap::new();
        for &c in &palette.colors {
            map.entry([c.0, c.1, c.2])
                .or_insert(self.alpha_of(palette, c) as u32);
        }
        for p in img.pixels_mut() {
            if let Some(&a) = map.get(&[p[0], p[1], p[2]]) {
                p[3] = ((p[3] as u32 * a + 127) / 255) as u8;
            }
        }
    }

    pub fn set(&mut self, i: usize, e: Option<Entry>) {
        if self.entries.len() <= i {
            self.entries.resize(i + 1, None);
        }
        self.entries[i] = e;
    }

    pub fn get(&self, i: usize) -> Option<Entry> {
        self.entries.get(i).copied().flatten()
    }

    /// The colour palette entry `i` (`base`) becomes.
    pub fn output(&self, i: usize, base: Rgb) -> Rgb {
        let (color, amount) = match self.get(i) {
            Some(e) => (e.color, e.amount),
            None => match self.ranges.iter().find(|r| r.matches(base)) {
                Some(r) => (r.color, r.amount),
                None => return base,
            },
        };
        let mix = |a: u8, b: u8| {
            (a as f32 + (b as f32 - a as f32) * amount.clamp(0.0, 1.0)).round() as u8
        };
        Rgb(
            mix(base.0, color[0]),
            mix(base.1, color[1]),
            mix(base.2, color[2]),
        )
    }

    /// Replace the palette colours in `img` (pixels that are exactly a palette colour).
    pub fn apply(&self, palette: &Palette, img: &mut Image) {
        if !self.recolours() {
            return;
        }
        let mut map: HashMap<[u8; 3], [u8; 3]> = HashMap::new();
        for (i, &c) in palette.colors.iter().enumerate() {
            let o = self.output(i, c);
            map.entry([c.0, c.1, c.2]).or_insert([o.0, o.1, o.2]);
        }
        for p in img.pixels_mut() {
            if let Some(o) = map.get(&[p[0], p[1], p[2]]) {
                p[..3].copy_from_slice(o);
            }
        }
    }

    /// Share (percent) of `img` covered by each palette colour as it appears in the
    /// finished image (after remapping). Pixels matching no colour are not counted.
    pub fn presence(&self, palette: &Palette, img: &Image) -> Vec<f32> {
        let mut index: HashMap<[u8; 3], usize> = HashMap::new();
        for (i, &c) in palette.colors.iter().enumerate() {
            let o = self.output(i, c);
            index.entry([o.0, o.1, o.2]).or_insert(i);
        }
        let mut counts = vec![0usize; palette.colors.len()];
        for p in img.pixels() {
            if let Some(&i) = index.get(&[p[0], p[1], p[2]]) {
                counts[i] += 1;
            }
        }
        let total = img.pixels().len().max(1) as f32;
        counts.iter().map(|&c| c as f32 * 100.0 / total).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_rule_matches_hue() {
        let mut rule = RangeRule::new([0, 0, 0]);
        rule.hue_from = 90.0;
        rule.hue_to = 150.0;
        assert!(rule.matches(Rgb(0, 255, 0)));
        assert!(!rule.matches(Rgb(255, 0, 0)));
        assert!(!rule.matches(Rgb(128, 128, 128)));
        rule.hue_from = 330.0;
        rule.hue_to = 30.0;
        assert!(rule.matches(Rgb(255, 0, 0)));
    }

    #[test]
    fn fades_chosen_colours() {
        let pal = Palette::black_white();
        let mut img = Image::new(2, 1, [0, 0, 0, 255]);
        img.set(1, 0, [255, 255, 255, 255]);
        let mut r = Remap::default();
        r.set_opacity(0, 0.0);
        r.set_opacity(1, 0.5);
        r.fade(&pal, &mut img);
        assert_eq!(img.get(0, 0), [0, 0, 0, 0]);
        assert_eq!(img.get(1, 0), [255, 255, 255, 128]);
        r.set_opacity(0, 1.0);
        r.set_opacity(1, 1.0);
        assert!(r.is_identity() && r.opacity.is_empty());
    }

    #[test]
    fn replaces_and_counts() {
        let pal = Palette::black_white();
        let mut img = Image::new(2, 1, [0, 0, 0, 255]);
        img.set(1, 0, [255, 255, 255, 255]);
        let mut r = Remap::default();
        r.set(
            0,
            Some(Entry {
                color: [255, 0, 0],
                amount: 1.0,
            }),
        );
        r.apply(&pal, &mut img);
        assert_eq!(img.get(0, 0), [255, 0, 0, 255]);
        assert_eq!(img.get(1, 0), [255, 255, 255, 255]);
        assert_eq!(r.presence(&pal, &img), vec![50.0, 50.0]);
    }
}
