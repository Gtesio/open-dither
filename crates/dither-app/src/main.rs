//! dither-forge desktop app. All image processing lives in `dither-core`; this crate is
//! only UI: it owns the settings, sends them to a worker thread that calls
//! `dither_core::process`, and shows the result. Look and layout follow the «Forgia»
//! design (see `theme.rs`).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod batch;
mod catalog;
mod commands;
mod effects_ui;
mod i18n;
mod library;
mod logging;
mod palette_editor;
mod prefs;
mod project_io;
mod theme;
mod ui_algo;
mod ui_canvas;
mod ui_dialogs;
mod ui_inspector;
mod ui_light;
mod ui_shell;
mod ui_timeline;
mod ui_tools;
mod video;
mod video_io;
mod widgets;
mod worker;

use batch::BatchJob;
use dither_core::compat;
use dither_core::preset::Preset;
use dither_core::{io, Image, Palette, Settings};
use eframe::egui;
use library::Library;
use prefs::Prefs;
use std::path::PathBuf;
use std::sync::Arc;
use theme::Accent;
use worker::{Job, Worker};

fn main() -> eframe::Result {
    logging::install_panic_hook();
    let prefs = Prefs::load();
    i18n::set(prefs.language.unwrap_or_else(i18n::Lang::system));
    let level = logging::level_from_env_and_args().or(prefs.level());
    if let Err(e) = logging::set_level(level) {
        eprintln!("logging disabled: {e}");
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([1100.0, 640.0])
            .with_title("Dither Forge"),
        ..Default::default()
    };
    // Optional: an image, video, project or external preset on the command line.
    let initial = std::env::args_os()
        .skip(1)
        .find(|a| !a.to_string_lossy().starts_with("--"))
        .map(PathBuf::from);
    eframe::run_native(
        "dither-forge",
        options,
        Box::new(move |cc| {
            theme::install_fonts(&cc.egui_ctx);
            let mut app = App::new(&cc.egui_ctx, prefs);
            if let Some(path) = initial {
                app.open_path(&cc.egui_ctx, path);
            }
            Ok(Box::new(app))
        }),
    )
}

/// How much the live preview is reduced to stay responsive. Export is always full size.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PreviewQuality {
    Low,
    Medium,
    Full,
}

