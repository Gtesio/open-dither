//! 3D colour lookup tables: `.cube` / `.3dl` / HALD import, trilinear and tetrahedral
//! sampling, and building a table from the palette mapping for `.cube` export.

use crate::{ColorMetric, Image, Palette, Remap};
use std::sync::Arc;

/// How colours between grid points are interpolated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Interpolation {
    Trilinear,
    /// Four-point interpolation along the cube's diagonal: fewer colour artefacts on greys.
    #[default]
    Tetrahedral,
}

impl Interpolation {
    pub const ALL: [Interpolation; 2] = [Interpolation::Trilinear, Interpolation::Tetrahedral];

    pub fn label(self) -> &'static str {
        match self {
            Interpolation::Trilinear => "Trilinear",
            Interpolation::Tetrahedral => "Tetrahedral",
        }
    }
}

/// A cube of output colours (0..1 sRGB-encoded values) indexed by input colour; red varies
/// fastest in `data`. Cheap to clone (the table is shared).
#[derive(Debug, Clone)]
pub struct Lut {
    pub title: String,
    size: usize,
    domain_min: [f32; 3],
    domain_max: [f32; 3],
    data: Arc<[[f32; 3]]>,
}

impl PartialEq for Lut {
    fn eq(&self, o: &Lut) -> bool {
        self.size == o.size
            && self.domain_min == o.domain_min
            && self.domain_max == o.domain_max
            && (Arc::ptr_eq(&self.data, &o.data) || self.data == o.data)
    }
}

impl Lut {
    /// Smallest and largest supported grid size.
    pub const SIZE_RANGE: std::ops::RangeInclusive<usize> = 2..=129;

    pub fn identity(size: usize) -> Lut {
        let size = size.clamp(*Self::SIZE_RANGE.start(), *Self::SIZE_RANGE.end());
        let step = 1.0 / (size - 1) as f32;
        let mut data = Vec::with_capacity(size * size * size);
        for b in 0..size {
            for g in 0..size {
                for r in 0..size {
                    data.push([r as f32 * step, g as f32 * step, b as f32 * step]);
                }
            }
        }
        Lut::new("Identity", size, [0.0; 3], [1.0; 3], data)
    }

    fn new(
        title: &str,
        size: usize,
        domain_min: [f32; 3],
        domain_max: [f32; 3],
        data: Vec<[f32; 3]>,
    ) -> Lut {
        debug_assert_eq!(data.len(), size * size * size);
        Lut {
            title: title.into(),
            size,
            domain_min,
            domain_max,
            data: data.into(),
        }
    }

    pub fn size(&self) -> usize {
        self.size
    }

    pub fn is_identity(&self) -> bool {
        self.domain_min == [0.0; 3]
            && self.domain_max == [1.0; 3]
            && self.data.len() == self.size.pow(3)
            && *self.data == *Lut::identity(self.size).data
    }

    /// A table from a file's text, by extension (`cube` or `3dl`); PNG (HALD) needs
    /// [`Lut::from_hald`] with a decoded image.
    pub fn parse(text: &str, ext: &str) -> Result<Lut, String> {
        match ext.to_ascii_lowercase().as_str() {
            "cube" => parse_cube(text),
            "3dl" => parse_3dl(text),
            other => Err(format!(
                "unsupported LUT format «{other}» (use .cube, .3dl or a HALD .png)"
            )),
        }
    }

    /// A HALD CLUT image: a `level`² grid, `level³` pixels per side; red varies fastest.
    pub fn from_hald(img: &Image) -> Result<Lut, String> {
        let (w, h) = (img.width() as usize, img.height() as usize);
        let level = (w as f64).cbrt().round() as usize;
        if w != h || level < 2 || level.pow(3) != w {
            return Err(format!(
                "{w}×{h} is not a HALD image (it must be square with a side of level³, e.g. 512 for level 8)"
            ));
        }
        let size = level * level;
        let data = img
            .pixels()
            .iter()
            .map(|p| {
                [
                    p[0] as f32 / 255.0,
                    p[1] as f32 / 255.0,
                    p[2] as f32 / 255.0,
                ]
            })
            .collect();
        Ok(Lut::new("HALD", size, [0.0; 3], [1.0; 3], data))
    }

