//! Import of presets and projects saved by other dithering apps in the common
//! JSON layout (`type: "…-preset" | "…-project"`): `.preset` files and the
//! `project.json` inside zipped project archives. Only the user's own files are read;
//! nothing from those apps is bundled here.
//!
//! The source parameter scales are not documented, so values are mapped by best
//! guess (e.g. brightness and contrast are 0..=200 with 100 neutral). Everything that
//! has no equivalent is listed in [`Imported::notes`] instead of being dropped silently.

use crate::ascii::{Charset, GlyphColor};
use crate::dither::{DotShape, Kernel, LineAxis, Matrix, ModulationMode, WoodcutStyle};
use crate::effects::{Axis, BlendMode};
use crate::effects::{Effect, Layer};
use crate::project::StillAnimation;
use crate::shapes::{Band, Feather, Layout, Shape, ShapeColor};
use crate::timeline::{Interp, Timeline};
use crate::{Algorithm, Mode, Palette, Rgb, Settings};
use serde_json::Value;

// Format identifiers as written in the files themselves (needed to recognise them).

/// `type` of a preset file.
const PRESET_TYPE: &str = "dither-boy-preset";
/// `type` of a project's `project.json`.
const PROJECT_TYPE: &str = "dither-boy-project";
/// Extension of zipped project archives.
pub const PROJECT_EXT: &str = "ditherboy";
/// Extension of preset files.
pub const PRESET_EXT: &str = "preset";

/// Something that could not be carried over exactly. The app words it in its own
/// language; [`std::fmt::Display`] gives English.
#[derive(Debug, Clone, PartialEq)]
pub enum Note {
    /// A line-modulation style imported as plain line modulation.
    SimpleModulation(String),
    /// An algorithm we don't have: Floyd–Steinberg is used instead.
    UnknownAlgorithm(String),
    /// Custom shapes are stored as images that aren't in the file.
    CustomShapes,
    /// Subtexture uses an image tile: pick a built-in pattern instead.
    Subtexture,
    /// An effect we don't have.
    UnknownEffect(String),
    /// An animated property we can't map.
    UnknownAnimation(String),
    /// Only the first layer of a multi-layer scene is used.
    MultipleLayers,
}

