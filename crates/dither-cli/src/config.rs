//! Turning a preset or project file, plus command-line overrides, into [`Settings`].

use crate::{usage, Failure, Res};
use dither_core::compat;
use dither_core::palette_edit::{from_swatch_image, parse_bytes};
use dither_core::project::{Project, SourceKind, StillAnimation};
use dither_core::timeline::Timeline;
use dither_core::{io, preset::Preset, Algorithm, Palette, Settings};
use serde_json::Value;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Everything a preset or project file carries.
#[derive(Default)]
pub struct Loaded {
    pub settings: Settings,
    pub timeline: Timeline,
    pub still: Option<StillAnimation>,
    /// Source image named by a project, resolved against the project file.
    pub source: Option<PathBuf>,
    pub video: bool,
    /// What could not be carried over from another app's file.
    pub notes: Vec<String>,
}

/// Read `.dforge` projects, Dither Forge preset JSON, and presets or zipped projects
/// from other apps (detected by content, not by extension).
pub fn load(path: &Path) -> Res<Loaded> {
    let bytes = std::fs::read(path)
        .map_err(|e| Failure::Run(format!("cannot read {}: {e}", path.display())))?;
    let wrap = |e: String| Failure::Run(format!("{}: {e}", path.display()));
    if bytes.starts_with(b"PK\x03\x04") {
        let (json, root) = unpack_project(path).map_err(wrap)?;
        return from_import(&json, Some(&root)).map_err(wrap);
    }
    let text = String::from_utf8(bytes).map_err(|_| wrap("not a text file".into()))?;
    let value: Value =
        serde_json::from_str(&text).map_err(|e| wrap(format!("invalid JSON: {e}")))?;
    match value.get("format").and_then(Value::as_str) {
        Some(dither_core::project::FORMAT) => {
            let p = Project::from_json(&text).map_err(wrap)?;
            let dir = path.parent().unwrap_or(Path::new(""));
            Ok(Loaded {
                source: p.source.as_deref().map(|s| dir.join(s)),
                video: p.source_kind == SourceKind::Video,
                settings: p.settings,
                timeline: p.timeline,
                still: p.still_animation,
                notes: Vec::new(),
            })
        }
        Some(dither_core::preset::FORMAT) => Ok(Loaded {
            settings: Preset::from_json(&text).map_err(wrap)?.settings,
            ..Default::default()
        }),
        _ => from_import(&text, None).map_err(wrap),
    }
}

fn from_import(json: &str, media_root: Option<&Path>) -> Result<Loaded, String> {
    let imp = compat::import(json)?;
    Ok(Loaded {
        settings: imp.settings,
        timeline: imp.timeline,
        still: imp.still_animation,
        source: imp.media.as_deref().zip(media_root).map(|(m, r)| r.join(m)),
        video: false,
        notes: imp.notes.iter().map(|n| n.to_string()).collect(),
    })
}

/// Extract `project.json` and the media of a zipped project into a temporary folder.
fn unpack_project(path: &Path) -> Result<(String, PathBuf), String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("invalid archive: {e}"))?;
    let root = std::env::temp_dir().join(format!("dither-forge-cli-{}", std::process::id()));
    let mut json = None;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = entry.enclosed_name() else {
            continue;
        };
        if entry.is_dir() {
            continue;
        }
        if rel == Path::new("project.json") {
            let mut s = String::new();
            entry.read_to_string(&mut s).map_err(|e| e.to_string())?;
            json = Some(s);
        } else if rel.starts_with("media") {
            let out = root.join(&rel);
            std::fs::create_dir_all(out.parent().unwrap_or(&root)).map_err(|e| e.to_string())?;
            let mut f = std::fs::File::create(&out).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut f).map_err(|e| e.to_string())?;
        }
    }
    json.map(|j| (j, root))
        .ok_or_else(|| "project.json missing from the archive".into())
}