    /// The colour mapping of a palette (nearest colour by `metric`, then `remap`) sampled on
    /// a `size`³ grid: what the dither would show with no pattern.
    pub fn from_mapping(size: usize, palette: &Palette, metric: ColorMetric, remap: &Remap) -> Lut {
        let size = size.clamp(*Self::SIZE_RANGE.start(), *Self::SIZE_RANGE.end());
        if palette.colors.is_empty() {
            return Lut::identity(size);
        }
        let matcher = crate::color::Matcher::new(&palette.colors, metric);
        let out: Vec<[f32; 3]> = palette
            .colors
            .iter()
            .enumerate()
            .map(|(i, &c)| {
                let o = remap.output(i, c);
                [o.0 as f32 / 255.0, o.1 as f32 / 255.0, o.2 as f32 / 255.0]
            })
            .collect();
        let step = 255.0 / (size - 1) as f32;
        let mut data = Vec::with_capacity(size.pow(3));
        for b in 0..size {
            for g in 0..size {
                for r in 0..size {
                    let i = matcher.nearest(r as f32 * step, g as f32 * step, b as f32 * step);
                    data.push(out[i]);
                }
            }
        }
        Lut::new(
            &format!("{} mapping", palette.name),
            size,
            [0.0; 3],
            [1.0; 3],
            data,
        )
    }

    /// Adobe `.cube` text (3D, 0..1 domain).
    pub fn to_cube(&self) -> String {
        use std::fmt::Write;
        let mut s = String::with_capacity(self.data.len() * 24 + 128);
        let title = self.title.replace(['"', '\n', '\r'], " ");
        let _ = writeln!(s, "TITLE \"{title}\"");
        let _ = writeln!(s, "# Made with Dither Forge");
        let _ = writeln!(s, "LUT_3D_SIZE {}", self.size);
        let d = |a: [f32; 3]| format!("{} {} {}", a[0], a[1], a[2]);
        let _ = writeln!(s, "DOMAIN_MIN {}", d(self.domain_min));
        let _ = writeln!(s, "DOMAIN_MAX {}", d(self.domain_max));
        for c in self.data.iter() {
            let _ = writeln!(s, "{:.6} {:.6} {:.6}", c[0], c[1], c[2]);
        }
        s
    }

    /// The table's output for one colour (components 0..1).
    pub fn sample(&self, c: [f32; 3], interp: Interpolation) -> [f32; 3] {
        let n = self.size;
        let max = (n - 1) as f32;
        let mut pos = [0.0f32; 3];
        for k in 0..3 {
            let span = (self.domain_max[k] - self.domain_min[k]).max(1e-6);
            pos[k] = ((c[k] - self.domain_min[k]) / span).clamp(0.0, 1.0) * max;
        }
        let base = pos.map(|p| (p.floor() as usize).min(n - 2));
        let f = [
            pos[0] - base[0] as f32,
            pos[1] - base[1] as f32,
            pos[2] - base[2] as f32,
        ];
        let at = |dr: usize, dg: usize, db: usize| {
            self.data[(base[0] + dr) + (base[1] + dg) * n + (base[2] + db) * n * n]
        };
        let mut out = [0.0f32; 3];
        match interp {
            Interpolation::Trilinear => {
                let lerp =
                    |a: [f32; 3], b: [f32; 3], t: f32| [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t);
                let c0 = lerp(
                    lerp(at(0, 0, 0), at(1, 0, 0), f[0]),
                    lerp(at(0, 1, 0), at(1, 1, 0), f[0]),
                    f[1],
                );
                let c1 = lerp(
                    lerp(at(0, 0, 1), at(1, 0, 1), f[0]),
                    lerp(at(0, 1, 1), at(1, 1, 1), f[0]),
                    f[1],
                );
                out = lerp(c0, c1, f[2]);
            }
            Interpolation::Tetrahedral => {
                let (r, g, b) = (f[0], f[1], f[2]);
                let c000 = at(0, 0, 0);
                let c111 = at(1, 1, 1);
                // The ordering of the fractions picks one of six tetrahedra.
                let (w1, p1, w2, p2) = if r > g {
                    if g > b {
                        (r, at(1, 0, 0), g, at(1, 1, 0))
                    } else if r > b {
                        (r, at(1, 0, 0), b, at(1, 0, 1))
                    } else {
                        (b, at(0, 0, 1), r, at(1, 0, 1))
                    }
                } else if b > g {
                    (b, at(0, 0, 1), g, at(0, 1, 1))
                } else if b > r {
                    (g, at(0, 1, 0), b, at(0, 1, 1))
                } else {
                    (g, at(0, 1, 0), r, at(1, 1, 0))
                };
                let w3 = [r, g, b].into_iter().fold(f32::MAX, f32::min);
                for k in 0..3 {
                    out[k] = c000[k]
                        + w1 * (p1[k] - c000[k])
                        + w2 * (p2[k] - p1[k])
                        + w3 * (c111[k] - p2[k]);
                }
            }
        }
        out
    }

