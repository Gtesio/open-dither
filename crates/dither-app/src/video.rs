//! Video mode: the loaded clip, playback, scrubbing and keyframes.
//!
//! `App::settings` always holds the settings *at the playhead*: when the playhead
//! moves, keyframed values are written into it; when the user changes a keyframed
//! value, a keyframe is set at the current frame. Values without keyframes are shared
//! by every frame.

use crate::video_io::{self, Progress, Stream, VideoInfo};
use crate::{to_texture, App, Source};
use dither_core::timeline::{self, Timeline};
use dither_core::{Image, Settings};
use eframe::egui;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub struct VideoState {
    pub path: PathBuf,
    /// Set when a still image is animated instead of a video file: every frame is this
    /// image, and the timeline does the animating.
    pub still: Option<Arc<Image>>,
    still_preview: Option<Arc<Image>>,
    pub info: VideoInfo,
    pub frame: u32,
    pub playing: bool,
    pub looping: bool,
    pub timeline: Timeline,
    /// Size frames are decoded at for the preview.
    pub size: (u32, u32),
    /// Seek requested by the UI, applied at the start of the next frame.
    pub seek_to: Option<u32>,
    stream: Option<Stream>,
    next_due: Instant,
    single: Option<Receiver<(u32, Result<Image, String>)>>,
    pub thumbs: Vec<Option<egui::TextureHandle>>,
    thumbs_rx: Option<Receiver<(usize, Image)>>,
    pub export: Option<Arc<Mutex<Progress>>>,
    /// Measured playback rate.
    pub shown_fps: f32,
    last_shown: Option<Instant>,
    pub zoom: f32,
}

pub const THUMBS: usize = 16;

impl VideoState {
    pub fn time(&self) -> f64 {
        self.info.time_of(self.frame)
    }
    pub fn last_frame(&self) -> u32 {
        self.info.frames.saturating_sub(1)
    }

    /// The still image at preview size (cached).
    fn still_frame(&mut self) -> Option<Image> {
        let full = self.still.as_ref()?;
        let factor = full.width().div_ceil(self.size.0.max(1)).max(1);
        let fresh = self
            .still_preview
            .as_ref()
            .is_some_and(|p| p.width() == full.width() / factor || factor == 1);
        if !fresh {
            self.still_preview = Some(if factor > 1 {
                Arc::new(full.downscale(factor))
            } else {
                full.clone()
            });
        }
        self.still_preview.as_ref().map(|p| (**p).clone())
    }

    /// New length and rate for an animated still. Keyframes keep their time in seconds.
    pub fn set_still_timing(&mut self, duration: f64, fps: f64) {
        if self.still.is_none() {
            return;
        }
        let old_fps = self.info.fps;
        self.info = VideoInfo::still(self.info.width, self.info.height, duration, fps);
        if (old_fps - self.info.fps).abs() > 1e-9 {
            let k = self.info.fps / old_fps;
            for t in &mut self.timeline.tracks {
                for key in &mut t.keys {
                    key.frame = (key.frame as f64 * k).round() as u32;
                }
                t.keys.dedup_by_key(|key| key.frame);
            }
            self.frame = (self.frame as f64 * k).round() as u32;
        }
        self.frame = self.frame.min(self.last_frame());
        self.seek_to = Some(self.frame);
    }
}

pub fn fmt_time(t: f64) -> String {
    let t = t.max(0.0);
    format!("{:02}:{:05.2}", (t / 60.0) as u32, t % 60.0)
}

impl App {
    pub fn view_is_video(&self) -> bool {
        self.view_video && self.video.is_some()
    }

    pub fn open_video_dialog(&mut self, ctx: &egui::Context) {
        let mut dialog = rfd::FileDialog::new()
            .add_filter("Video", &["mp4", "mov", "m4v", "mkv", "webm", "avi", "gif"]);
        if let Some(dir) = &self.prefs.last_open_dir {
            dialog = dialog.set_directory(dir);
        }
        if let Some(path) = dialog.pick_file() {
            self.open_video(ctx, path);
        }
    }

