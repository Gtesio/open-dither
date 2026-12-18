//! `process`: dither images (or frames of a project's animation) and write the results.

use crate::args::Args;
use crate::config::{self, Loaded, Overrides};
use crate::{usage, Failure, Res};
use dither_core::export::{svg_of, SvgColors};
use dither_core::io;
use dither_core::{ascii_art, Effect, Interpolation, Layer, Settings};
use serde_json::json;
use std::path::{Path, PathBuf};

pub const VALUED: &[&str] = &[
    "lut",
    "lut-intensity",
    "output",
    "preset",
    "settings",
    "algorithm",
    "palette",
    "scale",
    "mode",
    "set",
    "format",
    "frame",
    "frames",
];
pub const ALIASES: &[(&str, &str)] = &[
    ("-o", "output"),
    ("-p", "preset"),
    ("-s", "settings"),
    ("-a", "algorithm"),
    ("-f", "format"),
    ("-q", "quiet"),
];

#[derive(Clone, Copy, PartialEq)]
enum Format {
    Png,
    Jpg,
    Svg,
    Txt,
}

impl Format {
    fn parse(s: &str) -> Option<Format> {
        match s.to_ascii_lowercase().as_str() {
            "png" => Some(Format::Png),
            "jpg" | "jpeg" => Some(Format::Jpg),
            "svg" => Some(Format::Svg),
            "txt" => Some(Format::Txt),
            _ => None,
        }
    }
    fn ext(self) -> &'static str {
        match self {
            Format::Png => "png",
            Format::Jpg => "jpg",
            Format::Svg => "svg",
            Format::Txt => "txt",
        }
    }
}

/// Settings from `--preset`, `--settings`, the shortcut options, `--set` and `--lut`.
pub fn build_settings(args: &Args) -> Res<(Loaded, Settings)> {
    let loaded = match args.value("preset") {
        Some(p) => config::load(Path::new(p))?,
        None => Loaded::default(),
    };
    if !args.flag("quiet") {
        for n in &loaded.notes {
            eprintln!("note: {n}");
        }
    }
    let patches = args
        .values("settings")
        .into_iter()
        .map(config::read_patch)
        .collect::<Res<Vec<_>>>()?;
    let mut settings = config::apply(
        &loaded.settings,
        Overrides {
            patches,
            algorithm: args.value("algorithm"),
            palette: args.value("palette"),
            scale: args.value("scale"),
            mode: args.value("mode"),
            sets: args.values("set"),
        },
    )?;

    let intensity = match args.value("lut-intensity") {
        Some(v) => v
            .parse::<f32>()
            .ok()
            .filter(|v| (0.0..=1.0).contains(v))
            .ok_or_else(|| Failure::Usage(format!("--lut-intensity must be 0..1, got «{v}»")))?,
        None => 1.0,
    };
    for path in args.values("lut") {
        let lut =
            dither_core::lut::load_file(path).map_err(|e| Failure::Usage(format!("--lut: {e}")))?;
        settings.effects.push(Layer::new(Effect::Lut {
            lut,
            intensity,
            interpolation: Interpolation::default(),
        }));
    }
    Ok((loaded, settings))
}

/// Runs the command; `Ok(false)` when some file failed.
pub fn run(raw: &[String]) -> Res<bool> {
    let args = Args::parse(raw, VALUED, &["json", "quiet"], ALIASES)?;
    let (loaded, settings) = build_settings(&args)?;
    let quiet = args.flag("quiet");

    let inputs = inputs(&args.positional, &loaded)?;
    let frames = frames(&args, &loaded)?;
    let out = Output::plan(&args, &inputs, frames.numbered)?;

    let mut results = Vec::new();
    for input in &inputs {
        let clash = inputs
            .iter()
            .filter(|p| p.file_stem() == input.file_stem())
            .count()
            > 1;
        let r = render_input(input, clash, &settings, &loaded, &frames, &out);
        if !quiet && !args.flag("json") {
            match &r {
                Ok(files) => files
                    .iter()
                    .for_each(|f| println!("ok {} -> {}", input.display(), f.display())),
                Err(e) => eprintln!("failed {}: {e}", input.display()),
            }
        }
        results.push((input, r));
    }
    let all_ok = results.iter().all(|(_, r)| r.is_ok());
    if args.flag("json") {
        let list: Vec<_> = results
            .iter()
            .map(|(i, r)| match r {
                Ok(files) => json!({"input": i, "status": "ok", "outputs": files}),
                Err(e) => json!({"input": i, "status": "error", "error": e}),
            })
            .collect();
        let report = json!({"ok": all_ok, "results": list});
        println!(
            "{}",
            serde_json::to_string_pretty(&report).expect("report serialises")
        );
    }
    Ok(all_ok)
}