    /// Grade `img` in place, blending the table's result with the original by `intensity`
    /// (0..1). Alpha is kept.
    pub fn apply(&self, img: &mut Image, intensity: f32, interp: Interpolation) {
        let k = intensity.clamp(0.0, 1.0);
        if k <= 0.0 {
            return;
        }
        // Many pixels repeat in dithered or flat images: reuse the last answer.
        let mut last_in = [0u8; 3];
        let mut last_out = None::<[u8; 3]>;
        for p in img.pixels_mut() {
            let input = [p[0], p[1], p[2]];
            let out = match last_out {
                Some(o) if input == last_in => o,
                _ => {
                    let c = self.sample(input.map(|v| v as f32 / 255.0), interp);
                    let o = [0, 1, 2].map(|i| {
                        let v = input[i] as f32 / 255.0;
                        ((v + (c[i] - v) * k).clamp(0.0, 1.0) * 255.0).round() as u8
                    });
                    last_in = input;
                    last_out = Some(o);
                    o
                }
            };
            p[..3].copy_from_slice(&out);
        }
    }
}

fn numbers(line: &str) -> Option<Vec<f32>> {
    line.split_whitespace()
        .map(|t| t.parse::<f32>().ok())
        .collect()
}

fn parse_cube(text: &str) -> Result<Lut, String> {
    let (mut title, mut size) = (String::new(), 0usize);
    let (mut dmin, mut dmax) = ([0.0f32; 3], [1.0f32; 3]);
    let mut data: Vec<[f32; 3]> = Vec::new();
    for (n, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let err = |m: &str| format!("line {}: {m}", n + 1);
        let (key, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        match key {
            "TITLE" => title = rest.trim().trim_matches('"').to_string(),
            "LUT_3D_SIZE" => size = rest.trim().parse().map_err(|_| err("bad LUT_3D_SIZE"))?,
            "LUT_1D_SIZE" => return Err("1D LUTs are not supported (use a 3D .cube)".into()),
            "LUT_3D_INPUT_RANGE" | "LUT_1D_INPUT_RANGE" => {
                let v = numbers(rest)
                    .filter(|v| v.len() == 2)
                    .ok_or_else(|| err("bad range"))?;
                (dmin, dmax) = ([v[0]; 3], [v[1]; 3]);
            }
            "DOMAIN_MIN" | "DOMAIN_MAX" => {
                let v = numbers(rest)
                    .filter(|v| v.len() == 3)
                    .ok_or_else(|| err("bad domain"))?;
                *(if key == "DOMAIN_MIN" {
                    &mut dmin
                } else {
                    &mut dmax
                }) = [v[0], v[1], v[2]];
            }
            _ => match numbers(line) {
                Some(v) if v.len() == 3 => data.push([v[0], v[1], v[2]]),
                _ => return Err(err(&format!("unexpected «{line}»"))),
            },
        }
    }
    check(size, data.len())?;
    Ok(Lut::new(&title, size, dmin, dmax, data))
}

fn check(size: usize, count: usize) -> Result<(), String> {
    if !Lut::SIZE_RANGE.contains(&size) {
        return Err(format!("LUT size {size} is out of range"));
    }
    if count != size.pow(3) {
        return Err(format!(
            "expected {} colours for size {size}, found {count}",
            size.pow(3)
        ));
    }
    Ok(())
}

/// Autodesk/Lustre `.3dl`: an optional first line with the input mesh, then integer
/// triples with blue varying fastest. The bit depth is guessed from the largest value.
fn parse_3dl(text: &str) -> Result<Lut, String> {
    let mut rows: Vec<Vec<f32>> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty()
            || line.starts_with('#')
            || line.starts_with("Mesh")
            || line.starts_with("LUT")
        {
            continue;
        }
        rows.push(numbers(line).ok_or_else(|| format!("unexpected «{line}»"))?);
    }
    let mesh = rows.first().filter(|r| r.len() != 3).map(|r| r.len());
    if mesh.is_some() {
        rows.remove(0);
    }
    if rows.iter().any(|r| r.len() != 3) {
        return Err("a .3dl row must hold three numbers".into());
    }
    let size = mesh.unwrap_or_else(|| (rows.len() as f64).cbrt().round() as usize);
    check(size, rows.len())?;
    let peak = rows.iter().flatten().cloned().fold(0.0f32, f32::max);
    let max = [1023.0, 4095.0, 65535.0]
        .into_iter()
        .find(|&m| peak <= m)
        .unwrap_or(peak);
    let mut data = vec![[0.0f32; 3]; rows.len()];
    for (i, row) in rows.iter().enumerate() {
        // File order is r (slowest) … b (fastest); ours is r fastest.
        let (r, g, b) = (i / (size * size), (i / size) % size, i % size);
        data[r + g * size + b * size * size] = [row[0] / max, row[1] / max, row[2] / max];
    }
    Ok(Lut::new("", size, [0.0; 3], [1.0; 3], data))
}

