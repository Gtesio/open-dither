//! Palette editing helpers: colour harmonies, sorting, shuffling and
//! gradients. Colour maths runs in OKLCH / OKLab so steps look even to the eye.

use crate::color::{oklab_to_srgb, srgb_to_oklab, Oklch};
use crate::{Image, Palette, Rgb};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Harmony {
    Monochromatic,
    Complementary,
    Analogous,
    Triadic,
    SplitComplementary,
}

impl Harmony {
    pub const ALL: [Harmony; 5] = [
        Harmony::Monochromatic,
        Harmony::Complementary,
        Harmony::Analogous,
        Harmony::Triadic,
        Harmony::SplitComplementary,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Harmony::Monochromatic => "Monochromatic",
            Harmony::Complementary => "Complementary",
            Harmony::Analogous => "Analogous",
            Harmony::Triadic => "Triadic",
            Harmony::SplitComplementary => "Split complementary",
        }
    }
}

/// Five colours in the given harmony, starting from `base`.
pub fn harmony(base: Rgb, kind: Harmony) -> Vec<Rgb> {
    let b = Oklch::from_rgb(base);
    let c = b.c.max(0.04);
    let at = |dl: f32, dh: f32, k: f32| {
        Oklch {
            l: (b.l + dl).clamp(0.05, 0.98),
            c: c * k,
            h: (b.h + dh).rem_euclid(360.0),
        }
        .to_rgb()
    };
    match kind {
        Harmony::Monochromatic => vec![
            at(-0.36, 0.0, 0.8),
            at(-0.18, 0.0, 0.95),
            base,
            at(0.12, 0.0, 0.8),
            at(0.24, 0.0, 0.5),
        ],
        Harmony::Complementary => vec![
            base,
            at(-0.12, 0.0, 0.9),
            at(0.0, 180.0, 1.0),
            at(-0.12, 180.0, 0.9),
            at(0.2, 180.0, 0.3),
        ],
        Harmony::Analogous => vec![
            at(0.0, -40.0, 1.0),
            at(0.0, -20.0, 1.0),
            base,
            at(0.0, 20.0, 1.0),
            at(0.0, 40.0, 1.0),
        ],
        Harmony::Triadic => vec![
            base,
            at(0.0, 120.0, 1.0),
            at(0.0, 240.0, 1.0),
            at(-0.12, 0.0, 0.9),
            at(-0.12, 120.0, 0.9),
        ],
        Harmony::SplitComplementary => vec![
            base,
            at(0.0, 150.0, 1.0),
            at(0.0, 210.0, 1.0),
            at(-0.12, 0.0, 0.9),
            at(0.2, 180.0, 0.3),
        ],
    }
}

/// Sort colours from dark to light (OKLab lightness).
pub fn sort_by_lightness(p: &mut Palette) {
    p.colors
        .sort_by(|a, b| Oklch::from_rgb(*a).l.total_cmp(&Oklch::from_rgb(*b).l));
}

/// Shuffle colours with a small deterministic PRNG.
pub fn shuffle(p: &mut Palette, seed: u64) {
    let mut s = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    for i in (1..p.colors.len()).rev() {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        let j = (s % (i as u64 + 1)) as usize;
        p.colors.swap(i, j);
    }
}

/// The colour at `t` (0..=1) of a smooth gradient through the palette's colours,
/// interpolated in OKLab.
pub fn gradient_at(colors: &[Rgb], t: f32) -> Rgb {
    match colors.len() {
        0 => Rgb(0, 0, 0),
        1 => colors[0],
        n => {
            let x = t.clamp(0.0, 1.0) * (n - 1) as f32;
            let i = (x.floor() as usize).min(n - 2);
            let f = x - i as f32;
            let (a, b) = (colors[i], colors[i + 1]);
            let la = srgb_to_oklab(a.0 as f32, a.1 as f32, a.2 as f32);
            let lb = srgb_to_oklab(b.0 as f32, b.1 as f32, b.2 as f32);
            let mix = [0, 1, 2].map(|k| la[k] + (lb[k] - la[k]) * f);
            let [r, g, bl] = oklab_to_srgb(mix);
            Rgb(r.round() as u8, g.round() as u8, bl.round() as u8)
        }
    }
}

/// A horizontal gradient image through the palette (e.g. 3840×2160 for "4K").
pub fn gradient_image(colors: &[Rgb], width: u32, height: u32) -> Image {
    let row: Vec<Rgb> = (0..width)
        .map(|x| gradient_at(colors, x as f32 / (width.max(2) - 1) as f32))
        .collect();
    let mut img = Image::new(width, height, [0, 0, 0, 255]);
    for y in 0..height {
        for (x, c) in row.iter().enumerate() {
            img.set(x as u32, y, [c.0, c.1, c.2, 255]);
        }
    }
    img
}

