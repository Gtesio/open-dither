//! Video input/output through the `ffmpeg` and `ffprobe` command-line tools.
//!
//! They are found, in order: `DITHER_FORGE_FFMPEG` (a folder holding both, or the path
//! of `ffmpeg` itself), the folder of the dither-forge executable (the release zips
//! bundle them there), then `PATH`.
//! GIF and PNG-sequence export are written in Rust and need only the decoder.

use crate::i18n::t;
use dither_core::timeline::Timeline;
use dither_core::{io, Image, Settings};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{sync_channel, Receiver};
use std::sync::{Arc, Mutex};

const EXE: &str = std::env::consts::EXE_SUFFIX;

pub fn tool(name: &str) -> PathBuf {
    // Android can only run programs from the APK's library folder, named lib*.so.
    let file = if cfg!(target_os = "android") {
        format!("lib{name}.so")
    } else {
        format!("{name}{EXE}")
    };
    if let Some(p) = std::env::var_os("DITHER_FORGE_FFMPEG").map(PathBuf::from) {
        if p.is_dir() {
            return p.join(&file);
        }
        if let Some(dir) = p.parent().filter(|_| name != "ffmpeg") {
            return dir.join(&file);
        }
        return p;
    }
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf))
    {
        let local = dir.join(&file);
        if local.is_file() {
            return local;
        }
    }
    PathBuf::from(file)
}

fn command(name: &str) -> Command {
    let mut c = Command::new(tool(name));
    c.stdin(Stdio::null()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: no console flashing up for each call.
        c.creation_flags(0x0800_0000);
    }
    c
}

/// Where `ffmpeg` is taken from, for the Settings window.
pub fn location() -> String {
    let p = tool("ffmpeg");
    if p.is_absolute() {
        let bundled = std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(Path::to_path_buf))
            .is_some_and(|d| p.parent() == Some(d.as_path()));
        if bundled {
            return t(
                "ffmpeg incluso (cartella dell'app)",
                "bundled ffmpeg (app folder)",
            )
            .into();
        }
        return p.display().to_string();
    }
    t("ffmpeg di sistema (PATH)", "system ffmpeg (PATH)").into()
}