#[cfg(feature = "serde")]
mod serde_impl {
    use super::*;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    fn encode(bytes: &[u8]) -> String {
        let mut s = String::with_capacity(bytes.len() / 3 * 4 + 4);
        for ch in bytes.chunks(3) {
            let n = (ch[0] as u32) << 16
                | (*ch.get(1).unwrap_or(&0) as u32) << 8
                | *ch.get(2).unwrap_or(&0) as u32;
            for i in 0..=ch.len() {
                s.push(B64[(n >> (18 - 6 * i) & 63) as usize] as char);
            }
        }
        s
    }

    fn decode(s: &str) -> Option<Vec<u8>> {
        let mut out = Vec::with_capacity(s.len() * 3 / 4);
        let (mut acc, mut bits) = (0u32, 0);
        for c in s.bytes() {
            let v = B64.iter().position(|&b| b == c)? as u32;
            acc = acc << 6 | v;
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push((acc >> bits) as u8);
                acc &= (1 << bits) - 1;
            }
        }
        Some(out)
    }

    /// Stored as `{"size"}` alone for an identity table, else with its colours as
    /// base64 16-bit values (so presets and projects carry the look); read from a file
    /// when given as a path string.
    #[derive(Serialize, Deserialize)]
    #[serde(untagged)]
    enum Repr {
        File(String),
        Inline {
            #[serde(default, skip_serializing_if = "String::is_empty")]
            title: String,
            size: usize,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            domain_min: Option<[f32; 3]>,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            domain_max: Option<[f32; 3]>,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            data: Option<String>,
        },
    }

    pub fn load_file(path: &str) -> Result<Lut, String> {
        let ext = std::path::Path::new(path)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("");
        let mut lut = if ext.eq_ignore_ascii_case("png") {
            #[cfg(feature = "io")]
            {
                Lut::from_hald(
                    &crate::io::load(std::path::Path::new(path)).map_err(|e| e.to_string())?,
                )?
            }
            #[cfg(not(feature = "io"))]
            return Err("HALD PNG needs the `io` feature".into());
        } else {
            let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
            Lut::parse(&text, ext)?
        };
        if lut.title.is_empty() {
            lut.title = std::path::Path::new(path)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
        }
        Ok(lut)
    }

    impl Serialize for Lut {
        fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            let repr = if self.is_identity() {
                Repr::Inline {
                    title: String::new(),
                    size: self.size,
                    domain_min: None,
                    domain_max: None,
                    data: None,
                }
            } else {
                let bytes: Vec<u8> = self
                    .data
                    .iter()
                    .flatten()
                    .flat_map(|v| ((v.clamp(0.0, 1.0) * 65535.0).round() as u16).to_le_bytes())
                    .collect();
                Repr::Inline {
                    title: self.title.clone(),
                    size: self.size,
                    domain_min: Some(self.domain_min),
                    domain_max: Some(self.domain_max),
                    data: Some(encode(&bytes)),
                }
            };
            repr.serialize(s)
        }
    }

    impl<'de> Deserialize<'de> for Lut {
        fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Lut, D::Error> {
            use serde::de::Error;
            match Repr::deserialize(d)? {
                Repr::File(path) => load_file(&path).map_err(D::Error::custom),
                Repr::Inline {
                    title,
                    size,
                    domain_min,
                    domain_max,
                    data,
                } => {
                    let Some(data) = data else {
                        return Ok(Lut::identity(size));
                    };
                    let bytes = decode(&data).ok_or_else(|| D::Error::custom("bad LUT data"))?;
                    check(size, bytes.len() / 6).map_err(D::Error::custom)?;
                    let v: Vec<f32> = bytes
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|&b| u16::from_le_bytes(b) as f32 / 65535.0)
                        .collect();
                    let grid = v.as_chunks::<3>().0.to_vec();
                    Ok(Lut::new(
                        &title,
                        size,
                        domain_min.unwrap_or([0.0; 3]),
                        domain_max.unwrap_or([1.0; 3]),
                        grid,
                    ))
                }
            }
        }
    }
}

