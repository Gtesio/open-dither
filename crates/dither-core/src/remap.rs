//! Colour remapping: replace chosen palette colours in the finished image.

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

/// Per palette colour (same index) optional replacement, applied after dithering.
#[derive(Debug, Clone, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Remap {
    pub entries: Vec<Option<Entry>>,
}

impl Remap {
    pub fn is_identity(&self) -> bool {
        self.entries.iter().all(|e| e.is_none())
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
        match self.get(i) {
            Some(e) => {
                let mix = |a: u8, b: u8| {
                    (a as f32 + (b as f32 - a as f32) * e.amount.clamp(0.0, 1.0)).round() as u8
                };
                Rgb(
                    mix(base.0, e.color[0]),
                    mix(base.1, e.color[1]),
                    mix(base.2, e.color[2]),
                )
            }
            None => base,
        }
    }

    /// Replace the palette colours in `img` (pixels that are exactly a palette colour).
    pub fn apply(&self, palette: &Palette, img: &mut Image) {
        if self.is_identity() {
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