impl PreviewQuality {
    /// Longest side of the preview, in pixels.
    fn max_side(self) -> Option<u32> {
        match self {
            PreviewQuality::Low => Some(800),
            PreviewQuality::Medium => Some(1600),
            PreviewQuality::Full => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Compare {
    Split,
    Original,
    Result,
}

/// Left rail tools. Derived from the settings (mode and algorithm), see [`App::tool`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Dither,
    Ascii,
    Shapes,
    Woodcut,
    Light,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Png,
    Jpg,
    Svg,
    Txt,
    Mp4,
    Gif,
    Sequence,
}

impl ExportFormat {
    pub fn label(self) -> &'static str {
        match self {
            ExportFormat::Png => "PNG",
            ExportFormat::Jpg => "JPG",
            ExportFormat::Svg => "SVG",
            ExportFormat::Txt => "TXT",
            ExportFormat::Mp4 => "MP4",
            ExportFormat::Gif => "GIF",
            ExportFormat::Sequence => crate::i18n::t("sequenza PNG", "PNG sequence"),
        }
    }
    pub fn ext(self) -> &'static str {
        match self {
            ExportFormat::Png => "png",
            ExportFormat::Jpg => "jpg",
            ExportFormat::Svg => "svg",
            ExportFormat::Txt => "txt",
            ExportFormat::Mp4 => "mp4",
            ExportFormat::Gif => "gif",
            ExportFormat::Sequence => "png",
        }
    }
    pub fn is_video(self) -> bool {
        matches!(
            self,
            ExportFormat::Mp4 | ExportFormat::Gif | ExportFormat::Sequence
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DialogTab {
    Export,
    Batch,
}

pub struct Source {
    pub path: PathBuf,
    pub full: Arc<Image>,
    /// Reduced copy used for the preview, with its reduction factor.
    pub preview: Arc<Image>,
    pub factor: u32,
}

pub struct App {
    pub worker: Worker,
    pub library: Library,
    pub settings: Settings,
    pub source: Option<Source>,
    pub quality: PreviewQuality,
    /// Bumped on every change; results from older generations are ignored.
    pub generation: u64,
    pub shown_generation: u64,
    pub busy: bool,
    pub last_millis: u128,
    pub tex_result: Option<egui::TextureHandle>,
    pub tex_original: Option<egui::TextureHandle>,
    pub compare: Compare,
    /// Split position, 0..1 of the image width.
    pub split: f32,
    /// None = fit to window.
    pub zoom: Option<f32>,
    pub fit_zoom: f32,
    pub family: catalog::Fam,
    pub algo: ui_algo::Browser,
    /// Command palette (Ctrl+K).
    pub palette: commands::Palette,
    /// Top left corner of the inspector, where pop-overs attach.
    pub inspector_left_top: egui::Pos2,
    pub selected_effect: Option<usize>,
    pub selected_light: Option<usize>,
    /// The Light tool is open (light layers work with every render mode).
    pub light_focus: bool,
    pub selected_swatch: usize,
    pub extract_count: usize,
    pub status: String,
    pub prefs: Prefs,
    pub accent: Accent,
    // Undo / redo of settings.
    pub undo: Vec<Settings>,
    pub redo: Vec<Settings>,
    pub committed: Settings,
    pub preset_name: Option<String>,
    /// Where the current project was last saved/opened (Ctrl+S writes there).
    pub project_path: Option<PathBuf>,
    pub import_report: Option<project_io::ImportReport>,
    // Dialogs.
    pub show_settings: bool,
    pub show_dialog: bool,
    pub palette_editor: Option<palette_editor::PaletteEditor>,
    pub video: Option<video::VideoState>,
    /// Top-bar mode: true = Video (needs a loaded clip).
    pub view_video: bool,
    pub ffmpeg_ok: Option<bool>,
    pub video_opts: VideoExportUi,
    pub dialog_tab: DialogTab,
    pub export_format: ExportFormat,
    pub export_scale: u32,
    pub svg_ink_only: bool,
    pub export_path: String,
    pub crash_notice: Option<PathBuf>,
    pub batch_input: Option<PathBuf>,
    pub batch_output: Option<PathBuf>,
    pub batch_format: ExportFormat,
    pub batch: Option<BatchJob>,
    /// Last status line written to the log, so each message is logged once.
    logged_status: String,
}

impl App {
    /// The rail tool matching the current settings.
    pub fn tool(&self) -> Tool {
        if self.light_focus {
            return Tool::Light;
        }
        match self.settings.mode {
            dither_core::Mode::Clean => Tool::Light,
            dither_core::Mode::Ascii => Tool::Ascii,
            dither_core::Mode::Shapes => Tool::Shapes,
            dither_core::Mode::Dither => match self.settings.algorithm {
                dither_core::Algorithm::Woodcut { .. } => Tool::Woodcut,
                _ => Tool::Dither,
            },
        }
    }

    pub fn set_tool(&mut self, tool: Tool) {
        use dither_core::Mode;
        let is_woodcut = matches!(
            self.settings.algorithm,
            dither_core::Algorithm::Woodcut { .. }
        );
        self.light_focus = tool == Tool::Light;
        match tool {
            Tool::Light => {}
            Tool::Ascii => self.settings.mode = Mode::Ascii,
            Tool::Shapes => self.settings.mode = Mode::Shapes,
            Tool::Woodcut => {
                self.settings.mode = Mode::Dither;
                if !is_woodcut {
                    self.settings.algorithm =
                        catalog::woodcut(dither_core::dither::WoodcutStyle::Parallel);
                }
                self.family = catalog::Fam::Woodcut;
            }
            Tool::Dither => {
                self.settings.mode = Mode::Dither;
                if is_woodcut {
                    self.settings.algorithm = dither_core::Algorithm::default();
                    self.family = catalog::Fam::Diffusion;
                }
            }
        }
        // Formats that only make sense for one tool.
        if self.export_format == ExportFormat::Txt && tool != Tool::Ascii {
            self.export_format = ExportFormat::Png;
        }
    }
    fn new(ctx: &egui::Context, prefs: Prefs) -> Self {
        let crash_notice = logging::take_unseen_crash();
        if let Some(c) = &crash_notice {
            log::warn!("previous run crashed, report at {}", c.display());
        }
        let accent = Accent::new(prefs.accent.map_or(theme::default_accent(), |c| {
            egui::Color32::from_rgb(c[0], c[1], c[2])
        }));
        theme::apply(ctx, accent);
        let settings = Settings::default();
        Self {
            worker: Worker::spawn(ctx.clone()),
            library: Library::load(),
            committed: settings.clone(),
            settings,
            source: None,
            quality: PreviewQuality::Medium,
            generation: 0,
            shown_generation: 0,
            busy: false,
            last_millis: 0,
            tex_result: None,
            tex_original: None,
            compare: Compare::Split,
            split: 0.5,
            zoom: None,
            fit_zoom: 1.0,
            family: catalog::Fam::Diffusion,
            algo: ui_algo::Browser::default(),
            palette: commands::Palette::default(),
            inspector_left_top: egui::Pos2::ZERO,
            selected_effect: None,
            selected_light: None,
            light_focus: false,
            selected_swatch: 0,
            extract_count: 8,
            status: crate::i18n::t("Pronto", "Ready").into(),
            prefs,
            accent,
            undo: Vec::new(),
            redo: Vec::new(),
            preset_name: None,
            project_path: None,
            import_report: None,
            show_settings: false,
            show_dialog: false,
            palette_editor: None,
            video: None,
            view_video: false,
            ffmpeg_ok: None,
            video_opts: VideoExportUi::default(),
            dialog_tab: DialogTab::Export,
            export_format: ExportFormat::Png,
            export_scale: 1,
            svg_ink_only: false,
            export_path: String::new(),
            crash_notice,
            batch_input: None,
            batch_output: None,
            batch_format: ExportFormat::Png,
            batch: None,
            logged_status: String::new(),
        }
    }

    pub fn set_accent(&mut self, ctx: &egui::Context, c: egui::Color32) {
        self.accent = Accent::new(c);
        self.prefs.accent = if c == theme::default_accent() {
            None
        } else {
            Some([c.r(), c.g(), c.b()])
        };
        self.prefs.save();
        theme::apply(ctx, self.accent);
    }

    // ---------- image ----------

    pub fn open_image(&mut self, ctx: &egui::Context) {
        let mut dialog = rfd::FileDialog::new()
            .add_filter(
                crate::i18n::t("Immagini e video", "Images and videos"),
                &[
                    "png", "jpg", "jpeg", "mp4", "mov", "m4v", "mkv", "webm", "avi", "gif",
                ],
            )
            .add_filter(
                crate::i18n::t("Immagini", "Images"),
                &["png", "jpg", "jpeg"],
            )
            .add_filter("Video", &["mp4", "mov", "m4v", "mkv", "webm", "avi", "gif"]);
        if let Some(dir) = &self.prefs.last_open_dir {
            dialog = dialog.set_directory(dir);
        }
        if let Some(path) = dialog.pick_file() {
            self.load_image(ctx, path);
        }
    }

    /// Open any supported file: project, external preset/project, video or image.
    pub fn open_path(&mut self, ctx: &egui::Context, path: PathBuf) {
        if has_ext(&path, &[dither_core::project::EXTENSION]) {
            self.open_project(ctx, &path);
        } else if has_ext(&path, &[compat::PRESET_EXT, compat::PROJECT_EXT]) {
            self.import_external(ctx, &path);
        } else {
            self.load_image(ctx, path);
        }
    }

    /// Start from a blank canvas instead of a photo (for light layers and generators).
    /// The source path records the canvas so a saved project can recreate it.
    pub fn new_canvas(&mut self, ctx: &egui::Context, w: u32, h: u32, color: dither_core::Rgb) {
        let path = PathBuf::from(canvas_name(w, h, color));
        self.video = None;
        self.view_video = false;
        let img = Image::new(w.max(1), h.max(1), [color.0, color.1, color.2, 255]);
        self.status = crate::trf!("Nuova tela {w}×{h}", "New canvas {w}×{h}");
        self.tex_original = Some(to_texture(ctx, "original", &img));
        self.tex_result = None;
        self.zoom = None;
        let full = Arc::new(img);
        self.source = Some(Source {
            path,
            preview: full.clone(),
            full,
            factor: 1,
        });
        self.rebuild_preview_source();
        self.request();
    }

    /// Unload the image or video.
    pub fn close_media(&mut self) {
        self.video = None;
        self.view_video = false;
        self.source = None;
        self.tex_original = None;
        self.tex_result = None;
        self.zoom = None;
    }

    pub fn load_image(&mut self, ctx: &egui::Context, path: PathBuf) {
        if let Some((w, h, c)) = parse_canvas(&path) {
            self.new_canvas(ctx, w, h, c);
            return;
        }
        if video_io::is_video(&path) {
            self.open_video(ctx, path);
            return;
        }
        self.video = None;
        self.view_video = false;
        match io::load(&path) {
            Ok(img) => {
                self.status = crate::trf!(
                    "Aperta {} ({}×{})",
                    "Opened {} ({}×{})",
                    path.display(),
                    img.width(),
                    img.height()
                );
                if let Some(dir) = path.parent() {
                    self.prefs.last_open_dir = Some(dir.to_path_buf());
                    self.prefs.save();
                }
                self.tex_original = Some(to_texture(ctx, "original", &img));
                self.tex_result = None;
                self.zoom = None;
                let full = Arc::new(img);
                self.source = Some(Source {
                    path,
                    preview: full.clone(),
                    full,
                    factor: 1,
                });
                self.rebuild_preview_source();
                self.request();
            }
            Err(e) => {
                self.status = crate::trf!(
                    "Impossibile aprire {}: {e}",
                    "Can't open {}: {e}",
                    path.display()
                )
            }
        }
    }

    pub fn rebuild_preview_source(&mut self) {
        if self.video.is_some() {
            self.redecode_video_frame();
            return;
        }
        let Some(src) = &mut self.source else { return };
        let long = src.full.width().max(src.full.height());
        let factor = self
            .quality
            .max_side()
            .map_or(1, |m| long.div_ceil(m))
            .max(1);
        src.factor = factor;
        src.preview = if factor > 1 {
            Arc::new(src.full.downscale(factor))
        } else {
            src.full.clone()
        };
    }

    /// Queue a new preview render with the current settings.
    pub fn request(&mut self) {
        let Some(src) = &self.source else { return };
        self.generation += 1;
        let mut settings = self.settings.clone();
        // Keep the look of the pixel scale on a reduced preview.
        let f = src.factor as f32;
        settings.scale = (settings.scale as f32 / f).round().max(1.0) as u32;
        settings.shapes.cell = (settings.shapes.cell as f32 / f).round().max(3.0) as u32;
        if let dither_core::Algorithm::Woodcut {
            spacing, smoothing, ..
        } = &mut settings.algorithm
        {
            *spacing /= f;
            *smoothing /= f;
        }
        // Characters need real pixels to stay readable: ASCII always renders at full size.
        let source = if settings.mode == dither_core::Mode::Ascii {
            src.full.clone()
        } else {
            src.preview.clone()
        };
        let temporal = match &self.video {
            Some(v) if self.view_video => Some((Arc::new(v.timeline.clone()), v.frame)),
            _ => None,
        };
        self.worker.submit(Job {
            generation: self.generation,
            source,
            settings,
            temporal,
        });
        self.busy = true;
    }

    pub fn base_name(&self) -> String {
        self.source
            .as_ref()
            .and_then(|s| s.path.file_stem())
            .map(|s| format!("{}-dither", s.to_string_lossy()))
            .unwrap_or_else(|| "dither".into())
    }

    pub fn file_label(&self) -> Option<(String, String)> {
        self.source.as_ref().map(|s| {
            (
                if parse_canvas(&s.path).is_some() {
                    crate::i18n::t("Nuova tela", "New canvas").to_string()
                } else {
                    s.path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default()
                },
                format!("{}×{}", s.full.width(), s.full.height()),
            )
        })
    }

    // ---------- undo / redo ----------

    /// Record a settings change once the user lets go (slider drags coalesce).
    fn commit_history(&mut self, ctx: &egui::Context) {
        let dragging = ctx.input(|i| i.pointer.any_down());
        // A thumbnail preview in the algorithm browser is not a change yet.
        if self.algo.hover_restore.is_some() {
            return;
        }
        if !dragging && self.settings != self.committed {
            self.undo.push(std::mem::replace(
                &mut self.committed,
                self.settings.clone(),
            ));
            if self.undo.len() > 200 {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
    }

    pub fn undo(&mut self) {
        if let Some(prev) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.settings, prev));
            self.committed = self.settings.clone();
            self.selected_effect = None;
            self.request();
        }
    }

    pub fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.settings, next));
            self.committed = self.settings.clone();
            self.selected_effect = None;
            self.request();
        }
    }

    // ---------- presets ----------

    pub fn save_preset(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Preset Dither Forge", &["json"])
            .set_file_name(format!(
                "{}.json",
                self.preset_name.as_deref().unwrap_or("preset")
            ))
            .save_file()
        else {
            return;
        };
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let preset = Preset::new(name.clone(), self.settings.clone());
        self.status = match std::fs::write(&path, preset.to_json()) {
            Ok(()) => {
                self.preset_name = Some(name);
                crate::trf!("Preset salvato in {}", "Preset saved to {}", path.display())
            }
            Err(e) => crate::trf!(
                "Impossibile salvare il preset: {e}",
                "Can't save the preset: {e}"
            ),
        };
    }

    pub fn load_preset(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Preset Dither Forge", &["json"])
            .pick_file()
        else {
            return;
        };
        let loaded = std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|s| Preset::from_json(&s));
        match loaded {
            Ok(p) => {
                self.status = crate::trf!("Preset «{}» caricato", "Preset «{}» loaded", p.name);
                self.settings = p.settings;
                self.preset_name = Some(p.name);
                self.family = catalog::identify(&self.settings.algorithm).0;
                self.selected_effect = None;
                self.request();
            }
            Err(e) => {
                self.status = crate::trf!(
                    "Impossibile caricare il preset {}: {e}",
                    "Can't load the preset {}: {e}",
                    path.display()
                )
            }
        }
    }

    // ---------- palettes ----------

    pub fn import_palettes(&mut self) {
        let Some(paths) = rfd::FileDialog::new()
            .add_filter("Palette", PALETTE_IMPORT_EXTS)
            .pick_files()
        else {
            return;
        };
        let (mut ok, mut failed) = (0, Vec::new());
        let mut last = None;
        for path in &paths {
            let parsed = read_palette(path);
            match parsed.and_then(|p| self.library.add(p.clone()).map(|()| p)) {
                Ok(p) => {
                    ok += 1;
                    last = Some(p);
                }
                Err(e) => failed.push(format!("{}: {e}", path.display())),
            }
        }
        if let Some(p) = last {
            self.settings.palette = p;
            self.request();
        }
        self.status = if failed.is_empty() {
            crate::trf!(
                "{ok} palette importate nella libreria",
                "{ok} palettes imported into the library"
            )
        } else {
            crate::trf!(
                "Importate {ok}, non riuscite {}: {}",
                "Imported {ok}, failed {}: {}",
                failed.len(),
                failed.join("; ")
            )
        };
    }

    pub fn export_palette(&mut self) {
        let p = &self.settings.palette;
        let Some(path) = palette_save_dialog(&p.name) else {
            return;
        };
        self.status = match write_palette(p, &path) {
            Ok(()) => crate::trf!(
                "Palette salvata in {}",
                "Palette saved to {}",
                path.display()
            ),
            Err(e) => crate::trf!(
                "Impossibile salvare la palette: {e}",
                "Can't save the palette: {e}"
            ),
        };
    }

    pub fn extract_palette(&mut self) {
        if let Some(src) = &self.source {
            let p = Palette::extract(&src.full, self.extract_count);
            self.status = crate::trf!(
                "Estratti {} colori dall'immagine",
                "Extracted {} colours from the image",
                p.colors.len()
            );
            self.settings.palette = p;
            self.request();
        }
    }

    fn log_status(&mut self) {
        if self.status != self.logged_status {
            let lower = self.status.to_lowercase();
            if [
                "impossibile",
                crate::i18n::t("non riusc", "failed"),
                "errore",
                "crash",
                "fallit",
            ]
            .iter()
            .any(|w| lower.contains(w))
            {
                log::warn!("{}", self.status);
            } else {
                log::info!("{}", self.status);
            }
            self.logged_status = self.status.clone();
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        use egui::{Key, KeyboardShortcut, Modifiers};
        let undo = KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);
        let redo = KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
        let redo_y = KeyboardShortcut::new(Modifiers::COMMAND, Key::Y);
        let open = KeyboardShortcut::new(Modifiers::COMMAND, Key::O);
        let export = KeyboardShortcut::new(Modifiers::COMMAND, Key::E);
        let save_as = KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::S);
        let save = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);
        let palette = KeyboardShortcut::new(Modifiers::COMMAND, Key::K);
        if ctx.input_mut(|i| i.consume_shortcut(&palette)) {
            self.palette.toggle();
        }
        if ctx.input_mut(|i| i.consume_shortcut(&save_as)) {
            self.save_project(true);
        } else if ctx.input_mut(|i| i.consume_shortcut(&save)) {
            self.save_project(false);
        }
        // Check the longer shortcut first so Ctrl+Shift+Z isn't eaten by Ctrl+Z.
        if ctx.input_mut(|i| i.consume_shortcut(&redo) || i.consume_shortcut(&redo_y)) {
            self.redo();
        } else if ctx.input_mut(|i| i.consume_shortcut(&undo)) {
            self.undo();
        }
        if ctx.input_mut(|i| i.consume_shortcut(&open)) {
            self.open_image(ctx);
        }
        if ctx.input_mut(|i| i.consume_shortcut(&export)) && self.source.is_some() {
            self.show_dialog = true;
            self.dialog_tab = DialogTab::Export;
        }
        // Files dropped on the window: a project or preset first, otherwise an image.
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .filter(|p| !p.as_os_str().is_empty())
                .collect()
        });
        let special = [
            dither_core::project::EXTENSION,
            compat::PRESET_EXT,
            compat::PROJECT_EXT,
        ];
        if let Some(p) = dropped.iter().find(|p| has_ext(p, &special)) {
            self.open_path(ctx, p.clone());
            return;
        }
        if let Some(p) = dropped.into_iter().find(|p| {
            video_io::is_video(p)
                || p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                    matches!(e.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg")
                })
        }) {
            self.load_image(ctx, p);
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if let Some(done) = self.worker.poll() {
            if done.generation >= self.shown_generation {
                self.shown_generation = done.generation;
                match &done.image {
                    Ok(img) => {
                        self.tex_result = Some(to_texture(&ctx, "result", img));
                        self.last_millis = done.millis;
                    }
                    Err(e) => self.status = crate::trf!("Errore: {e}", "Error: {e}"),
                }
            }
            if done.generation == self.generation {
                self.busy = false;
            }
        }
        self.shortcuts(&ctx);
        self.video_tick(&ctx);
        ui_algo::tick(self, &ctx);

        let before = self.settings.clone();
        let tl_before = self.video.as_ref().map(|v| v.timeline.clone());
        ui_shell::top_bar(self, ui);
        ui_shell::rail(self, ui);
        ui_shell::footer(self, ui);
        ui_timeline::timeline(self, ui);
        ui_inspector::inspector(self, ui);
        ui_canvas::canvas(self, ui);
        ui_algo::window(self, &ctx);
        commands::palette_window(self, &ctx);
        ui_dialogs::windows(self, &ctx);
        self.video_autokey(&before);
        let tl_changed = self.video.as_ref().map(|v| v.timeline.clone()) != tl_before;
        if self.settings != before || tl_changed {
            self.request();
        }
        self.commit_history(&ctx);
        self.log_status();
    }
}