/// A settings patch: JSON text, or `@file` to read it from a file.
pub fn read_patch(arg: &str) -> Res<Value> {
    let text = match arg.strip_prefix('@') {
        Some(file) => std::fs::read_to_string(file)
            .map_err(|e| Failure::Usage(format!("cannot read {file}: {e}")))?,
        None => arg.to_string(),
    };
    match serde_json::from_str::<Value>(&text) {
        Ok(v @ Value::Object(_)) => Ok(v),
        Ok(_) => usage("--settings must be a JSON object"),
        Err(e) => usage(format!("--settings is not valid JSON: {e}")),
    }
}

/// Recursive merge: objects merge key by key, everything else (arrays included) is replaced.
fn merge(base: &mut Value, patch: Value) {
    match (base, patch) {
        (Value::Object(b), Value::Object(p)) => {
            for (k, v) in p {
                merge(b.entry(k).or_insert(Value::Null), v);
            }
        }
        (b, p) => *b = p,
    }
}

/// Settings plus the command-line overrides, applied in a fixed order: `--settings`
/// patches, then the shortcut options, then `--set` paths.
pub struct Overrides<'a> {
    pub patches: Vec<Value>,
    pub algorithm: Option<&'a str>,
    pub palette: Option<&'a str>,
    pub scale: Option<&'a str>,
    pub mode: Option<&'a str>,
    pub sets: Vec<&'a str>,
}

pub fn apply(base: &Settings, o: Overrides) -> Res<Settings> {
    let mut v = serde_json::to_value(base).expect("settings are serialisable");
    for patch in o.patches {
        merge(&mut v, patch);
    }
    if let Some(a) = o.algorithm {
        v["algorithm"] = serde_json::to_value(algorithm(a)?).expect("algorithm serialises");
    }
    if let Some(p) = o.palette {
        v["palette"] = serde_json::to_value(palette(p)?).expect("palette serialises");
    }
    if let Some(s) = o.scale {
        let n: u32 = s.parse().ok().filter(|&n| n >= 1).ok_or_else(|| {
            Failure::Usage(format!("--scale must be a whole number ≥ 1, got «{s}»"))
        })?;
        v["scale"] = n.into();
    }
    if let Some(m) = o.mode {
        let modes = ["Dither", "Ascii", "Shapes", "Clean"];
        let name = modes
            .iter()
            .find(|x| x.eq_ignore_ascii_case(m))
            .ok_or_else(|| {
                Failure::Usage(format!(
                    "--mode must be one of dither, ascii, shapes, clean, got «{m}»"
                ))
            })?;
        v["mode"] = (*name).into();
    }
    for s in o.sets {
        let Some((path, raw)) = s.split_once('=') else {
            return usage(format!("--set expects /path=value, got «{s}»"));
        };
        let value = serde_json::from_str(raw).unwrap_or_else(|_| Value::String(raw.to_string()));
        match v.pointer_mut(path) {
            Some(slot) => *slot = value,
            None => {
                return usage(format!(
                    "--set: no setting at «{path}» (see `dither-forge-cli defaults`; algorithm and effect parameters exist only for the current algorithm and effects)"
                ))
            }
        }
    }
    serde_json::from_value(v).map_err(|e| Failure::Usage(format!("invalid settings: {e}")))
}

fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// One of `items` by name: exact, otherwise a unique prefix, otherwise a unique substring.
fn find_named<'a, T>(
    items: &'a [T],
    name: &str,
    label: impl Fn(&T) -> String,
    what: &str,
) -> Res<&'a T> {
    let want = norm(name);
    let labels: Vec<String> = items.iter().map(|i| norm(&label(i))).collect();
    for matches in [
        |l: &str, w: &str| l == w,
        |l: &str, w: &str| l.starts_with(w),
        |l: &str, w: &str| l.contains(w),
    ] {
        let hits: Vec<usize> = (0..items.len())
            .filter(|&i| matches(&labels[i], &want))
            .collect();
        match hits.as_slice() {
            [] => continue,
            [i] => return Ok(&items[*i]),
            // "floyd" is a prefix of both "Floyd–Steinberg" and its variants: take the base one.
            many if shortest_is_prefix_of_all(many, &labels) => {
                let best = many
                    .iter()
                    .min_by_key(|&&i| labels[i].len())
                    .expect("non-empty");
                return Ok(&items[*best]);
            }
            many => {
                let names: Vec<String> = many.iter().take(8).map(|&i| label(&items[i])).collect();
                return usage(format!(
                    "{what} «{name}» is ambiguous: {}",
                    names.join(", ")
                ));
            }
        }
    }
    usage(format!(
        "unknown {what} «{name}» (see `dither-forge-cli list`)"
    ))
}