impl std::fmt::Display for Note {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Note::SimpleModulation(s) => write!(f, "«{s}» imported as plain line modulation"),
            Note::UnknownAlgorithm(s) => {
                write!(
                    f,
                    "algorithm «{s}» not available yet: using Floyd–Steinberg"
                )
            }
            Note::CustomShapes => write!(f, "custom shapes: recreate them from images in Shapes"),
            Note::Subtexture => write!(
                f,
                "«Subtexture» uses an image tile: pick a pattern in Effects → Subtexture"
            ),
            Note::UnknownEffect(s) => write!(f, "effect «{s}» not available yet"),
            Note::UnknownAnimation(s) => write!(f, "animation of «{s}» not available yet"),
            Note::MultipleLayers => write!(f, "scene with several layers: only the first is used"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Imported {
    pub name: String,
    pub settings: Settings,
    pub timeline: Timeline,
    pub still_animation: Option<StillAnimation>,
    /// Path of the first image or video layer inside a project archive.
    pub media: Option<String>,
    /// Things that could not be carried over.
    pub notes: Vec<Note>,
}

fn f(v: &Value, k: &str) -> Option<f64> {
    v.get(k).and_then(Value::as_f64)
}

fn b(v: &Value, k: &str) -> bool {
    v.get(k).and_then(Value::as_bool).unwrap_or(false)
}

fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase()
}

/// Source brightness (0..=200, 100 neutral) multiplies like CSS `brightness()`.
fn exposure(v: f64) -> f32 {
    (v / 100.0).clamp(0.0, 4.0) as f32
}

/// Source contrast/saturation (0..=200, 100 neutral) → ours (-1..=1).
fn centred_200(v: f64) -> f32 {
    ((v - 100.0) / 100.0).clamp(-1.0, 1.0) as f32
}

/// Map a value of a source property path to (our JSON pointer, our value).
fn map_property(path: &str, v: f64) -> Option<(&'static str, f64)> {
    Some(match path {
        "adjustments.brightness" => ("/adjustments/exposure", exposure(v) as f64),
        "adjustments.contrast" => ("/adjustments/contrast", centred_200(v) as f64),
        "adjustments.saturation" => ("/adjustments/saturation", centred_200(v) as f64),
        "adjustments.blur" => ("/adjustments/blur", (v / 10.0).round()),
        "adjustments.sharpen" => ("/adjustments/sharpen", v / 100.0),
        "dither.scale" => ("/scale", scale(v) as f64),
        "ascii.characterOffset" => ("/ascii/offset", v),
        // Line diffusion controls; the exact path isn't published, accept both forms.
        p if p.starts_with("dither.") => {
            let key = p
                .trim_start_matches("dither.")
                .trim_start_matches("controls.");
            let ptr = match key {
                "orbOffset" => "/algorithm/orb_offset",
                "orbSize" => "/algorithm/orb_size",
                "orbIntensity" => "/algorithm/orb_intensity",
                "orbRandom" => "/algorithm/orb_random",
                "orbCount" => "/algorithm/orb_count",
                "lineScale" => "/algorithm/line_scale",
                "luminanceThreshold" => "/algorithm/threshold",
                _ => return None,
            };
            (ptr, v)
        }
        "ascii.depth" => ("/ascii/cell", v.clamp(3.0, 48.0)),
        _ => return None,
    })
}

/// Source "scale" (0..=100) → our pixel scale.
fn scale(v: f64) -> u32 {
    (1.0 + v / 12.0).round().clamp(1.0, 32.0) as u32
}

fn algorithm(style: &str, controls: &Value, notes: &mut Vec<Note>) -> Option<Algorithm> {
    let n = norm(style);
    if n.is_empty() || n == "none" {
        return None;
    }
    for k in Kernel::ALL {
        if norm(k.label()) == n {
            return Some(Algorithm::ErrorDiffusion {
                kernel: k,
                serpentine: true,
                strength: 1.0,
            });
        }
    }
    for m in Matrix::ALL {
        let l = norm(m.label());
        if l == n || l.replace("x", "") == n.replace("x", "") {
            return Some(Algorithm::Ordered {
                matrix: m,
                spread: 128.0,
            });
        }
    }
    let ctl = |k: &str| f(controls, k);
    Some(match n.as_str() {
        "beehive" => Algorithm::Beehive {
            cell: ctl("cellSize").unwrap_or(8.0).max(1.0) as f32,
            spread: 160.0,
            lines: ctl("lineScale").unwrap_or(0.0) as f32,
        },
        "riemersma" => Algorithm::Riemersma { strength: 1.0 },
        "ostromoukhov" => Algorithm::Ostromoukhov { strength: 1.0 },
        "modulateddiffuse" | "modulateddiffusex" | "modulateddiffusey" => {
            Algorithm::ModulatedDiffusion {
                kernel: Kernel::FloydSteinberg,
                shape: crate::dither::diffusion::ModShape::Sine,
                period: 12.0,
                angle: if n.ends_with('x') { 0.0 } else { 90.0 },
                strength: ctl("modulationStrength").unwrap_or(3.0) as f32,
            }
        }
        "stuckidiffusionlines" | "stuckilines" => Algorithm::ModulatedDiffusion {
            kernel: Kernel::Stucki,
            shape: crate::dither::diffusion::ModShape::Lines,
            period: ctl("lineSpacing").unwrap_or(5.0) as f32,
            angle: 90.0,
            strength: ctl("modulationStrength").unwrap_or(4.0) as f32,
        },
        "wave" | "wavedither" => Algorithm::Wave {
            matrix: Matrix::Bayer8,
            amplitude: 6.0,
            wavelength: 48.0,
            phase: 0.0,
            spread: 128.0,
        },
        "atkinsonlinemodulation" => Algorithm::AtkinsonLines {
            strength: ctl("modulationStrength").unwrap_or(3.0) as f32,
            bias: ctl("horizontalBias").unwrap_or(5.0) as f32,
            spacing: 4.0,
        },
        "orbdiffusex" | "orbdiffusey" | "orbdiffuse" => {
            let mut a = Algorithm::orb_diffuse(if n.ends_with('x') {
                LineAxis::X
            } else {
                LineAxis::Y
            });
            if let Algorithm::OrbDiffuse {
                line_scale,
                orb_count,
                orb_size,
                orb_intensity,
                orb_random,
                orb_offset,
                orb_direction,
                ..
            } = &mut a
            {
                let set = |v: &mut f32, k: &str| {
                    if let Some(x) = ctl(k) {
                        *v = x as f32;
                    }
                };
                set(line_scale, "lineScale");
                set(orb_size, "orbSize");
                set(orb_intensity, "orbIntensity");
                set(orb_random, "orbRandom");
                set(orb_offset, "orbOffset");
                if let Some(x) = ctl("orbCount") {
                    *orb_count = x.max(0.0) as u32;
                }
                if let Some(x) = controls.get("orbDirection").and_then(Value::as_bool) {
                    *orb_direction = x;
                }
            }
            a
        }
        "contrastawarex" | "contrastawarey" | "contrastaware" => Algorithm::ContrastAware {
            axis: if n.ends_with('x') {
                LineAxis::X
            } else {
                LineAxis::Y
            },
            threshold: 50.0,
            line_scale: ctl("lineScale").unwrap_or(1.0) as f32,
            falloff: 2.6,
        },
        s if s.starts_with("artifactmodulation") => Algorithm::artifact_modulation(),
        "bayer" => Algorithm::Ordered {
            matrix: Matrix::Bayer8,
            spread: 128.0,
        },
        "bluenoise" => Algorithm::Ordered {
            matrix: Matrix::BlueNoise,
            spread: 128.0,
        },
        "threshold" => Algorithm::Threshold,
        "halftone" => Algorithm::Halftone {
            shape: DotShape::Round,
            cell: 8.0,
            angle: 45.0,
        },
        s if s.contains("modulation") => {
            if s != "linemodulation" && s != "modulation" {
                notes.push(Note::SimpleModulation(style.to_string()));
            }
            Algorithm::Modulation {
                mode: ModulationMode::Thickness,
                spacing: 6.0,
                angle: 0.0,
                amplitude: ctl("modulationStrength").map_or(0.4, |v| v / 10.0) as f32,
                frequency: 0.5,
            }
        }
        s if s.contains("woodcut") || s.contains("medieval") => {
            let style = if s.contains("block") {
                WoodcutStyle::Block
            } else if s.contains("contour") {
                WoodcutStyle::Contour
            } else if s.contains("cross") {
                WoodcutStyle::Crosshatch
            } else if s.contains("outline") {
                WoodcutStyle::Outline
            } else {
                WoodcutStyle::Parallel
            };
            Algorithm::Woodcut {
                style,
                spacing: 6.0,
                angle: 30.0,
                smoothing: 1.5,
                tint: false,
            }
        }
        _ => {
            notes.push(Note::UnknownAlgorithm(style.to_string()));
            Algorithm::default()
        }
    })
}

/// Temporal variation settings (`speed` in pattern changes per ten frames of `fps`).
fn temporal_variation(st: &Value, fps: f64) -> Effect {
    let pattern = match st
        .get("pattern")
        .and_then(Value::as_str)
        .map(norm)
        .as_deref()
    {
        Some("bayer" | "ordered") => Matrix::Bayer8,
        Some("noise" | "whitenoise" | "random") => Matrix::WhiteNoise,
        _ => Matrix::BlueNoise,
    };
    Effect::TemporalVariation {
        pattern,
        intensity: f(st, "intensity").unwrap_or(1.0).clamp(0.0, 5.0) as f32,
        speed: (f(st, "speed").unwrap_or(1.0) * 10.0 / fps).clamp(0.0, 4.0) as f32,
        scale: f(st, "scale").unwrap_or(1.0).clamp(1.0, 16.0) as f32,
        frame: 0,
    }
}

fn blend_mode(name: &str) -> BlendMode {
    match norm(name).as_str() {
        "multiply" => BlendMode::Multiply,
        "screen" | "lighten" => BlendMode::Screen,
        "overlay" => BlendMode::Overlay,
        "softlight" | "hardlight" => BlendMode::SoftLight,
        "add" | "lineardodge" => BlendMode::Add,
        "color" | "hue" => BlendMode::Color,
        _ => BlendMode::Normal,
    }
}

fn shape(name: &str) -> Shape {
    match norm(name).as_str() {
        "none" | "empty" | "" => Shape::Empty,
        "dot" | "smalldot" => Shape::Dot,
        "circle" => Shape::Circle,
        "ring" => Shape::Ring,
        "square" => Shape::Square,
        "diamond" => Shape::Diamond,
        "triangle" => Shape::Triangle,
        "cross" | "x" => Shape::Cross,
        "plus" => Shape::Plus,
        "star" => Shape::Star,
        "hline" | "line" | "horizontal" => Shape::HLine,
        "hexagon" | "hex" => Shape::Hexagon,
        "heart" => Shape::Heart,
        "vline" | "vertical" => Shape::VLine,
        "slash" => Shape::Slash,
        "full" | "fill" => Shape::Full,
        _ => Shape::Circle,
    }
}

/// Import a preset or project (the JSON text).
pub fn import(json: &str) -> Result<Imported, String> {
    let root: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let kind = root.get("type").and_then(Value::as_str).unwrap_or("");
    let p = match kind {
        PRESET_TYPE => root.get("preset").ok_or("empty preset")?.clone(),
        PROJECT_TYPE => root.clone(),
        _ => return Err("not a recognised preset or project".into()),
    };
    let mut notes = Vec::new();
    let mut s = Settings::default();
    let name = p
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("Importato")
        .to_string();

    // Palette.
    let cols: Vec<Rgb> = p
        .pointer("/colorPalette/customColors")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .filter_map(Rgb::from_hex)
                .collect()
        })
        .unwrap_or_default();
    if !cols.is_empty() {
        s.palette = Palette::new(name.clone(), cols).with_category("Importata");
    }

    // Dither.
    let dither = p.get("dither").cloned().unwrap_or(Value::Null);
    let style = dither.get("style").and_then(Value::as_str).unwrap_or("");
    let controls = dither.get("controls").cloned().unwrap_or(Value::Null);
    if let Some(a) = algorithm(style, &controls, &mut notes) {
        s.algorithm = a;
    }
    if let Some(v) = f(&dither, "scale") {
        s.scale = scale(v);
    }
    let threshold = f(&dither, "luminanceThreshold").unwrap_or(50.0);

    // Adjustments.
    let adj = p
        .pointer("/effectInstances/adjustments/settings")
        .cloned()
        .unwrap_or(Value::Null);
    if !adj.is_null() && adj.get("enabled").and_then(Value::as_bool) != Some(false) {
        let a = &mut s.adjustments;
        if let Some(v) = f(&adj, "brightness") {
            a.exposure = exposure(v);
        }
        if let Some(v) = f(&adj, "contrast") {
            a.contrast = centred_200(v);
        }
        if let Some(v) = f(&adj, "saturation") {
            a.saturation = centred_200(v);
        }
        if let Some(v) = f(&adj, "midtones").filter(|&v| v != 50.0) {
            a.gamma = 2f32.powf(((v - 50.0) / 50.0) as f32);
        }
        if let Some(v) = f(&adj, "blur") {
            a.blur = (v / 10.0).round() as u32;
        }
        if let Some(v) = f(&adj, "sharpen") {
            a.sharpen = (v / 100.0) as f32;
        }
        // Highlights are 0..=200 with 100 neutral; older presets store an exact 0
        // for "untouched", so 0 is treated as neutral too.
        if let Some(v) = f(&adj, "highlights").filter(|v| *v != 0.0) {
            a.highlights = centred_200(v);
        }
        if let Some(v) = f(&adj, "hue") {
            a.hue = v as f32;
        }
        if let Some(v) = f(&adj, "denoise") {
            a.denoise = (v / 100.0).clamp(0.0, 1.0) as f32;
        }
    }
    // Luminance threshold: higher means darker. Line diffusions have their own.
    match &mut s.algorithm {
        Algorithm::OrbDiffuse { threshold: t, .. }
        | Algorithm::ContrastAware { threshold: t, .. } => *t = threshold as f32,
        _ => {
            s.adjustments.brightness =
                (s.adjustments.brightness - ((threshold - 50.0) / 100.0) as f32).clamp(-1.0, 1.0)
        }
    }

    // ASCII and shapes.
    let ascii = p.get("ascii").cloned().unwrap_or(Value::Null);
    let category = dither.get("category").and_then(Value::as_str).unwrap_or("");
    if b(&ascii, "enabled") || category == "ascii" {
        s.mode = Mode::Ascii;
        if let Some(d) = f(&ascii, "depth") {
            s.ascii.cell = (d as u32).clamp(3, 48);
        }
        let set = ascii
            .get("characterSet")
            .and_then(Value::as_str)
            .unwrap_or("");
        s.ascii.charset = match set {
            x if x.contains("braille") => Charset::Braille,
            x if x.contains("arrow") => Charset::Arrows,
            x if x.contains("geometric") || x.contains("shape") => Charset::Geometric,
            x if x.contains("symbol") || x.contains("unicode") => Charset::Symbols,
            x if x.contains("box") || x.contains("line") => Charset::Lines,
            x if x.contains("medieval") || x.contains("gothic") => Charset::Medieval,
            x if x.contains("letter") || x.contains("alpha") => Charset::Letters,
            x if x.contains("block") => Charset::Blocks,
            x if x.contains("binary") => Charset::Binary,
            x if x.contains("dot") => Charset::Dots,
            x if x.contains("70") || x.contains("detailed") => Charset::Detailed,
            _ => Charset::Standard,
        };
        if let Some(c) = ascii
            .get("customCharset")
            .and_then(Value::as_str)
            .filter(|c| !c.is_empty())
        {
            s.ascii.charset = Charset::Custom;
            s.ascii.custom = c.to_string();
        }
        let color = ascii.get("characterColor").and_then(Value::as_str);
        s.ascii.color = match color {
            Some("palette") => GlyphColor::Palette,
            Some("original") | Some("source") => GlyphColor::Source,
            _ => GlyphColor::Mono,
        };
        if let Some(c) = color.and_then(crate::Rgb::from_hex) {
            s.ascii.foreground = c.to_hex();
        }
        if let Some(c) = ascii
            .get("backgroundColor")
            .and_then(Value::as_str)
            .and_then(crate::Rgb::from_hex)
        {
            s.ascii.background = c.to_hex();
        }
        if let Some(o) = f(&ascii, "characterOffset") {
            s.ascii.offset = o as f32;
        }
    }
    let shapes = p.get("shapes").cloned().unwrap_or(Value::Null);
    if b(&shapes, "enabled") {
        s.mode = Mode::Shapes;
        if let Some(c) = f(&shapes, "cellSize") {
            s.shapes.cell = (c as u32).clamp(3, 96);
        }
        if let Some(bands) = shapes.get("bands").and_then(Value::as_array) {
            s.shapes.bands = bands
                .iter()
                .map(|x| Band {
                    shape: shape(x.get("shape").and_then(Value::as_str).unwrap_or("")),
                    size: (f(x, "size").unwrap_or(100.0) / 100.0) as f32,
                    color: x
                        .get("color")
                        .and_then(Value::as_str)
                        .and_then(Rgb::from_hex)
                        .map(Rgb::to_hex)
                        .unwrap_or_default(),
                })
                .collect();
        }
        if let Some(stops) = shapes.get("stops").and_then(Value::as_array) {
            s.shapes.stops = stops
                .iter()
                .filter_map(Value::as_f64)
                .map(|v| (v / 255.0) as f32)
                .collect();
        }
        if let Some(v) = f(&shapes, "shapeSize") {
            s.shapes.scale = (v / 100.0) as f32;
        }
        s.shapes.feather = (f(&shapes, "feather").unwrap_or(0.0) / 100.0) as f32;
        s.shapes.feather_style = match shapes.get("featherStyle").and_then(Value::as_str) {
            Some("random") | Some("noise") => Feather::Random,
            _ => Feather::Ordered,
        };
        s.shapes.tone = (f(&shapes, "toneScale").unwrap_or(0.0) / 50.0) as f32;
        s.shapes.rotation_jitter = f(&shapes, "rotationJitter").unwrap_or(0.0) as f32;
        s.shapes.layout = match shapes.get("layout").and_then(Value::as_str) {
            Some(l) if l.contains("hex") || l.contains("honey") || l.contains("offset") => {
                Layout::Hex
            }
            _ => Layout::Square,
        };
        s.shapes.crisp = b(&shapes, "crisp");
        s.shapes.color = match shapes.get("colorMode").and_then(Value::as_str) {
            Some("bands") => ShapeColor::Bands,
            Some("palette") => ShapeColor::Palette,
            Some("original") | Some("source") | Some("image") => ShapeColor::Source,
            _ => ShapeColor::Mono,
        };
        if let Some(c) = shapes
            .get("backgroundColor")
            .and_then(Value::as_str)
            .and_then(Rgb::from_hex)
        {
            s.shapes.background = c.to_hex();
        }
        if shapes
            .get("customShapes")
            .and_then(Value::as_array)
            .is_some_and(|a| !a.is_empty())
        {
            notes.push(Note::CustomShapes);
        }
        s.shapes.rotation = f(&shapes, "rotation").unwrap_or(0.0) as f32;
        s.shapes.invert = b(&shapes, "invert");
    }

    // Effects, in pipeline order.
    let order: Vec<String> = p
        .get("pipelineOrder")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    let inst = p.get("effectInstances").cloned().unwrap_or(Value::Null);
    for id in &order {
        let Some(e) = inst.get(id) else { continue };
        let st = e.get("settings").cloned().unwrap_or(Value::Null);
        if st.get("enabled").and_then(Value::as_bool) == Some(false) {
            continue;
        }
        let ty = e.get("type").and_then(Value::as_str).unwrap_or("");
        let label = e.get("label").and_then(Value::as_str).unwrap_or(ty);
        let effect = match ty {
            "adjustments" | "dither" | "halftone" => continue,
            "chromaticEffects" => {
                let ch = |k: &str| ((f(&st, k).unwrap_or(50.0) - 50.0) / 50.0) as f32;
                let d = f(&st, "maxDisplace").unwrap_or(0.0) as f32;
                (d > 0.0).then(|| Effect::ChannelShift {
                    distance: d / 2.0,
                    angle: f(&st, "angle").unwrap_or(0.0) as f32,
                    red: ch("redChannel"),
                    green: ch("greenChannel"),
                    blue: ch("blueChannel"),
                })
            }
            "epsilonGlow" => Some(Effect::EpsilonGlow {
                threshold: (f(&st, "threshold").unwrap_or(25.0) / 100.0) as f32,
                radius: (f(&st, "radius").unwrap_or(25.0) / 6.0).clamp(1.0, 64.0) as u32,
                intensity: (f(&st, "intensity").unwrap_or(500.0) / 500.0) as f32,
                aspect: (f(&st, "aspectRatio").unwrap_or(100.0) / 100.0) as f32,
                angle: f(&st, "direction").unwrap_or(0.0) as f32,
                falloff: (f(&st, "falloff").unwrap_or(10.0) / 100.0) as f32,
            }),
            "neo-glow" | "neoGlow" => Some(Effect::NeoGlow {
                axis: match st.get("axis").and_then(Value::as_str) {
                    Some("vertical") => Axis::Vertical,
                    Some("both") => Axis::Both,
                    _ => Axis::Horizontal,
                },
                length: f(&st, "maxLength").unwrap_or(40.0).clamp(1.0, 2000.0) as u32,
                offset: f(&st, "offset").unwrap_or(0.0) as i32,
                stagger: (f(&st, "stagger").unwrap_or(0.0) / 100.0) as f32,
                gleam: {
                    let g = f(&st, "gloomGleam").unwrap_or(50.0) / 100.0;
                    let i = f(&st, "intensity").unwrap_or(100.0) / 100.0;
                    (g * i).clamp(-1.0, 1.0) as f32
                },
                falloff: (f(&st, "falloff").unwrap_or(10.0) / 100.0) as f32,
                seed: 1,
            }),
            "tint" => Some(Effect::Tint {
                color: st
                    .get("color")
                    .and_then(Value::as_str)
                    .and_then(Rgb::from_hex)
                    .map(Rgb::to_hex)
                    .unwrap_or_else(|| "#ff0000".into()),
                blend: blend_mode(st.get("blendMode").and_then(Value::as_str).unwrap_or("")),
                opacity: (f(&st, "opacity").unwrap_or(50.0) / 100.0) as f32,
            }),
            "lens-curve" | "lensCurve" => {
                let k = (f(&st, "fov").unwrap_or(0.0) / 100.0) as f32;
                Some(Effect::LensCurve {
                    strength: if b(&st, "reverse") { -k } else { k },
                    zoom: (f(&st, "scale").unwrap_or(100.0) / 100.0) as f32,
                    center_x: (0.5 + f(&st, "centerX").unwrap_or(0.0) / 100.0) as f32,
                    center_y: (0.5 + f(&st, "centerY").unwrap_or(0.0) / 100.0) as f32,
                    axis: match st.get("orientation").and_then(Value::as_str) {
                        Some("horizontal") => Axis::Horizontal,
                        Some("vertical") => Axis::Vertical,
                        _ => Axis::Both,
                    },
                })
            }
            "postProcessing" => {
                let a = &mut s.adjustments;
                if b(&st, "invert") {
                    a.invert = !a.invert;
                }
                if let Some(v) = f(&st, "hue").filter(|v| *v != 0.0) {
                    a.hue += v as f32;
                }
                if let Some(v) = f(&st, "denoise").filter(|v| *v > 0.0) {
                    a.denoise = a.denoise.max((v / 100.0) as f32);
                }
                if let Some(v) = f(&st, "vignette").filter(|v| *v > 0.0) {
                    s.effects.push(Layer::new(Effect::Vignette {
                        amount: (v / 100.0) as f32,
                        size: 0.45,
                        softness: 0.6,
                    }));
                }
                if let Some(v) = f(&st, "grain").filter(|v| *v > 0.0) {
                    s.effects.push(Layer::new(Effect::Grain {
                        amount: (v / 200.0) as f32,
                        size: 1.5,
                        monochrome: st.get("grainType").and_then(Value::as_str) != Some("color"),
                        seed: 1,
                    }));
                }
                continue;
            }
            "temporalVariation" => Some(temporal_variation(&st, 30.0)),
            "subtexture" => {
                notes.push(Note::Subtexture);
                continue;
            }
            "jpegGlitch" => {
                let amt = |k: &str| -> f32 {
                    if st
                        .pointer(&format!("/{k}/enabled"))
                        .and_then(Value::as_bool)
                        == Some(true)
                    {
                        (st.pointer(&format!("/{k}/amount"))
                            .and_then(Value::as_f64)
                            .unwrap_or(0.0)
                            / 100.0) as f32
                    } else {
                        0.0
                    }
                };
                let e = Effect::JpegGlitch {
                    quality: 30.0,
                    corruption: 0.0,
                    seed: 1,
                    block_shift: amt("blockShift"),
                    channel_swap: amt("channelSwap"),
                    scanline_offset: amt("scanlineOffset"),
                    block_scramble: amt("blockScramble"),
                    interlace: amt("interlaceCorruption"),
                };
                let any = matches!(&e, Effect::JpegGlitch { block_shift, channel_swap, scanline_offset, block_scramble, interlace, .. }
                    if block_shift + channel_swap + scanline_offset + block_scramble + interlace > 0.0);
                any.then_some(e)
            }
            // Names seen in tutorials; settings are not published, so defaults are used.
            "waveform" | "waveformGlitch" => Effect::all()
                .into_iter()
                .find(|e| matches!(e, Effect::Waveform { .. })),
            "scanlines" | "crt" => Effect::all()
                .into_iter()
                .find(|e| matches!(e, Effect::Scanlines { .. })),
            "vhs" | "vhsTracking" => Effect::all()
                .into_iter()
                .find(|e| matches!(e, Effect::Vhs { .. })),
            "paint" | "painted" | "mixedMedia" => Effect::all()
                .into_iter()
                .find(|e| matches!(e, Effect::Paint { .. })),
            _ => None,
        };
        match effect {
            Some(e) => s.effects.push(Layer::new(e)),
            None => notes.push(Note::UnknownEffect(label.to_string())),
        }
    }

    // Animation (projects).
    let mut timeline = Timeline::default();
    let cfg = p.get("animationConfig").cloned().unwrap_or(Value::Null);
    let fps = f(&cfg, "fps").unwrap_or(30.0).max(1.0);
    let duration = f(&cfg, "duration").unwrap_or(5.0).max(0.1);
    if let Some(layers) = p.get("animationLayers").and_then(Value::as_array) {
        for l in layers {
            let path = l.get("propertyPath").and_then(Value::as_str).unwrap_or("");
            let (Some(from), Some(to), Some(t0), Some(t1)) = (
                f(l, "fromValue"),
                f(l, "toValue"),
                f(l, "startTime"),
                f(l, "endTime"),
            ) else {
                continue;
            };
            match (map_property(path, from), map_property(path, to)) {
                (Some((ptr, a)), Some((_, z))) => {
                    let tr = timeline.track_mut(ptr);
                    tr.set((t0 * fps).round() as u32, a);
                    tr.set((t1 * fps).round() as u32, z);
                    if l.get("easing").and_then(Value::as_str) == Some("linear") {
                        timeline.interp = Interp::Linear;
                    }
                }
                _ => notes.push(Note::UnknownAnimation(path.to_string())),
            }
        }
    }
    // Projects keep the temporal variation outside the pipeline order: use their fps.
    let has_temporal = s
        .effects
        .iter()
        .any(|l| matches!(l.effect, Effect::TemporalVariation { .. }));
    let temporal = inst
        .as_object()
        .into_iter()
        .flat_map(|m| m.values())
        .find(|e| e.get("type").and_then(Value::as_str) == Some("temporalVariation"));
    if let (false, Some(t)) = (has_temporal, temporal) {
        let st = t.get("settings").cloned().unwrap_or(Value::Null);
        if st.get("enabled").and_then(Value::as_bool) == Some(true) {
            s.effects.push(Layer::new(temporal_variation(&st, fps)));
        }
    }
    let still_animation = (kind == PROJECT_TYPE
        && p.get("isImageAnimationMode").and_then(Value::as_bool) == Some(true))
    .then_some(StillAnimation { duration, fps });
    let media = p
        .pointer("/scene/layers")
        .and_then(Value::as_array)
        .and_then(|a| {
            a.iter()
                .filter(|l| l.get("enabled").and_then(Value::as_bool) != Some(false))
                .find_map(|l| l.get("sourceUrl").and_then(Value::as_str).map(String::from))
        })
        // Only paths inside the archive: no absolute paths or `..`.
        .filter(|m| {
            std::path::Path::new(m)
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)))
        });
    if p.pointer("/scene/layers")
        .and_then(Value::as_array)
        .is_some_and(|a| a.len() > 1)
    {
        notes.push(Note::MultipleLayers);
    }
    if p.get("halftone").is_some_and(|h| b(h, "enabled")) {
        s.algorithm = Algorithm::Halftone {
            shape: DotShape::Round,
            cell: p
                .pointer("/halftone/cellSize")
                .and_then(Value::as_f64)
                .unwrap_or(10.0) as f32,
            angle: p
                .pointer("/halftone/grayAngle")
                .and_then(Value::as_f64)
                .unwrap_or(45.0) as f32,
        };
    }
    Ok(Imported {
        name,
        settings: s,
        timeline,
        still_animation,
        media,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRESET: &str = r##"{"type":"dither-boy-preset","version":"1.0","preset":{
      "name":"Glitchy","colorPalette":{"customColors":["#000000","#0055ff"]},
      "dither":{"category":"all","style":"beehive","scale":49,"luminanceThreshold":60,
        "controls":{"cellSize":4,"lineScale":13}},
      "effectInstances":{
        "adjustments":{"type":"adjustments","settings":{"enabled":true,"brightness":56,"contrast":91,"saturation":90,"midtones":34,"highlights":0}},
        "dither-style":{"type":"dither","settings":{"enabled":true}},
        "epsilon-glow-1":{"type":"epsilonGlow","label":"Epsilon Glow","settings":{"enabled":true,"threshold":1,"radius":200,"intensity":1000}},
        "lens":{"type":"lens-curve","label":"Lens Curve","settings":{"enabled":true}}},
      "pipelineOrder":["adjustments","dither-style","epsilon-glow-1","lens"]}}"##;

    #[test]
    fn imports_a_preset() {
        let i = import(PRESET).unwrap();
        assert_eq!(i.name, "Glitchy");
        assert_eq!(
            i.settings.palette.colors,
            vec![Rgb(0, 0, 0), Rgb(0, 0x55, 0xff)]
        );
        assert!(matches!(i.settings.algorithm, Algorithm::Beehive { cell, .. } if cell == 4.0));
        assert_eq!(i.settings.scale, 5);
        assert!((i.settings.adjustments.exposure - 0.56).abs() < 1e-4);
        assert!((i.settings.adjustments.brightness - (-0.1)).abs() < 1e-4);
        assert_eq!(i.settings.effects.len(), 2);
        assert!(matches!(
            i.settings.effects[0].effect,
            Effect::EpsilonGlow { .. }
        ));
        assert!(matches!(
            i.settings.effects[1].effect,
            Effect::LensCurve { .. }
        ));
        assert!(i.notes.is_empty(), "{:?}", i.notes);
        assert!(i.still_animation.is_none());
    }

    #[test]
    fn imports_an_animated_ascii_project() {
        let json = r##"{"type":"dither-boy-project","name":"Reveal","isImageAnimationMode":true,
          "colorPalette":{"customColors":["#000000","#7BFF00","#999999"]},
          "dither":{"category":"ascii","style":"none","scale":45,"luminanceThreshold":50},
          "ascii":{"enabled":true,"depth":8,"characterSet":"classic_ascii_10","characterColor":"palette"},
          "effectInstances":{},"pipelineOrder":[],
          "animationLayers":[
            {"propertyPath":"adjustments.brightness","fromValue":0,"toValue":200,"startTime":0,"endTime":5,"easing":"linear"},
            {"propertyPath":"adjustments.brightness","fromValue":200,"toValue":183,"startTime":5,"endTime":10,"easing":"linear"}],
          "animationConfig":{"duration":10,"fps":30},
          "scene":{"layers":[{"enabled":true,"sourceUrl":"media/a.jpg"}]}}"##;
        let i = import(json).unwrap();
        assert_eq!(i.settings.mode, Mode::Ascii);
        assert_eq!(i.settings.ascii.cell, 8);
        assert_eq!(i.settings.ascii.color, GlyphColor::Palette);
        assert_eq!(
            i.still_animation,
            Some(StillAnimation {
                duration: 10.0,
                fps: 30.0
            })
        );
        assert_eq!(i.media.as_deref(), Some("media/a.jpg"));
        let t = i.timeline.track("/adjustments/exposure").unwrap();
        assert_eq!(t.keys.len(), 3);
        assert_eq!(t.value_at(0.0, Interp::Linear), Some(0.0));
        assert_eq!(t.value_at(150.0, Interp::Linear), Some(2.0));
        assert!((t.value_at(300.0, Interp::Linear).unwrap() - 1.83).abs() < 1e-6);
        assert!(import("{\"type\":\"other\"}").is_err());
    }

    #[test]
    fn imports_orbs_with_temporal_variation_and_floating_orbs() {
        let json = r##"{"type":"dither-boy-project","name":"Orbs",
          "colorPalette":{"customColors":["#000000","#0062FF"]},
          "dither":{"category":"special","style":"orb-diffuse-y","scale":49,"luminanceThreshold":60,
            "controls":{"lineScale":1,"orbCount":50,"orbSize":10,"orbIntensity":20,"orbRandom":50,"orbOffset":0,"orbDirection":false}},
          "effectInstances":{"tv":{"type":"temporalVariation","settings":{"enabled":true,"pattern":"blueNoise","intensity":1.8,"speed":0.9}}},
          "pipelineOrder":[],
          "animationLayers":[{"propertyPath":"dither.orbOffset","fromValue":-30,"toValue":0,"startTime":0,"endTime":5,"easing":"linear"}],
          "animationConfig":{"duration":5,"fps":30}}"##;
        let i = import(json).unwrap();
        match &i.settings.algorithm {
            Algorithm::OrbDiffuse {
                axis,
                threshold,
                orb_count,
                orb_random,
                ..
            } => {
                assert_eq!(*axis, LineAxis::Y);
                assert_eq!((*threshold, *orb_count, *orb_random), (60.0, 50, 50.0));
            }
            a => panic!("{a:?}"),
        }
        assert_eq!(i.settings.adjustments.brightness, 0.0);
        assert!(matches!(
            i.settings.effects[0].effect,
            Effect::TemporalVariation { pattern: Matrix::BlueNoise, intensity, .. } if intensity == 1.8
        ));
        let t = i.timeline.track("/algorithm/orb_offset").unwrap();
        assert_eq!(t.value_at(75.0, Interp::Linear), Some(-15.0));
        // The frame reaches the effect, and the offset the algorithm.
        let s = i.timeline.settings_at(&i.settings, 75);
        assert!(matches!(
            s.effects[0].effect,
            Effect::TemporalVariation { frame: 75, .. }
        ));
        assert!(
            matches!(s.algorithm, Algorithm::OrbDiffuse { orb_offset, .. } if orb_offset == -15.0)
        );
    }
}