/// Options of the video export, kept between exports.
pub struct VideoExportUi {
    pub format: video_io::VideoFormat,
    pub crf: u32,
    pub full_chroma: bool,
    pub keep_audio: bool,
    pub gif_fps: f64,
}

impl Default for VideoExportUi {
    fn default() -> Self {
        Self {
            format: video_io::VideoFormat::Mp4,
            crf: 16,
            full_chroma: false,
            keep_audio: true,
            gif_fps: 15.0,
        }
    }
}

fn has_ext(p: &std::path::Path, exts: &[&str]) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| exts.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

pub fn to_texture(ctx: &egui::Context, name: &str, img: &Image) -> egui::TextureHandle {
    let size = [img.width() as usize, img.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, img.as_rgba8());
    ctx.load_texture(name, color, egui::TextureOptions::NEAREST)
}

/// File-like name of a blank canvas: `tela_1920x1080_000000`.
pub fn canvas_name(w: u32, h: u32, c: dither_core::Rgb) -> String {
    format!("tela_{w}x{h}_{}", c.to_hex().trim_start_matches('#'))
}

/// The canvas described by a path written by [`canvas_name`] (only when no such file exists).
pub fn parse_canvas(path: &std::path::Path) -> Option<(u32, u32, dither_core::Rgb)> {
    if path.exists() {
        return None;
    }
    let name = path.file_name()?.to_str()?;
    let rest = name.strip_prefix("tela_")?;
    let (size, hex) = rest.split_once('_')?;
    let (w, h) = size.split_once('x')?;
    let (w, h): (u32, u32) = (w.parse().ok()?, h.parse().ok()?);
    if w == 0 || h == 0 || w > 16384 || h > 16384 {
        return None;
    }
    Some((w, h, dither_core::Rgb::from_hex(&format!("#{hex}"))?))
}