/// Input files: files as given, folders expanded to their images, or the project's source.
fn inputs(given: &[String], loaded: &Loaded) -> Res<Vec<PathBuf>> {
    if loaded.video {
        return Err(Failure::Run(
            "this project's source is a video; the CLI handles images only (extract frames with ffmpeg first)".into(),
        ));
    }
    if given.is_empty() {
        return match &loaded.source {
            Some(s) => Ok(vec![s.clone()]),
            None => usage("no input: give image files or folders (or a --preset project that names its source)"),
        };
    }
    let mut v = Vec::new();
    for g in given {
        let p = PathBuf::from(g);
        if p.is_dir() {
            let found = io::list_images(&p).map_err(|e| Failure::Run(format!("{g}: {e}")))?;
            if found.is_empty() {
                return Err(Failure::Run(format!("no PNG or JPG files in {g}")));
            }
            v.extend(found);
        } else if p.is_file() {
            v.push(p);
        } else {
            return usage(format!("input «{g}» does not exist"));
        }
    }
    Ok(v)
}

struct Frames {
    list: Vec<u32>,
    /// Several frames per input: file names get a frame number.
    numbered: bool,
}

fn frames(args: &Args, loaded: &Loaded) -> Res<Frames> {
    if let Some(spec) = args.value("frames") {
        let (a, b) = match spec {
            "all" => match loaded.still {
                Some(s) => (0, s.frames() - 1),
                None => return usage("--frames all needs a project with a still-image animation; give START-END instead"),
            },
            _ => spec
                .split_once('-')
                .and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))
                .filter(|(a, b)| a <= b)
                .ok_or_else(|| Failure::Usage(format!("--frames expects START-END or all, got «{spec}»")))?,
        };
        return Ok(Frames {
            list: (a..=b).collect(),
            numbered: true,
        });
    }
    let n = match args.value("frame") {
        Some(f) => f
            .parse()
            .map_err(|_| Failure::Usage(format!("--frame expects a frame number, got «{f}»")))?,
        None => 0,
    };
    Ok(Frames {
        list: vec![n],
        numbered: false,
    })
}

/// Where results go.
struct Output {
    dir: Option<PathBuf>,
    /// Exact file name, for one input and one frame.
    file: Option<PathBuf>,
    format: Option<Format>,
}

impl Output {
    fn plan(args: &Args, inputs: &[PathBuf], numbered: bool) -> Res<Output> {
        let target = args.value("output").map(PathBuf::from);
        let explicit = match args.value("format") {
            Some(f) => Some(Format::parse(f).ok_or_else(|| {
                Failure::Usage(format!("--format must be png, jpg, svg or txt, got «{f}»"))
            })?),
            None => None,
        };
        let is_file = target.as_ref().is_some_and(|t| {
            !t.is_dir() && t.extension().is_some() && inputs.len() == 1 && !numbered
        });
        let from_ext = target
            .as_ref()
            .filter(|_| is_file)
            .and_then(|t| Format::parse(&t.extension()?.to_string_lossy()));
        if is_file && explicit.is_none() && from_ext.is_none() {
            return usage("output file extension must be png, jpg, svg or txt (or pass --format)");
        }
        Ok(Output {
            file: target.clone().filter(|_| is_file),
            dir: target.filter(|_| !is_file),
            format: explicit.or(from_ext),
        })
    }

    fn path(&self, input: &Path, clash: bool, frame: Option<u32>, fmt: Format) -> PathBuf {
        if let Some(f) = &self.file {
            return f.clone();
        }
        let mut stem = input
            .file_stem()
            .map_or_else(|| "image".into(), |s| s.to_string_lossy().into_owned());
        if clash {
            let ext = input.extension().unwrap_or_default().to_string_lossy();
            stem = format!("{stem}-{ext}");
        }
        let name = match frame {
            Some(n) => format!("{stem}-dithered-{n:04}.{}", fmt.ext()),
            None => format!("{stem}-dithered.{}", fmt.ext()),
        };
        match &self.dir {
            Some(d) => d.join(name),
            None => input.with_file_name(name),
        }
    }
}

fn render_input(
    input: &Path,
    clash: bool,
    base: &Settings,
    loaded: &Loaded,
    frames: &Frames,
    out: &Output,
) -> Result<Vec<PathBuf>, String> {
    let img = io::load(input).map_err(|e| e.to_string())?;
    let fmt = out.format.unwrap_or(Format::Png);
    if let Some(d) = &out.dir {
        std::fs::create_dir_all(d).map_err(|e| format!("cannot create {}: {e}", d.display()))?;
    }
    let mut written = Vec::new();
    for &frame in &frames.list {
        let path = out.path(input, clash, frames.numbered.then_some(frame), fmt);
        let s = loaded.timeline.settings_at(base, frame);
        match fmt {
            Format::Png | Format::Jpg => {
                let result = loaded.timeline.process_frame(&img, base, frame);
                io::save(&result, &path).map_err(|e| e.to_string())?;
            }
            Format::Svg => std::fs::write(&path, svg_of(&img, &s, SvgColors::All))
                .map_err(|e| e.to_string())?,
            Format::Txt => {
                std::fs::write(&path, ascii_art(&img, &s).to_text()).map_err(|e| e.to_string())?
            }
        }
        written.push(path);
    }
    Ok(written)
}