    pub fn open_video(&mut self, ctx: &egui::Context, path: PathBuf) {
        let info = match video_io::probe(&path) {
            Ok(i) => i,
            Err(e) => {
                self.status = crate::trf!(
                    "Impossibile aprire il video {}: {e}. Serve ffmpeg installato (vedi Impostazioni).", "Can't open the video {}: {e}. ffmpeg must be installed (see Settings).",
                    path.display()
                );
                return;
            }
        };
        log::info!("opened video {} {info:?}", path.display());
        if let Some(dir) = path.parent() {
            self.prefs.last_open_dir = Some(dir.to_path_buf());
            self.prefs.save();
        }
        self.status = crate::trf!(
            "Aperto {} ({}×{}, {:.2} fps, {} fotogrammi)",
            "Opened {} ({}×{}, {:.2} fps, {} frames)",
            path.display(),
            info.width,
            info.height,
            info.fps,
            info.frames
        );
        let size = info.fit(self.quality.max_side());
        // Thumbnails for the timeline, decoded in the background.
        let (ttx, trx) = channel();
        {
            let (path, info) = (path.clone(), info.clone());
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let th = 48u32;
                let tw = ((info.width as f64 / info.height as f64 * th as f64).round() as u32 / 2
                    * 2)
                .max(2);
                for i in 0..THUMBS {
                    let f = (i as u64 * info.frames.saturating_sub(1) as u64 / (THUMBS as u64 - 1))
                        as u32;
                    if let Ok(img) = video_io::decode_frame(&path, &info, f, (tw, th)) {
                        if ttx.send((i, img)).is_err() {
                            return;
                        }
                        ctx.request_repaint();
                    }
                }
            });
        }
        self.video = Some(VideoState {
            path,
            still: None,
            still_preview: None,
            info,
            frame: 0,
            playing: false,
            looping: true,
            timeline: Timeline::default(),
            size,
            seek_to: Some(0),
            stream: None,
            next_due: Instant::now(),
            single: None,
            thumbs: vec![None; THUMBS],
            thumbs_rx: Some(trx),
            export: None,
            shown_fps: 0.0,
            last_shown: None,
            zoom: 1.0,
        });
        self.view_video = true;
        self.zoom = None;
        self.tex_result = None;
    }

    /// Turn the loaded image into an animation: the timeline runs over `duration`
    /// seconds and can be exported as MP4/GIF like a clip. Returns false without an image.
    pub fn animate_still(&mut self, ctx: &egui::Context, duration: f64, fps: f64) -> bool {
        if self.video.as_ref().is_some_and(|v| v.still.is_none()) {
            return false;
        }
        let Some(src) = &self.source else {
            return false;
        };
        let full = self
            .video
            .as_ref()
            .and_then(|v| v.still.clone())
            .unwrap_or_else(|| src.full.clone());
        let info = VideoInfo::still(full.width(), full.height(), duration, fps);
        let size = info.fit(self.quality.max_side());
        let th = 48u32;
        let thumb = full.downscale(full.height().div_ceil(th).max(1));
        let tex = to_texture(ctx, "still-thumb", &thumb);
        let timeline = self.video.take().map(|v| v.timeline).unwrap_or_default();
        self.video = Some(VideoState {
            path: src.path.clone(),
            still: Some(full),
            still_preview: None,
            info,
            frame: 0,
            playing: false,
            looping: true,
            timeline,
            size,
            seek_to: Some(0),
            stream: None,
            next_due: Instant::now(),
            single: None,
            thumbs: vec![Some(tex); THUMBS],
            thumbs_rx: None,
            export: None,
            shown_fps: 0.0,
            last_shown: None,
            zoom: 1.0,
        });
        self.view_video = true;
        self.status = crate::trf!(
            "Animazione dell'immagine: {:.1} s a {:.0} fps. Aggiungi keyframe dall'ispettore (◆).",
            "Image animation: {:.1} s at {:.0} fps. Add keyframes from the inspector (◆).",
            duration,
            fps
        );
        true
    }

    /// Show a decoded frame as the current source image.
    fn show_frame(&mut self, ctx: &egui::Context, index: u32, img: Image) {
        let Some(v) = self.video.as_mut() else { return };
        v.frame = index.min(v.last_frame());
        let factor = (v.info.width as f32 / img.width() as f32).round().max(1.0) as u32;
        let path = v.path.clone();
        let now = Instant::now();
        if let Some(prev) = v.last_shown.replace(now) {
            let dt = (now - prev).as_secs_f32();
            if dt > 0.0 {
                v.shown_fps = v.shown_fps * 0.8 + (1.0 / dt) * 0.2;
            }
        }
        // Keyframed values for this frame.
        self.settings = v.timeline.apply_tracks(&self.settings, v.frame);
        self.committed = self.settings.clone();
        self.tex_original = Some(to_texture(ctx, "original", &img));
        let img = Arc::new(img);
        let full = v.still.clone().unwrap_or_else(|| img.clone());
        self.source = Some(Source {
            path,
            full,
            preview: img,
            factor,
        });
        self.request();
    }

    /// Decode the current frame again (e.g. after a preview-quality change).
    pub fn redecode_video_frame(&mut self) {
        if let Some(v) = self.video.as_mut() {
            v.size = v.info.fit(self.quality.max_side());
            v.still_preview = None;
            v.seek_to = Some(v.frame);
            v.stream = None;
        }
    }

    pub fn toggle_play(&mut self) {
        if let Some(v) = self.video.as_mut() {
            v.playing = !v.playing;
            v.stream = None;
            v.last_shown = None;
            if v.playing && v.frame >= v.last_frame() {
                v.seek_to = Some(0);
            }
        }
    }

    /// Advance playback, apply seeks and collect decoded frames. Call once per UI frame,
    /// before the UI is drawn.
    pub fn video_tick(&mut self, ctx: &egui::Context) {
        let busy = self.busy;
        let Some(v) = self.video.as_mut() else { return };
        // Thumbnails.
        if let Some(rx) = &v.thumbs_rx {
            loop {
                match rx.try_recv() {
                    Ok((i, img)) => v.thumbs[i] = Some(to_texture(ctx, &format!("thumb{i}"), &img)),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        v.thumbs_rx = None;
                        break;
                    }
                }
            }
        }
        // Seek: decode one frame in the background (the newest request wins).
        let mut shown = None;
        if let Some(f) = v.seek_to.take() {
            let f = f.min(v.last_frame());
            v.stream = None;
            if v.still.is_some() {
                v.frame = f;
                v.next_due = Instant::now() + Duration::from_secs_f64(1.0 / v.info.fps);
                shown = v.still_frame().map(|img| (f, img));
            } else {
                let (tx, rx) = channel();
                let (path, info, size) = (v.path.clone(), v.info.clone(), v.size);
                let ctx2 = ctx.clone();
                std::thread::spawn(move || {
                    let _ = tx.send((f, video_io::decode_frame(&path, &info, f, size)));
                    ctx2.request_repaint();
                });
                v.single = Some(rx);
                v.frame = f;
            }
        }
        if let Some(rx) = &v.single {
            if let Ok((f, r)) = rx.try_recv() {
                v.single = None;
                match r {
                    Ok(img) => shown = Some((f, img)),
                    Err(e) => {
                        self.status = crate::trf!(
                            "Fotogramma non decodificato: {e}",
                            "Frame not decoded: {e}"
                        )
                    }
                }
            }
        }
        if v.playing && v.still.is_some() && shown.is_none() {
            let now = Instant::now();
            if now >= v.next_due && !busy {
                let next = v.frame + 1;
                let f = if next > v.last_frame() {
                    if v.looping {
                        Some(0)
                    } else {
                        v.playing = false;
                        None
                    }
                } else {
                    Some(next)
                };
                if let Some(f) = f {
                    // Keep the clock steady; skip ahead if rendering can't keep up.
                    let step = Duration::from_secs_f64(1.0 / v.info.fps);
                    v.next_due = (v.next_due + step).max(now);
                    shown = v.still_frame().map(|img| (f, img));
                }
            }
            ctx.request_repaint_after(Duration::from_millis(5));
        } else if v.playing && v.single.is_none() && shown.is_none() {
            if v.stream.is_none() {
                match Stream::start(&v.path, &v.info, v.frame + 1, v.size, 3) {
                    Ok(s) => v.stream = Some(s),
                    Err(e) => {
                        v.playing = false;
                        self.status = e;
                    }
                }
                v.next_due = Instant::now();
            }
            let now = Instant::now();
            if now >= v.next_due && !busy {
                if let Some(s) = &v.stream {
                    match s.rx.try_recv() {
                        Ok((f, img)) => {
                            shown = Some((f, img));
                            v.next_due = now + Duration::from_secs_f64(1.0 / v.info.fps);
                        }
                        Err(TryRecvError::Empty) => {}
                        Err(TryRecvError::Disconnected) => {
                            v.stream = None;
                            if v.looping {
                                v.seek_to = Some(0);
                            } else {
                                v.playing = false;
                            }
                        }
                    }
                }
            }
            ctx.request_repaint_after(Duration::from_millis(5));
        }
        if let Some((f, img)) = shown {
            self.show_frame(ctx, f, img);
        }
        // Export progress.
        if let Some(p) = self.video.as_ref().and_then(|v| v.export.clone()) {
            let mut g = p.lock().unwrap();
            if !g.finished {
                ctx.request_repaint_after(Duration::from_millis(100));
            } else if !g.reported {
                g.reported = true;
                self.status = match &g.error {
                    Some(e) => crate::trf!(
                        "Esportazione video non riuscita: {e}",
                        "Video export failed: {e}"
                    ),
                    None => crate::i18n::t("Video esportato", "Video exported").into(),
                };
            }
        }
    }

    /// After the UI: values changed by the user on keyframed parameters become
    /// keyframes at the current frame.
    pub fn video_autokey(&mut self, before: &Settings) {
        let Some(v) = self.video.as_mut() else { return };
        if !self.view_video || *before == self.settings {
            return;
        }
        let frame = v.frame;
        for t in v.timeline.tracks.iter_mut().filter(|t| !t.keys.is_empty()) {
            let (a, b) = (
                timeline::get(before, &t.path),
                timeline::get(&self.settings, &t.path),
            );
            if let (Some(a), Some(b)) = (a, b) {
                if a != b {
                    t.set(frame, b);
                }
            }
        }
    }

    /// Start exporting the whole clip.
    pub fn start_video_export(&mut self, opts: video_io::ExportOptions) {
        let Some(v) = self.video.as_mut() else { return };
        if v.export
            .as_ref()
            .is_some_and(|p| !p.lock().unwrap().finished)
        {
            return;
        }
        log::info!(
            "exporting video to {} as {:?}",
            opts.path.display(),
            opts.format
        );
        v.playing = false;
        v.stream = None;
        // Base settings: keyframed values are re-evaluated per frame anyway.
        let source = match &v.still {
            Some(img) => video_io::FrameSource::Still(img.clone()),
            None => video_io::FrameSource::Video(v.path.clone()),
        };
        v.export = Some(video_io::export(
            source,
            v.info.clone(),
            self.settings.clone(),
            v.timeline.clone(),
            opts,
        ));
        self.status = crate::i18n::t("Esportazione video in corso…", "Exporting video…").into();
    }
}