#[cfg(feature = "serde")]
pub use serde_impl::load_file;

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient() -> Image {
        let mut img = Image::new(16, 4, [0, 0, 0, 200]);
        for (i, p) in img.pixels_mut().iter_mut().enumerate() {
            let v = (i * 4 % 256) as u8;
            *p = [v, 255 - v, (v / 2).wrapping_add(i as u8), 200];
        }
        img
    }

    #[test]
    fn identity_changes_nothing() {
        for interp in Interpolation::ALL {
            let mut img = gradient();
            let orig = img.clone();
            Lut::identity(17).apply(&mut img, 1.0, interp);
            for (a, b) in img.pixels().iter().zip(orig.pixels()) {
                for k in 0..3 {
                    assert!((a[k] as i32 - b[k] as i32).abs() <= 1, "{interp:?}");
                }
                assert_eq!(a[3], 200);
            }
        }
    }

    #[test]
    fn cube_round_trips_and_inverts() {
        let mut lut = Lut::identity(5);
        let inv: Vec<[f32; 3]> = lut.data.iter().map(|c| c.map(|v| 1.0 - v)).collect();
        lut = Lut::new("inv", 5, [0.0; 3], [1.0; 3], inv);
        let back = Lut::parse(&lut.to_cube(), "cube").unwrap();
        assert_eq!(back.size(), 5);
        assert_eq!(back.title, "inv");
        let mut img = Image::new(1, 1, [255, 0, 100, 255]);
        back.apply(&mut img, 1.0, Interpolation::Tetrahedral);
        assert_eq!(img.get(0, 0), [0, 255, 155, 255]);
        // Half intensity blends with the original.
        let mut img = Image::new(1, 1, [0, 0, 0, 255]);
        back.apply(&mut img, 0.5, Interpolation::Trilinear);
        assert_eq!(img.get(0, 0), [128, 128, 128, 255]);
    }

    #[test]
    fn interpolations_agree_on_a_linear_table() {
        let lut = Lut::identity(9);
        for c in [[0.1, 0.7, 0.33], [0.9, 0.2, 0.5], [0.5, 0.5, 0.5]] {
            for interp in Interpolation::ALL {
                let o = lut.sample(c, interp);
                for k in 0..3 {
                    assert!((o[k] - c[k]).abs() < 1e-5, "{interp:?} {c:?} {o:?}");
                }
            }
        }
    }

    #[test]
    fn rejects_bad_files() {
        assert!(Lut::parse("LUT_3D_SIZE 2\n0 0 0\n", "cube").is_err());
        assert!(Lut::parse("LUT_1D_SIZE 4\n", "cube").is_err());
        assert!(Lut::parse("", "xyz").is_err());
    }

    #[test]
    fn parses_3dl_with_blue_fastest() {
        let mut t = String::from("0 1023\n");
        for r in 0..2 {
            for g in 0..2 {
                for b in 0..2 {
                    t += &format!("{} {} {}\n", r * 1023, g * 1023, b * 1023);
                }
            }
        }
        let lut = Lut::parse(&t, "3dl").unwrap();
        assert!(lut.is_identity());
    }

    #[test]
    fn hald_level_two_is_identity() {
        let n = 4usize; // level 2: size 4, image 8×8
        let mut img = Image::new(8, 8, [0, 0, 0, 255]);
        let step = 255.0 / (n - 1) as f32;
        for i in 0..64 {
            let (r, g, b) = (i % n, (i / n) % n, i / (n * n));
            img.set(
                (i % 8) as u32,
                (i / 8) as u32,
                [
                    (r as f32 * step) as u8,
                    (g as f32 * step) as u8,
                    (b as f32 * step) as u8,
                    255,
                ],
            );
        }
        let lut = Lut::from_hald(&img).unwrap();
        assert_eq!(lut.size(), 4);
        let o = lut.sample([0.2, 0.4, 0.6], Interpolation::Tetrahedral);
        assert!((o[1] - 0.4).abs() < 0.01);
        assert!(Lut::from_hald(&Image::new(5, 5, [0; 4])).is_err());
    }

    #[test]
    fn mapping_snaps_to_the_palette() {
        let lut = Lut::from_mapping(
            9,
            &Palette::black_white(),
            ColorMetric::Rgb,
            &Remap::default(),
        );
        let mut img = Image::new(2, 1, [30, 30, 30, 255]);
        img.set(1, 0, [220, 200, 210, 255]);
        lut.apply(&mut img, 1.0, Interpolation::Trilinear);
        assert_eq!(img.get(0, 0)[0], 0);
        assert_eq!(img.get(1, 0)[0], 255);
    }

    #[cfg(feature = "serde")]
    #[test]
    fn serde_round_trip() {
        let id: Lut =
            serde_json::from_str(&serde_json::to_string(&Lut::identity(17)).unwrap()).unwrap();
        assert!(id.is_identity());
        assert!(serde_json::to_string(&Lut::identity(17)).unwrap().len() < 40);
        let inv = Lut::from_mapping(
            5,
            &Palette::black_white(),
            ColorMetric::Rgb,
            &Remap::default(),
        );
        let s = serde_json::to_string(&inv).unwrap();
        let back: Lut = serde_json::from_str(&s).unwrap();
        assert_eq!(back.size(), 5);
        assert!(
            (back.sample([0.9; 3], Interpolation::Trilinear)[0]
                - inv.sample([0.9; 3], Interpolation::Trilinear)[0])
                .abs()
                < 1e-3
        );
        assert!(serde_json::from_str::<Lut>("\"/nonexistent/x.cube\"").is_err());
    }
}