/// Extensions offered when importing palettes.
pub const PALETTE_IMPORT_EXTS: &[&str] = &["json", "gpl", "ase", "pal", "hex", "txt", "png"];

/// Read a palette file in any supported format (a PNG is read as a swatch image).
pub fn read_palette(path: &std::path::Path) -> Result<Palette, String> {
    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| crate::i18n::t("Importata", "Imported").into());
    let found = if has_ext(path, &["png"]) {
        let img = io::load(path).map_err(|e| e.to_string())?;
        dither_core::palette_edit::from_swatch_image(&name, &img)
    } else {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        dither_core::palette_edit::parse_bytes(&name, &bytes)
    };
    found.ok_or_else(|| crate::i18n::t("nessun colore trovato", "no colours found").to_string())
}

/// Save dialog listing every palette format we write.
pub fn palette_save_dialog(name: &str) -> Option<PathBuf> {
    use dither_core::palette_edit::PaletteFormat as F;
    let mut d = rfd::FileDialog::new();
    for (label, f) in [
        (crate::i18n::t("Palette JSON", "JSON palette"), F::Json),
        ("GIMP / Inkscape / Krita (.gpl)", F::Gpl),
        ("Adobe Swatch Exchange (.ase)", F::Ase),
        (
            crate::i18n::t("Lista hex (Lospec)", "Hex list (Lospec)"),
            F::Hex,
        ),
        ("JASC / PaintShop / Aseprite (.pal)", F::Jasc),
        ("Paint.NET (.txt)", F::PaintNet),
    ] {
        d = d.add_filter(label, &[f.ext()]);
    }
    d.set_file_name(format!("{name}.json")).save_file()
}

/// Write `p` in the format given by the file extension (JSON when unknown).
pub fn write_palette(p: &Palette, path: &std::path::Path) -> std::io::Result<()> {
    use dither_core::palette_edit::{encode, PaletteFormat};
    let f = path
        .extension()
        .and_then(|e| PaletteFormat::from_ext(&e.to_string_lossy()))
        .unwrap_or(PaletteFormat::Json);
    std::fs::write(path, encode(p, f))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canvas_name_roundtrip() {
        let c = dither_core::Rgb(0x12, 0xab, 0xff);
        let name = canvas_name(1920, 1080, c);
        assert_eq!(name, "tela_1920x1080_12abff");
        assert_eq!(
            parse_canvas(std::path::Path::new(&name)),
            Some((1920, 1080, c))
        );
        assert_eq!(parse_canvas(std::path::Path::new("foto.png")), None);
        assert_eq!(parse_canvas(std::path::Path::new("tela_0x10_000000")), None);
    }
}