/// Short Italian label for an animatable settings path.
pub fn param_label(settings: &Settings, path: &str) -> String {
    let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    let key = parts.last().copied().unwrap_or("");
    let name = match key {
        "strength" => crate::i18n::t("Intensità", "Intensity"),
        "spread" => crate::i18n::t("Ampiezza soglia", "Threshold spread"),
        "cell" => crate::i18n::t("Dimensione cella", "Cell size"),
        "angle" => crate::i18n::t("Angolo", "Angle"),
        "spacing" => crate::i18n::t("Distanza linee", "Line spacing"),
        "amplitude" => crate::i18n::t("Ampiezza onda", "Wave amplitude"),
        "frequency" => crate::i18n::t("Frequenza", "Frequency"),
        "smoothing" => crate::i18n::t("Semplificazione", "Simplification"),
        "scale" => crate::i18n::t("Scala pixel", "Pixel scale"),
        "brightness" => crate::i18n::t("Luminosità", "Brightness"),
        "exposure" => crate::i18n::t("Esposizione", "Exposure"),
        "contrast" => crate::i18n::t("Contrasto", "Contrast"),
        "gamma" => "Gamma",
        "saturation" => crate::i18n::t("Saturazione", "Saturation"),
        "blur" => crate::i18n::t("Sfocatura", "Blur"),
        "sharpen" => crate::i18n::t("Nitidezza", "Sharpen"),
        "rotation" => crate::i18n::t("Rotazione", "Rotation"),
        "offset_x" => crate::i18n::t("Spostamento X", "Offset X"),
        "offset_y" => crate::i18n::t("Spostamento Y", "Offset Y"),
        "threshold" => crate::i18n::t("Soglia", "Threshold"),
        "radius" => crate::i18n::t("Raggio", "Radius"),
        "intensity" => crate::i18n::t("Intensità", "Intensity"),
        "quality" => crate::i18n::t("Qualità", "Quality"),
        "corruption" => crate::i18n::t("Corruzione", "Corruption"),
        "low" => crate::i18n::t("Minimo", "Minimum"),
        "high" => crate::i18n::t("Massimo", "Maximum"),
        "max_shift" => crate::i18n::t("Spostamento massimo", "Maximum shift"),
        "probability" => crate::i18n::t("Probabilità", "Probability"),
        "band" => crate::i18n::t("Altezza bande", "Band height"),
        "seed" => crate::i18n::t("Seme", "Seed"),
        "offset" => crate::i18n::t("Spostamento caratteri", "Character offset"),
        "size" => crate::i18n::t("Dimensione", "Size"),
        "feather" => crate::i18n::t("Sfumatura fasce", "Band feather"),
        "tone" => crate::i18n::t("Tono", "Tone"),
        "highlights" => crate::i18n::t("Luci", "Highlights"),
        "hue" => crate::i18n::t("Tonalità", "Hue"),
        "denoise" => crate::i18n::t("Riduzione rumore", "Noise reduction"),
        "falloff" => crate::i18n::t("Attenuazione", "Falloff"),
        "length" => crate::i18n::t("Lunghezza scie", "Trail length"),
        "stagger" => crate::i18n::t("Sfalsamento", "Stagger"),
        "gleam" => crate::i18n::t("Ombra ↔ luce", "Shadow ↔ light"),
        "opacity" => crate::i18n::t("Opacità", "Opacity"),
        "zoom" => "Zoom",
        "center_x" => crate::i18n::t("Centro X", "Centre X"),
        "center_y" => crate::i18n::t("Centro Y", "Centre Y"),
        "amount" => crate::i18n::t("Quantità", "Amount"),
        "softness" => crate::i18n::t("Morbidezza", "Softness"),
        "distance" => crate::i18n::t("Distanza", "Distance"),
        "red" => crate::i18n::t("Rosso", "Red"),
        "green" => crate::i18n::t("Verde", "Green"),
        "blue" => crate::i18n::t("Blu", "Blue"),
        "toner" => crate::i18n::t("Polvere di toner", "Toner dust"),
        "streaks" => crate::i18n::t("Strisce", "Streaks"),
        "block_shift" => crate::i18n::t("Righe di blocchi spostate", "Shifted block rows"),
        "channel_swap" => crate::i18n::t("Canali scambiati", "Swapped channels"),
        "scanline_offset" => crate::i18n::t("Linee sfalsate", "Offset lines"),
        "block_scramble" => crate::i18n::t("Blocchi rimescolati", "Scrambled blocks"),
        "interlace" => crate::i18n::t("Interlacciamento rotto", "Broken interlace"),
        "rotation_jitter" => crate::i18n::t("Rotazione casuale", "Random rotation"),
        "flicker" => crate::i18n::t("Sfarfallio", "Flicker"),
        "aspect" => crate::i18n::t("Proporzione", "Aspect ratio"),
        "black" => crate::i18n::t("Punto del nero", "Black point"),
        "phase" => crate::i18n::t("Fase", "Phase"),
        "wavelength" => crate::i18n::t("Lunghezza d'onda", "Wavelength"),
        "period" => crate::i18n::t("Periodo", "Period"),
        "split" => crate::i18n::t("Separazione colori", "Colour split"),
        "darkness" => crate::i18n::t("Scurimento", "Darkening"),
        "phosphor" => crate::i18n::t("Fosfori RGB", "RGB phosphors"),
        "roll" => crate::i18n::t("Scorrimento", "Roll"),
        "bits" => crate::i18n::t("Bit per canale", "Bits per channel"),
        "position" => crate::i18n::t("Posizione banda", "Band position"),
        "shift" => crate::i18n::t("Slittamento", "Slip"),
        "noise" => crate::i18n::t("Rumore", "Noise"),
        "bleed" => crate::i18n::t("Sbavatura colore", "Colour bleed"),
        "canvas" => crate::i18n::t("Tela", "Canvas"),
        "strokes" => crate::i18n::t("Segni del pennello", "Brush marks"),
        "white" => crate::i18n::t("Punto del bianco", "White point"),
        "x" => crate::i18n::t("Posizione X", "Position X"),
        "y" => crate::i18n::t("Posizione Y", "Position Y"),
        "rays" => crate::i18n::t("Raggi", "Rays"),
        "streak" => crate::i18n::t("Striscia anamorfica", "Anamorphic streak"),
        "halo" => crate::i18n::t("Alone", "Halo"),
        "ghosts" => crate::i18n::t("Riflessi", "Ghosts"),
        "horizon_y" => crate::i18n::t("Altezza orizzonte", "Horizon height"),
        "sun_x" => crate::i18n::t("Sole X", "Sun X"),
        "sun_y" => crate::i18n::t("Sole Y", "Sun Y"),
        "sun_size" => crate::i18n::t("Dimensione sole", "Sun size"),
        "haze" => crate::i18n::t("Foschia", "Haze"),
        "clouds" => crate::i18n::t("Nuvole", "Clouds"),
        "cloud_scale" => crate::i18n::t("Scala nuvole", "Cloud scale"),
        "time" => crate::i18n::t("Tempo", "Time"),
        "height" => crate::i18n::t("Altezza", "Height"),
        "count" => crate::i18n::t("Quantità", "Amount"),
        "jitter" => crate::i18n::t("Variazione", "Variation"),
        "glow" => crate::i18n::t("Bagliore", "Glow"),
        "drift_x" => crate::i18n::t("Deriva X", "Drift X"),
        "drift_y" => crate::i18n::t("Deriva Y", "Drift Y"),
        "twinkle" => crate::i18n::t("Scintillio", "Twinkle"),
        other => other,
    };
    match parts.first().copied() {
        Some("effects") => {
            let i: usize = parts.get(1).and_then(|s| s.parse().ok()).unwrap_or(0);
            let fx = settings
                .effects
                .get(i)
                .map(|l| crate::effects_ui::effect_label(&l.effect))
                .unwrap_or(crate::i18n::t("Effetto", "Effect"));
            format!("{fx} · {name}")
        }
        Some("adjustments") => crate::trf!("Immagine · {name}", "Image · {name}"),
        Some("light") => {
            let i: usize = parts.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
            let g = settings
                .light
                .layers
                .get(i)
                .map(|l| crate::ui_light::generator_label(&l.generator))
                .unwrap_or(crate::i18n::t("Luce", "Light"));
            format!("{g} · {name}")
        }
        Some("ascii") => format!("ASCII · {name}"),
        Some("shapes") if parts.get(1) == Some(&"bands") => {
            let i: usize = parts.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
            crate::trf!(
                "Forme · fascia {} · {name}",
                "Shapes · band {} · {name}",
                i + 1
            )
        }
        Some("shapes") if parts.get(1) == Some(&"stops") => {
            let i: usize = parts.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
            crate::trf!(
                "Forme · inizio fascia {}",
                "Shapes · start of band {}",
                i + 2
            )
        }
        Some("shapes") => crate::trf!("Forme · {name}", "Shapes · {name}"),
        _ => name.to_string(),
    }
}