/// Parse palette text in any common format: palette JSON (`{name, colors:[{r,g,b}]}`),
/// GIMP `.gpl`, JASC/PaintShop `.pal`, Paint.NET `.txt`, or a list of hex codes
/// (Lospec `.hex`, one per line or comma separated).
/// `name` is used when the file carries no name of its own.
pub fn parse_any(name: &str, text: &str) -> Option<Palette> {
    #[cfg(feature = "serde")]
    if let Ok(p) = Palette::from_json(text) {
        if !p.colors.is_empty() {
            return Some(p);
        }
    }
    let t = text.trim_start_matches('\u{feff}');
    if t.starts_with("GIMP Palette") {
        let mut pname = name.to_string();
        let mut colors = Vec::new();
        for line in t.lines().skip(1) {
            let line = line.trim();
            if let Some(n) = line.strip_prefix("Name:") {
                pname = n.trim().to_string();
                continue;
            }
            if line.is_empty() || line.starts_with('#') || line.starts_with("Columns:") {
                continue;
            }
            let v: Vec<u8> = line
                .split_whitespace()
                .take(3)
                .filter_map(|x| x.parse().ok())
                .collect();
            if v.len() == 3 {
                colors.push(Rgb(v[0], v[1], v[2]));
            }
        }
        return (!colors.is_empty()).then(|| Palette::new(pname, colors));
    }
    if t.starts_with("JASC-PAL") {
        let colors: Vec<Rgb> = t
            .lines()
            .skip(3)
            .filter_map(|line| {
                let v: Vec<u8> = line
                    .split_whitespace()
                    .take(3)
                    .filter_map(|x| x.parse().ok())
                    .collect();
                (v.len() == 3).then(|| Rgb(v[0], v[1], v[2]))
            })
            .collect();
        return (!colors.is_empty()).then(|| Palette::new(name, colors));
    }
    let colors: Vec<Rgb> = t
        .lines()
        // Paint.NET comments.
        .filter(|l| !l.trim_start().starts_with(';'))
        .flat_map(|l| {
            l.split(|c: char| c.is_whitespace() || c == ',' || c == ';')
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .filter(|w| !w.is_empty())
        .filter_map(|w| {
            let w = w.trim_matches(|c| c == '"' || c == '\'');
            // Paint.NET writes AARRGGBB.
            let w = if w.len() == 8 && w.chars().all(|c| c.is_ascii_hexdigit()) {
                &w[2..]
            } else {
                w
            };
            Rgb::from_hex(w)
        })
        .collect();
    (!colors.is_empty()).then(|| Palette::new(name, colors))
}

/// Parse a palette file from its bytes: Adobe Swatch Exchange (`.ase`), or any text
/// format [`parse_any`] understands (JSON, GIMP `.gpl`, JASC/PaintShop `.pal`,
/// Paint.NET `.txt`, hex lists).
pub fn parse_bytes(name: &str, bytes: &[u8]) -> Option<Palette> {
    if bytes.starts_with(b"ASEF") {
        return parse_ase(name, bytes);
    }
    parse_any(name, &String::from_utf8_lossy(bytes))
}

/// Unique colours of a swatch image (e.g. a Lospec PNG), in reading order, at most 256.
pub fn from_swatch_image(name: &str, img: &Image) -> Option<Palette> {
    let mut colors: Vec<Rgb> = Vec::new();
    for p in img.pixels() {
        if p[3] < 128 {
            continue;
        }
        let c = Rgb(p[0], p[1], p[2]);
        if !colors.contains(&c) {
            colors.push(c);
            if colors.len() == 256 {
                break;
            }
        }
    }
    (!colors.is_empty()).then(|| Palette::new(name, colors))
}

/// Adobe Swatch Exchange: RGB, CMYK, Lab and grey entries are read; groups are
/// flattened.
pub fn parse_ase(name: &str, b: &[u8]) -> Option<Palette> {
    let u16_at = |i: usize| b.get(i..i + 2).map(|s| u16::from_be_bytes([s[0], s[1]]));
    let u32_at = |i: usize| {
        b.get(i..i + 4)
            .map(|s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
    };
    let f32_at = |i: usize| u32_at(i).map(f32::from_bits);
    let blocks = u32_at(8)?;
    let mut i = 12;
    let mut colors = Vec::new();
    let mut group_name = None;
    for _ in 0..blocks {
        let kind = u16_at(i)?;
        let len = u32_at(i + 2)? as usize;
        let body = i + 6;
        if kind == 0x0001 || kind == 0xC001 {
            let chars = u16_at(body)? as usize;
            let name_end = body + 2 + chars * 2;
            if kind == 0xC001 && group_name.is_none() {
                let units: Vec<u16> = (0..chars.saturating_sub(1))
                    .filter_map(|k| u16_at(body + 2 + k * 2))
                    .collect();
                group_name = Some(String::from_utf16_lossy(&units));
            }
            if kind == 0x0001 {
                let model = b.get(name_end..name_end + 4)?;
                let v = name_end + 4;
                let to8 = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
                let c = match model {
                    b"RGB " => Rgb(to8(f32_at(v)?), to8(f32_at(v + 4)?), to8(f32_at(v + 8)?)),
                    b"Gray" => {
                        let g = to8(f32_at(v)?);
                        Rgb(g, g, g)
                    }
                    b"CMYK" => {
                        let (c, m, y, k) =
                            (f32_at(v)?, f32_at(v + 4)?, f32_at(v + 8)?, f32_at(v + 12)?);
                        Rgb(
                            to8((1.0 - c) * (1.0 - k)),
                            to8((1.0 - m) * (1.0 - k)),
                            to8((1.0 - y) * (1.0 - k)),
                        )
                    }
                    b"LAB " => {
                        // L in 0..1 (×100), a/b in -128..127, D50 → sRGB through OKLab-free path.
                        let (l, a, bb) = (f32_at(v)? * 100.0, f32_at(v + 4)?, f32_at(v + 8)?);
                        lab_to_rgb(l, a, bb)
                    }
                    _ => {
                        i = body + len;
                        continue;
                    }
                };
                colors.push(c);
            }
        }
        i = body + len;
    }
    (!colors.is_empty()).then(|| Palette::new(group_name.unwrap_or_else(|| name.into()), colors))
}

fn lab_to_rgb(l: f32, a: f32, b: f32) -> Rgb {
    let fy = (l + 16.0) / 116.0;
    let (fx, fz) = (fy + a / 500.0, fy - b / 200.0);
    let f = |t: f32| {
        if t > 6.0 / 29.0 {
            t * t * t
        } else {
            3.0 * (6.0f32 / 29.0).powi(2) * (t - 4.0 / 29.0)
        }
    };
    // D65 white.
    let (x, y, z) = (0.950_47 * f(fx), f(fy), 1.088_83 * f(fz));
    let lin = [
        3.240_454 * x - 1.537_138_5 * y - 0.498_531_4 * z,
        -0.969_266 * x + 1.876_010_8 * y + 0.041_556 * z,
        0.055_643_4 * x - 0.204_025_9 * y + 1.057_225_2 * z,
    ];
    let enc = |c: f32| {
        let c = c.clamp(0.0, 1.0);
        let s = if c <= 0.003_130_8 {
            12.92 * c
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        };
        (s * 255.0).round() as u8
    };
    Rgb(enc(lin[0]), enc(lin[1]), enc(lin[2]))
}

/// Palette file formats we can write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteFormat {
    Json,
    Gpl,
    Hex,
    Jasc,
    PaintNet,
    Ase,
}

impl PaletteFormat {
    pub const ALL: [PaletteFormat; 6] = [
        PaletteFormat::Json,
        PaletteFormat::Gpl,
        PaletteFormat::Ase,
        PaletteFormat::Hex,
        PaletteFormat::Jasc,
        PaletteFormat::PaintNet,
    ];

    pub fn ext(self) -> &'static str {
        match self {
            PaletteFormat::Json => "json",
            PaletteFormat::Gpl => "gpl",
            PaletteFormat::Hex => "hex",
            PaletteFormat::Jasc => "pal",
            PaletteFormat::PaintNet => "txt",
            PaletteFormat::Ase => "ase",
        }
    }

    pub fn from_ext(ext: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|f| f.ext().eq_ignore_ascii_case(ext))
    }
}