fn shortest_is_prefix_of_all(hits: &[usize], labels: &[String]) -> bool {
    let shortest = hits.iter().map(|&i| &labels[i]).min_by_key(|l| l.len());
    shortest.is_some_and(|s| hits.iter().all(|&i| labels[i].starts_with(s.as_str())))
}

/// An algorithm by label (`"floyd"`, `"Bayer 8x8"`), or as JSON (`{"type":"Threshold"}`).
pub fn algorithm(arg: &str) -> Res<Algorithm> {
    if arg.trim_start().starts_with('{') {
        return serde_json::from_str(arg)
            .map_err(|e| Failure::Usage(format!("invalid algorithm JSON: {e}")));
    }
    let all = Algorithm::all();
    find_named(&all, arg, |a| a.label(), "algorithm").cloned()
}

/// A built-in palette by name, or a palette file (JSON, GPL, ASE, PAL, hex, swatch PNG).
pub fn palette(arg: &str) -> Res<Palette> {
    let path = Path::new(arg);
    if path.is_file() {
        let name = path
            .file_stem()
            .map_or_else(|| "palette".into(), |s| s.to_string_lossy().into_owned());
        let found = if io::has_ext(path, &["png"]) {
            io::load(path)
                .ok()
                .and_then(|img| from_swatch_image(&name, &img))
        } else {
            std::fs::read(path)
                .ok()
                .and_then(|b| parse_bytes(&name, &b))
        };
        return found.ok_or_else(|| Failure::Usage(format!("no colours found in {arg}")));
    }
    let all = Palette::builtins();
    find_named(&all, arg, |p| p.name.clone(), "palette").cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_overrides() -> Overrides<'static> {
        Overrides {
            patches: vec![],
            algorithm: None,
            palette: None,
            scale: None,
            mode: None,
            sets: vec![],
        }
    }

    #[test]
    fn merges_patch_and_set() {
        let base = Settings::default();
        let s = apply(
            &base,
            Overrides {
                patches: vec![serde_json::json!({"scale": 3, "adjustments": {"contrast": 0.5}})],
                sets: vec!["/adjustments/hue=40", "/scale=4"],
                ..no_overrides()
            },
        )
        .unwrap_or_else(|_| panic!());
        assert_eq!(s.scale, 4);
        assert_eq!(s.adjustments.contrast, 0.5);
        assert_eq!(s.adjustments.hue, 40.0);
    }

    #[test]
    fn rejects_unknown_paths_and_bad_values() {
        let base = Settings::default();
        assert!(apply(
            &base,
            Overrides {
                sets: vec!["/nope=1"],
                ..no_overrides()
            }
        )
        .is_err());
        assert!(apply(
            &base,
            Overrides {
                sets: vec!["/scale=\"big\""],
                ..no_overrides()
            }
        )
        .is_err());
        assert!(apply(
            &base,
            Overrides {
                scale: Some("0"),
                ..no_overrides()
            }
        )
        .is_err());
        assert!(apply(
            &base,
            Overrides {
                mode: Some("x"),
                ..no_overrides()
            }
        )
        .is_err());
    }

    #[test]
    fn finds_algorithms_and_palettes_by_name() {
        assert!(matches!(algorithm("threshold"), Ok(Algorithm::Threshold)));
        assert!(algorithm("floyd").is_ok());
        assert!(algorithm("zzzz").is_err());
        assert!(algorithm(r#"{"type":"Threshold"}"#).is_ok());
        assert_eq!(palette("amber").unwrap_or_else(|_| panic!()).name, "Amber");
    }
}
