//! Video mode: the loaded clip, playback, scrubbing and keyframes.
//!
//! `App::settings` always holds the settings *at the playhead*: when the playhead
//! moves, keyframed values are written into it; when the user changes a keyframed
//! value, a keyframe is set at the current frame. Values without keyframes are shared
//! by every frame.

use crate::i18n::t;
use crate::video_cache;
use crate::video_io::{self, Progress, Stream, VideoInfo};
use crate::{to_texture, App, Source};
use dither_core::timeline::Timeline;
use dither_core::{Image, Settings};
use eframe::egui;
use std::hash::{Hash, Hasher};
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
    /// Dithered preview frames kept in memory for smooth playback.
    pub cache: Option<video_cache::Cache>,
    /// Inputs changed: the key of the cache to build, and since when it is wanted (the
    /// rebuild waits until edits pause).
    cache_wanted: Option<(u64, Instant)>,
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
    fn still_frame(&mut self) -> Option<Arc<Image>> {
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
        self.still_preview.clone()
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
        let mut dialog = rfd::FileDialog::new().add_filter("Video", video_io::VIDEO_EXTS);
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
                    "Impossibile aprire il video {}: {e}. Serve ffmpeg installato \
                            (vedi Impostazioni).",
                    "Can't open the video {}: {e}. ffmpeg must be installed (see \
                            Settings).",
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
            cache: None,
            cache_wanted: None,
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
            cache: None,
            cache_wanted: None,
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

    /// Show a decoded frame as the current source image and render it.
    fn show_frame(&mut self, ctx: &egui::Context, index: u32, img: Arc<Image>) {
        self.set_frame(ctx, index, img);
        self.request();
    }

    /// Show a frame from the preview cache: no rendering needed.
    fn show_cached(&mut self, ctx: &egui::Context, index: u32, e: video_cache::Entry) {
        self.set_frame(ctx, index, e.original);
        // Results of renders still in flight are older: ignore them.
        self.generation += 1;
        self.shown_generation = self.generation;
        self.result_img = Some(e.result);
        self.refresh_result(ctx);
    }

    /// Make `img` (frame `index`) the current source and apply its keyframed values.
    fn set_frame(&mut self, ctx: &egui::Context, index: u32, img: Arc<Image>) {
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
        self.history.reset_to(&self.settings);
        // An animated still shows the same image every frame: upload it once.
        let same = self
            .source
            .as_ref()
            .is_some_and(|s| Arc::ptr_eq(&s.preview, &img));
        if !same || self.tex_original.is_none() {
            self.tex_original = Some(to_texture(ctx, "original", &img));
        }
        let full = v.still.clone().unwrap_or_else(|| img.clone());
        self.source = Some(Source {
            path,
            full,
            preview: img,
            factor,
        });
    }

    /// Decode the current frame again (e.g. after a preview-quality change).
    pub fn redecode_video_frame(&mut self) {
        if let Some(v) = self.video.as_mut() {
            v.size = v.info.fit(self.quality.max_side());
            v.still_preview = None;
            v.seek_to = Some(v.frame);
            v.stream = None;
            v.cache = None;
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
        self.cache_tick(ctx);
        let busy = self.busy();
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
        // Seek: from the cache, or decode one frame in the background (the newest
        // request wins).
        let mut shown = None;
        let mut cached = None;
        let step = Duration::from_secs_f64(1.0 / v.info.fps);
        if let Some(f) = v.seek_to.take() {
            let f = f.min(v.last_frame());
            v.stream = None;
            if let Some(e) = v.cache.as_ref().and_then(|c| c.get(f)) {
                v.single = None;
                v.frame = f;
                v.next_due = Instant::now() + step;
                cached = Some((f, e));
            } else if v.still.is_some() {
                v.frame = f;
                v.next_due = Instant::now() + step;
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
                    Ok(img) => shown = Some((f, Arc::new(img))),
                    Err(e) => {
                        self.status = crate::trf!(
                            "Fotogramma non decodificato: {e}",
                            "Frame not decoded: {e}"
                        )
                    }
                }
            }
        }
        let idle = shown.is_none() && cached.is_none() && v.single.is_none();
        // The frame playback shows next (None at the end of a clip that doesn't loop).
        let next = if v.frame >= v.last_frame() {
            v.looping.then_some(0)
        } else {
            Some(v.frame + 1)
        };
        let from_cache = next.and_then(|f| v.cache.as_ref()?.get(f).map(|e| (f, e)));
        if v.playing && idle && from_cache.is_some() {
            // Ready in memory: play at the clip's own rate, whatever the render time.
            v.stream = None;
            let now = Instant::now();
            if now >= v.next_due {
                v.next_due = (v.next_due + step).max(now);
                cached = from_cache;
            }
            ctx.request_repaint_after(v.next_due.saturating_duration_since(now));
        } else if v.playing && v.still.is_some() && idle {
            let now = Instant::now();
            if now >= v.next_due && !busy {
                if next.is_none() {
                    v.playing = false;
                }
                if let Some(f) = next {
                    // Keep the clock steady; skip ahead if rendering can't keep up.
                    v.next_due = (v.next_due + step).max(now);
                    shown = v.still_frame().map(|img| (f, img));
                }
            }
            ctx.request_repaint_after(Duration::from_millis(5));
        } else if v.playing && idle {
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
                            shown = Some((f, Arc::new(img)));
                            v.next_due = now + step;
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
        if let Some((f, e)) = cached {
            self.show_cached(ctx, f, e);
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
                    None => t("Video esportato", "Video exported").into(),
                };
            }
        }
    }

    /// Keep the preview cache in step with the clip, settings and timeline: drop it when
    /// they change, rebuild it once edits pause.
    fn cache_tick(&mut self, ctx: &egui::Context) {
        let Some(v) = self.video.as_ref() else { return };
        let exporting = v
            .export
            .as_ref()
            .is_some_and(|p| !p.lock().unwrap().finished);
        if !self.prefs.preview_cache || !self.view_video || exporting {
            let v = self.video.as_mut().unwrap();
            v.cache = None;
            v.cache_wanted = None;
            return;
        }
        let Some((key, factor)) = self.cache_key() else {
            return;
        };
        let v = self.video.as_mut().unwrap();
        if v.cache.as_ref().is_some_and(|c| c.key == key) {
            v.cache_wanted = None;
            return;
        }
        v.cache = None;
        let now = Instant::now();
        let since = match v.cache_wanted {
            Some((k, since)) if k == key => since,
            _ => {
                v.cache_wanted = Some((key, now));
                now
            }
        };
        const PAUSE: Duration = Duration::from_millis(400);
        if now - since < PAUSE {
            ctx.request_repaint_after(PAUSE - (now - since));
            return;
        }
        let ascii = self.settings.mode == dither_core::Mode::Ascii;
        let settings = self.preview_settings(factor);
        let v = self.video.as_mut().unwrap();
        let input = match v.still.clone() {
            Some(full) => {
                let Some(preview) = v.still_frame() else {
                    return;
                };
                video_cache::Input::Still {
                    render: if ascii { full } else { preview.clone() },
                    preview,
                }
            }
            None => video_cache::Input::Video {
                path: v.path.clone(),
                size: v.size,
            },
        };
        let job = video_cache::Job {
            input,
            info: v.info.clone(),
            settings,
            timeline: v.timeline.clone(),
            first: v.frame,
            budget_bytes: self.prefs.preview_cache_mb as usize * 1024 * 1024,
        };
        v.cache_wanted = None;
        v.cache = Some(video_cache::Cache::start(key, job, ctx.clone()));
    }

    /// What the cached frames depend on, and the preview reduction factor.
    fn cache_key(&mut self) -> Option<(u64, u32)> {
        let v = self.video.as_mut()?;
        let preview_w = match v.still {
            Some(_) => v.still_frame()?.width(),
            None => v.size.0,
        };
        let factor = (v.info.width as f32 / preview_w.max(1) as f32)
            .round()
            .max(1.0) as u32;
        let v = self.video.as_ref()?;
        // Keyframed values change every frame: take them at frame 0 so only real
        // edits change the key.
        let settings = v.timeline.apply_tracks(&self.preview_settings(factor), 0);
        let mut h = std::collections::hash_map::DefaultHasher::new();
        serde_json::to_string(&settings).ok()?.hash(&mut h);
        serde_json::to_string(&v.timeline).ok()?.hash(&mut h);
        v.path.hash(&mut h);
        v.size.hash(&mut h);
        (v.info.frames, v.info.fps.to_bits()).hash(&mut h);
        v.still
            .as_ref()
            .map(|s| Arc::as_ptr(s) as usize)
            .hash(&mut h);
        Some((h.finish(), factor))
    }

    /// After the UI: values changed by the user on keyframed parameters become
    /// keyframes at the current frame.
    pub fn video_autokey(&mut self, before: &Settings) {
        let Some(v) = self.video.as_mut() else { return };
        if !self.view_video || *before == self.settings {
            return;
        }
        let frame = v.frame;
        let (Ok(a), Ok(b)) = (
            serde_json::to_value(before),
            serde_json::to_value(&self.settings),
        ) else {
            return;
        };
        for t in v.timeline.tracks.iter_mut().filter(|t| !t.keys.is_empty()) {
            let value = |v: &serde_json::Value| v.pointer(&t.path).and_then(|x| x.as_f64());
            if let (Some(a), Some(b)) = (value(&a), value(&b)) {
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
        self.status = t("Esportazione video in corso…", "Exporting video…").into();
    }
}