/// Encode a palette in `format`.
pub fn encode(p: &Palette, format: PaletteFormat) -> Vec<u8> {
    let hex = |c: &Rgb| c.to_hex().trim_start_matches('#').to_string();
    match format {
        #[cfg(feature = "serde")]
        PaletteFormat::Json => p.to_json().into_bytes(),
        #[cfg(not(feature = "serde"))]
        PaletteFormat::Json => encode(p, PaletteFormat::Hex),
        PaletteFormat::Gpl => {
            let mut s = format!("GIMP Palette\nName: {}\nColumns: 8\n#\n", p.name);
            for c in &p.colors {
                s += &format!("{:3} {:3} {:3}\t{}\n", c.0, c.1, c.2, c.to_hex());
            }
            s.into_bytes()
        }
        PaletteFormat::Hex => p
            .colors
            .iter()
            .map(|c| hex(c) + "\n")
            .collect::<String>()
            .into_bytes(),
        PaletteFormat::Jasc => {
            let mut s = format!("JASC-PAL\r\n0100\r\n{}\r\n", p.colors.len());
            for c in &p.colors {
                s += &format!("{} {} {}\r\n", c.0, c.1, c.2);
            }
            s.into_bytes()
        }
        PaletteFormat::PaintNet => {
            let mut s = format!("; paint.net Palette File\n; {}\n", p.name);
            for c in &p.colors {
                s += &format!("FF{}\n", hex(c).to_ascii_uppercase());
            }
            s.into_bytes()
        }
        PaletteFormat::Ase => {
            let mut blocks: Vec<Vec<u8>> = Vec::new();
            let utf16 = |s: &str| {
                let mut v: Vec<u8> = Vec::new();
                let units: Vec<u16> = s.encode_utf16().chain(std::iter::once(0)).collect();
                v.extend((units.len() as u16).to_be_bytes());
                for u in units {
                    v.extend(u.to_be_bytes());
                }
                v
            };
            let block = |kind: u16, body: Vec<u8>| {
                let mut v = kind.to_be_bytes().to_vec();
                v.extend((body.len() as u32).to_be_bytes());
                v.extend(body);
                v
            };
            blocks.push(block(0xC001, utf16(&p.name)));
            for c in &p.colors {
                let mut body = utf16(&c.to_hex());
                body.extend(b"RGB ");
                for ch in [c.0, c.1, c.2] {
                    body.extend((ch as f32 / 255.0).to_bits().to_be_bytes());
                }
                body.extend(2u16.to_be_bytes()); // normal colour
                blocks.push(block(0x0001, body));
            }
            blocks.push(block(0xC002, Vec::new()));
            let mut out = b"ASEF".to_vec();
            out.extend(1u16.to_be_bytes());
            out.extend(0u16.to_be_bytes());
            out.extend((blocks.len() as u32).to_be_bytes());
            for b in blocks {
                out.extend(b);
            }
            out
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_gpl_and_hex() {
        let gpl =
            "GIMP Palette\nName: Test\nColumns: 4\n#\n  0   0   0\tBlack\n255 255 255 White\n";
        let p = parse_any("x", gpl).unwrap();
        assert_eq!(p.name, "Test");
        assert_eq!(p.colors, vec![Rgb(0, 0, 0), Rgb(255, 255, 255)]);
        let p = parse_any("lospec", "0f380f\n306230\n8bac0f\n9bbc0f\n").unwrap();
        assert_eq!(p.colors.len(), 4);
        assert_eq!(p.name, "lospec");
        let p = parse_any("x", "#ff0000, #00ff00").unwrap();
        assert_eq!(p.colors[1], Rgb(0, 255, 0));
        assert!(parse_any("x", "hello world").is_none());
    }

    #[test]
    fn every_format_round_trips() {
        let p = Palette::new(
            "Prova",
            vec![Rgb(0, 0, 0), Rgb(18, 171, 255), Rgb(255, 255, 255)],
        );
        for f in PaletteFormat::ALL {
            let bytes = encode(&p, f);
            let back = parse_bytes("Prova", &bytes).unwrap_or_else(|| panic!("{f:?}"));
            assert_eq!(back.colors, p.colors, "{f:?}");
        }
        let img = gradient_image(&p.colors, 30, 2);
        assert!(from_swatch_image("x", &img).unwrap().colors.len() >= 3);
    }

    #[test]
    fn oklch_round_trip() {
        for c in [
            Rgb(250, 170, 90),
            Rgb(12, 34, 56),
            Rgb(255, 255, 255),
            Rgb(0, 0, 0),
        ] {
            let back = Oklch::from_rgb(c).to_rgb();
            for (a, b) in [(c.0, back.0), (c.1, back.1), (c.2, back.2)] {
                assert!((a as i32 - b as i32).abs() <= 1, "{c:?} → {back:?}");
            }
        }
    }

    #[test]
    fn complementary_is_opposite_hue() {
        let base = Rgb(250, 170, 90);
        let h = harmony(base, Harmony::Complementary);
        assert_eq!(h.len(), 5);
        let d = (Oklch::from_rgb(h[2]).h - Oklch::from_rgb(base).h).rem_euclid(360.0);
        assert!((d - 180.0).abs() < 12.0, "hue difference {d}");
    }

    #[test]
    fn sort_and_gradient() {
        let mut p = Palette::new(
            "t",
            vec![Rgb(255, 255, 255), Rgb(0, 0, 0), Rgb(200, 30, 30)],
        );
        sort_by_lightness(&mut p);
        assert_eq!(p.colors[0], Rgb(0, 0, 0));
        assert_eq!(p.colors[2], Rgb(255, 255, 255));
        let g = gradient_image(&p.colors, 64, 2);
        assert_eq!(g.get(0, 0)[..3], [0, 0, 0]);
        assert_eq!(g.get(63, 1)[..3], [255, 255, 255]);
        let mut q = p.clone();
        shuffle(&mut q, 7);
        assert_eq!(q.colors.len(), 3);
    }
}