/// True if `ffmpeg` and `ffprobe` can be run.
pub fn available() -> bool {
    ["ffmpeg", "ffprobe"].iter().all(|t| {
        command(t)
            .arg("-version")
            .stdout(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    })
}

pub const VIDEO_EXTS: &[&str] = &[
    "mp4", "mov", "m4v", "mkv", "webm", "avi", "gif", "mpg", "mpeg", "wmv",
];

pub fn is_video(path: &Path) -> bool {
    dither_core::io::has_ext(path, VIDEO_EXTS)
}

#[derive(Debug, Clone, PartialEq)]
pub struct VideoInfo {
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub frames: u32,
    pub duration: f64,
    pub has_audio: bool,
}

impl VideoInfo {
    /// Timing for a still image animated over `duration` seconds.
    pub fn still(width: u32, height: u32, duration: f64, fps: f64) -> Self {
        let fps = fps.clamp(1.0, 120.0);
        let frames = ((duration.max(0.1) * fps).round() as u32).max(1);
        Self {
            width,
            height,
            fps,
            frames,
            duration: frames as f64 / fps,
            has_audio: false,
        }
    }

    pub fn time_of(&self, frame: u32) -> f64 {
        frame as f64 / self.fps
    }
    /// Size fitting in `max_side` (even numbers, as encoders like them).
    pub fn fit(&self, max_side: Option<u32>) -> (u32, u32) {
        let long = self.width.max(self.height);
        let k = max_side.map_or(1.0, |m| (m as f64 / long as f64).min(1.0));
        let even = |v: f64| ((v / 2.0).round() as u32 * 2).max(2);
        (even(self.width as f64 * k), even(self.height as f64 * k))
    }
}

fn parse_rate(s: &str) -> Option<f64> {
    let (a, b) = s.split_once('/').unwrap_or((s, "1"));
    let (a, b): (f64, f64) = (a.parse().ok()?, b.parse().ok()?);
    (b > 0.0 && a > 0.0).then(|| a / b)
}

pub fn probe(path: &Path) -> Result<VideoInfo, String> {
    let out = command("ffprobe")
        .args([
            "-v",
            "error",
            "-show_streams",
            "-show_format",
            "-of",
            "json",
        ])
        .arg(path)
        .stdout(Stdio::piped())
        .output()
        .map_err(|e| crate::trf!("ffprobe non trovato ({e})", "ffprobe not found ({e})"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
    let streams = v["streams"].as_array().cloned().unwrap_or_default();
    let video = streams
        .iter()
        .find(|s| s["codec_type"] == "video")
        .ok_or(t("nessuna traccia video", "no video track"))?;
    let width = video["width"].as_u64().unwrap_or(0) as u32;
    let height = video["height"].as_u64().unwrap_or(0) as u32;
    let fps = video["avg_frame_rate"]
        .as_str()
        .and_then(parse_rate)
        .or_else(|| video["r_frame_rate"].as_str().and_then(parse_rate))
        .unwrap_or(25.0);
    let num = |x: &serde_json::Value| x.as_str().and_then(|s| s.parse::<f64>().ok());
    let duration = num(&video["duration"])
        .or_else(|| num(&v["format"]["duration"]))
        .unwrap_or(0.0);
    let frames = video["nb_frames"]
        .as_str()
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|&n| n > 0)
        .unwrap_or_else(|| (duration * fps).round().max(1.0) as u32);
    if width == 0 || height == 0 {
        return Err(t("dimensioni del video non valide", "invalid video size").into());
    }
    Ok(VideoInfo {
        width,
        height,
        fps,
        frames,
        duration,
        has_audio: streams.iter().any(|s| s["codec_type"] == "audio"),
    })
}

fn decode_args(c: &mut Command, path: &Path, start: f64, size: (u32, u32)) {
    c.args(["-v", "error", "-nostdin"]);
    if start > 0.0 {
        c.args(["-ss", &format!("{start:.4}")]);
    }
    c.arg("-i").arg(path).args([
        "-an",
        "-vf",
        &format!("scale={}:{}:flags=area", size.0, size.1),
        "-f",
        "rawvideo",
        "-pix_fmt",
        "rgba",
        "-",
    ]);
}

/// Decode one frame at `size`.
pub fn decode_frame(
    path: &Path,
    info: &VideoInfo,
    frame: u32,
    size: (u32, u32),
) -> Result<Image, String> {
    let mut c = command("ffmpeg");
    decode_args(&mut c, path, info.time_of(frame), size);
    c.args(["-frames:v", "1"]);
    let out = c
        .stdout(Stdio::piped())
        .output()
        .map_err(|e| crate::trf!("ffmpeg non trovato ({e})", "ffmpeg not found ({e})"))?;
    let n = (size.0 * size.1 * 4) as usize;
    if out.stdout.len() < n {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Image::from_rgba8(size.0, size.1, &out.stdout[..n])
        .ok_or_else(|| t("frame non valido", "invalid frame").into())
}

/// Frames decoded in a background thread, in order, starting from `first`.
pub struct Stream {
    child: Child,
    pub rx: Receiver<(u32, Image)>,
}

impl Stream {
    pub fn start(
        path: &Path,
        info: &VideoInfo,
        first: u32,
        size: (u32, u32),
        buffer: usize,
    ) -> Result<Self, String> {
        let mut c = command("ffmpeg");
        decode_args(&mut c, path, info.time_of(first), size);
        let mut child = c
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| crate::trf!("ffmpeg non trovato ({e})", "ffmpeg not found ({e})"))?;
        let mut out = child
            .stdout
            .take()
            .ok_or(t("nessun output da ffmpeg", "no output from ffmpeg"))?;
        let (tx, rx) = sync_channel(buffer.max(1));
        std::thread::Builder::new()
            .name("video-decode".into())
            .spawn(move || {
                let mut buf = vec![0u8; (size.0 * size.1 * 4) as usize];
                let mut i = first;
                while out.read_exact(&mut buf).is_ok() {
                    let Some(img) = Image::from_rgba8(size.0, size.1, &buf) else {
                        break;
                    };
                    if tx.send((i, img)).is_err() {
                        break;
                    }
                    i += 1;
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self { child, rx })
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VideoFormat {
    Mp4,
    Gif,
    PngSequence,
}

#[derive(Clone, Debug)]
pub struct ExportOptions {
    pub format: VideoFormat,
    /// File for MP4/GIF; for a sequence, the first file's name (frames are numbered).
    pub path: PathBuf,
    /// Nearest-neighbour upscale of the output (1, 2 or 4).
    pub scale: u32,
    /// MP4 quality, 0 (best) ..= 51.
    pub crf: u32,
    /// MP4: keep full colour resolution (yuv444) so dithered pixels stay crisp.
    pub full_chroma: bool,
    pub keep_audio: bool,
    /// GIF: frames per second (frames are skipped to reach it).
    pub gif_fps: f64,
}

#[derive(Default, Debug)]
pub struct Progress {
    pub done: u32,
    pub total: u32,
    pub finished: bool,
    /// The result has been shown in the status bar.
    pub reported: bool,
    pub cancel: bool,
    pub error: Option<String>,
}

/// Where exported frames come from: a video file, or one still image repeated (the
/// timeline animates it).
#[derive(Clone)]
pub enum FrameSource {
    Video(PathBuf),
    Still(Arc<Image>),
}

/// Process and encode a whole video in a background thread.
pub fn export(
    source: FrameSource,
    info: VideoInfo,
    settings: Settings,
    timeline: Timeline,
    opts: ExportOptions,
) -> Arc<Mutex<Progress>> {
    let progress = Arc::new(Mutex::new(Progress {
        total: info.frames,
        ..Default::default()
    }));
    let p = progress.clone();
    std::thread::Builder::new()
        .name("video-export".into())
        .spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                run_export(&source, &info, &settings, &timeline, &opts, &p)
            }))
            .unwrap_or_else(|_| {
                Err(t(
                    "l'esportazione si è interrotta (report di crash salvato)",
                    "the export stopped (crash report saved)",
                )
                .into())
            });
            let mut g = p.lock().unwrap();
            if let Err(e) = result {
                log::error!("video export failed: {e}");
                g.error = Some(e);
            } else {
                log::info!("video exported to {}", opts.path.display());
            }
            g.finished = true;
        })
        .expect("spawn export thread");
    progress
}

/// Numbered frames to process, in order.
type Frames = Box<dyn Iterator<Item = (u32, Arc<Image>)>>;

/// Where processed frames are written.
enum Sink {
    Ffmpeg {
        child: std::process::Child,
        stdin: std::process::ChildStdin,
    },
    Gif {
        enc: gif::Encoder<std::io::BufWriter<std::fs::File>>,
        /// Source frames per GIF frame, and the next source frame to keep.
        step: f64,
        next: f64,
        delay: u16,
    },
    Png {
        dir: PathBuf,
        stem: String,
    },
}

impl Sink {
    fn open(
        opts: &ExportOptions,
        info: &VideoInfo,
        (ow, oh): (u32, u32),
        audio: Option<&Path>,
    ) -> Result<Self, String> {
        Ok(match opts.format {
            VideoFormat::Mp4 => {
                let mut c = command("ffmpeg");
                c.args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba"])
                    .args(["-s", &format!("{ow}x{oh}"), "-r", &format!("{}", info.fps)])
                    .args(["-i", "-"]);
                if let Some(audio) = audio.filter(|_| opts.keep_audio && info.has_audio) {
                    c.arg("-i").arg(audio).args([
                        "-map",
                        "0:v",
                        "-map",
                        "1:a?",
                        "-c:a",
                        "aac",
                        "-shortest",
                    ]);
                }
                let pix_fmt = if opts.full_chroma {
                    "yuv444p"
                } else {
                    "yuv420p"
                };
                // yuv420p needs even sizes: pad odd ones by one pixel.
                c.args(["-vf", "pad=ceil(iw/2)*2:ceil(ih/2)*2"])
                    .args(["-c:v", "libx264", "-preset", "medium"])
                    .args(["-crf", &opts.crf.min(51).to_string()])
                    .args(["-pix_fmt", pix_fmt])
                    .args(["-movflags", "+faststart"])
                    .arg(&opts.path);
                let mut child = c
                    .stdin(Stdio::piped())
                    .stdout(Stdio::null())
                    .spawn()
                    .map_err(|e| {
                        crate::trf!("ffmpeg non trovato ({e})", "ffmpeg not found ({e})")
                    })?;
                let stdin = child
                    .stdin
                    .take()
                    .ok_or(t("ffmpeg senza input", "ffmpeg without input"))?;
                Sink::Ffmpeg { child, stdin }
            }
            VideoFormat::Gif => {
                let file = std::fs::File::create(&opts.path).map_err(|e| e.to_string())?;
                let mut enc =
                    gif::Encoder::new(std::io::BufWriter::new(file), ow as u16, oh as u16, &[])
                        .map_err(|e| e.to_string())?;
                enc.set_repeat(gif::Repeat::Infinite)
                    .map_err(|e| e.to_string())?;
                let step = (info.fps / opts.gif_fps.max(1.0)).max(1.0);
                Sink::Gif {
                    enc,
                    step,
                    next: 0.0,
                    delay: ((100.0 * step / info.fps).round() as u16).max(2),
                }
            }
            VideoFormat::PngSequence => Sink::Png {
                dir: opts
                    .path
                    .parent()
                    .map(Path::to_path_buf)
                    .unwrap_or_default(),
                stem: opts
                    .path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "frame".into()),
            },
        })
    }

    /// Whether `frame` is written at all (GIF drops frames to reach its frame rate).
    fn wants(&mut self, frame: u32) -> bool {
        match self {
            Sink::Gif { step, next, .. } => {
                if (frame as f64) + 1e-6 < *next {
                    return false;
                }
                *next += *step;
                true
            }
            _ => true,
        }
    }

    fn write(&mut self, frame: u32, img: &Image) -> Result<(), String> {
        match self {
            Sink::Ffmpeg { stdin, .. } => {
                // MP4 has no alpha: flatten onto black, as for JPEG.
                let flat = img
                    .pixels()
                    .iter()
                    .any(|p| p[3] < 255)
                    .then(|| img.flatten_on_black());
                let img = flat.as_ref().unwrap_or(img);
                stdin.write_all(img.as_rgba8()).map_err(|e| {
                    crate::trf!(
                        "scrittura su ffmpeg non riuscita: {e}",
                        "writing to ffmpeg failed: {e}"
                    )
                })
            }
            Sink::Gif { enc, delay, .. } => {
                let mut f = gif_frame(img);
                f.delay = *delay;
                enc.write_frame(&f).map_err(|e| e.to_string())
            }
            Sink::Png { dir, stem } => {
                io::save(img, dir.join(format!("{stem}_{:05}.png", frame + 1)))
                    .map_err(|e| e.to_string())
            }
        }
    }

    /// Close the output (and wait for ffmpeg).
    fn finish(self) -> Result<(), String> {
        if let Sink::Ffmpeg { child, stdin } = self {
            drop(stdin);
            let out = child.wait_with_output().map_err(|e| e.to_string())?;
            if !out.status.success() {
                return Err(format!(
                    "ffmpeg: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                ));
            }
        }
        Ok(())
    }
}

fn run_export(
    source: &FrameSource,
    info: &VideoInfo,
    settings: &Settings,
    timeline: &Timeline,
    opts: &ExportOptions,
    progress: &Arc<Mutex<Progress>>,
) -> Result<(), String> {
    let size = (info.width, info.height);
    let (frames, audio): (Frames, Option<&Path>) = match source {
        FrameSource::Video(path) => {
            let stream = Stream::start(path, info, 0, size, 4)?;
            (
                Box::new(std::iter::from_fn(move || {
                    stream.rx.recv().ok().map(|(i, img)| (i, Arc::new(img)))
                })),
                Some(path.as_path()),
            )
        }
        FrameSource::Still(img) => {
            let img = img.clone();
            (
                Box::new((0..info.frames).map(move |i| (i, img.clone()))),
                None,
            )
        }
    };
    let scale = opts.scale.max(1);
    let (ow, oh) = (size.0 * scale, size.1 * scale);
    let mut sink = Sink::open(opts, info, (ow, oh), audio)?;
    for (i, img) in frames {
        if progress.lock().unwrap().cancel {
            sink.finish().ok();
            return Err(t("esportazione annullata", "export cancelled").into());
        }
        if sink.wants(i) {
            let mut out = timeline.process_frame(&img, settings, i);
            if scale > 1 {
                out = out.upscale_nearest(scale, ow, oh);
            }
            sink.write(i, &out)?;
        }
        progress.lock().unwrap().done = i + 1;
    }
    sink.finish()
}

/// An exact indexed GIF frame when the image has at most 256 colours (always true for
/// plain dithering), otherwise a quantised one. GIF transparency is all or nothing: fully
/// transparent pixels stay so, partly transparent ones are flattened onto black.
fn gif_frame(img: &Image) -> gif::Frame<'static> {
    let (w, h) = (img.width() as u16, img.height() as u16);
    let see_through = img.pixels().iter().any(|p| p[3] < 255);
    let flat = see_through.then(|| {
        let mut flat = img.flatten_on_black();
        for (f, p) in flat.pixels_mut().iter_mut().zip(img.pixels()) {
            if p[3] == 0 {
                *f = [0; 4];
            }
        }
        flat
    });
    let img = flat.as_ref().unwrap_or(img);
    // Each frame is complete, so clear the previous one where this one has holes.
    let dispose = if see_through {
        gif::DisposalMethod::Background
    } else {
        gif::DisposalMethod::Keep
    };
    let mut index = std::collections::HashMap::new();
    let mut palette: Vec<u8> = Vec::new();
    let mut transparent = None;
    let mut buf = Vec::with_capacity(img.pixels().len());
    for p in img.pixels() {
        // `None` is the transparent entry.
        let key = (p[3] > 0).then_some([p[0], p[1], p[2]]);
        let next = index.len();
        if next >= 256 && !index.contains_key(&key) {
            let mut rgba = img.as_rgba8().to_vec();
            let mut f = gif::Frame::from_rgba_speed(w, h, &mut rgba, 10);
            f.dispose = dispose;
            return f;
        }
        let i = *index.entry(key).or_insert_with(|| {
            palette.extend_from_slice(&key.unwrap_or_default());
            if key.is_none() {
                transparent = Some(next as u8);
            }
            next
        });
        buf.push(i as u8);
    }
    let mut f = gif::Frame::from_palette_pixels(w, h, buf, palette, transparent);
    f.dispose = dispose;
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    /// End-to-end: make a clip with ffmpeg, probe it, decode, export all formats.
    /// Skipped when ffmpeg is not installed.
    #[test]
    fn probe_decode_and_export() {
        if !available() {
            eprintln!("ffmpeg not available, skipping");
            return;
        }
        let dir = std::env::temp_dir().join(format!("dither-forge-video-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let clip = dir.join("clip.mp4");
        let ok = command("ffmpeg")
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=96x64:rate=12",
            ])
            .args(["-f", "lavfi", "-i", "sine=frequency=440", "-t", "1"])
            .args(["-pix_fmt", "yuv420p", "-shortest"])
            .arg(&clip)
            .status()
            .unwrap();
        assert!(ok.success());
        let info = probe(&clip).unwrap();
        assert_eq!((info.width, info.height), (96, 64));
        assert!(info.has_audio);
        assert!((11..=13).contains(&info.frames), "{info:?}");
        let f = decode_frame(&clip, &info, 5, (48, 32)).unwrap();
        assert_eq!((f.width(), f.height()), (48, 32));
        let s = Stream::start(&clip, &info, 0, (48, 32), 2).unwrap();
        assert!(s.rx.iter().count() >= 11);

        let mut tl = Timeline::default();
        tl.track_mut("/scale").set(0, 1.0);
        tl.track_mut("/scale").set(11, 4.0);
        tl.pattern_every = 2;
        let x264 = command("ffmpeg")
            .args(["-v", "error", "-encoders"])
            .stdout(Stdio::piped())
            .output()
            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("libx264"));
        let mut formats = vec![
            (VideoFormat::Gif, "out.gif"),
            (VideoFormat::PngSequence, "seq.png"),
        ];
        if x264 {
            formats.push((VideoFormat::Mp4, "out.mp4"));
        }
        for (format, name) in formats {
            let p = export(
                FrameSource::Video(clip.clone()),
                info.clone(),
                Settings::default(),
                tl.clone(),
                ExportOptions {
                    format,
                    path: dir.join(name),
                    scale: 2,
                    crf: 20,
                    full_chroma: false,
                    keep_audio: true,
                    gif_fps: 6.0,
                },
            );
            while !p.lock().unwrap().finished {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            let g = p.lock().unwrap();
            assert!(g.error.is_none(), "{format:?}: {:?}", g.error);
            assert_eq!(g.done, info.frames);
        }
        if x264 {
            let out = probe(&dir.join("out.mp4")).unwrap();
            assert_eq!((out.width, out.height), (192, 128));
            assert!(out.has_audio);
        }
        let gif = probe(&dir.join("out.gif")).unwrap();
        assert!((5..=7).contains(&gif.frames), "gif frames {}", gif.frames);
        assert!(dir.join("seq_00001.png").is_file());
        assert!(dir.join(format!("seq_{:05}.png", info.frames)).is_file());
        // A still image animated by the timeline.
        let still = Arc::new(Image::new(40, 30, [90, 140, 200, 255]));
        let sinfo = VideoInfo::still(40, 30, 1.0, 10.0);
        let mut tl = Timeline::default();
        tl.track_mut("/adjustments/brightness").set(0, -1.0);
        tl.track_mut("/adjustments/brightness").set(9, 0.5);
        let p = export(
            FrameSource::Still(still),
            sinfo.clone(),
            Settings::default(),
            tl,
            ExportOptions {
                format: VideoFormat::Gif,
                path: dir.join("still.gif"),
                scale: 1,
                crf: 20,
                full_chroma: false,
                keep_audio: true,
                gif_fps: 10.0,
            },
        );
        while !p.lock().unwrap().finished {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(p.lock().unwrap().error.is_none());
        assert_eq!(p.lock().unwrap().done, 10);
        assert_eq!(probe(&dir.join("still.gif")).unwrap().frames, 10);
        std::fs::remove_dir_all(&dir).ok();
    }
}
