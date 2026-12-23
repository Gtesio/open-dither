//! Application state and the preview render requests.

use crate::batch::BatchJob;
use crate::history::History;
use crate::i18n::t;
use crate::library::Library;
use crate::media::parse_canvas;
use crate::prefs::Prefs;
use crate::theme::{self, Accent};
use crate::worker::{Job, Worker};
use crate::{catalog, commands, logging, palette_editor, project_io, ui_algo, video};
use dither_core::io;
use dither_core::{Image, Settings};
use eframe::egui;
use std::path::PathBuf;
use std::sync::Arc;

/// How much the live preview is reduced to stay responsive. Export is always full size.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PreviewQuality {
    Low,
    Medium,
    Full,
}

impl PreviewQuality {
    /// Longest side of the preview, in pixels.
    pub fn max_side(self) -> Option<u32> {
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

/// Inspector tools. Derived from the settings (mode and algorithm), see [`App::tool`].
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
            ExportFormat::Sequence => t("sequenza PNG", "PNG sequence"),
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
    pub last_millis: u128,
    pub tex_result: Option<egui::TextureHandle>,
    /// Last result image, kept for the colour shares and the highlight view.
    pub result_img: Option<std::sync::Arc<dither_core::Image>>,
    /// Share (%) of each palette colour in the result.
    pub presence: Vec<f32>,
    /// Palette colour whose pixels are highlighted on the canvas.
    pub highlight: Option<usize>,
    pub remap_advanced: bool,
    /// The mapping or highlight changed: rebuild the result texture next frame.
    pub remap_dirty: bool,
    pub tex_original: Option<egui::TextureHandle>,
    pub compare: Compare,
    /// Split position, 0..1 of the image width.
    pub split: f32,
    /// None = fit to window.
    pub zoom: Option<f32>,
    pub fit_zoom: f32,
    pub algo: ui_algo::Browser,
    /// Floating palette library: open flag and dragged position.
    pub pal_pick: (bool, Option<egui::Pos2>),
    /// Command palette (Ctrl+K).
    pub palette: commands::Palette,
    /// Top left corner of the inspector, where pop-overs attach.
    pub inspector_left_top: egui::Pos2,
    pub selected_effect: Option<usize>,
    pub selected_light: Option<usize>,
    /// The Light tool is open (light layers work with every render mode).
    pub light_focus: bool,
    /// Left panel: processing chain or look library.
    pub left_tab: crate::ui_chain::LeftTab,
    /// Layout for the current window width (see `ui_layout`).
    pub form: crate::ui_layout::Form,
    /// Phone layout: the open tool and whether its panel is showing.
    pub sheet_tab: crate::ui_phone::SheetTab,
    pub sheet_open: bool,
    pub sheet_height: Option<f32>,
    /// Phone layout: the menu drawer is open.
    pub menu_open: bool,
    /// Phone layout: only the photo, no bars (tap it to go back).
    pub immersive: bool,
    /// Where the image was drawn last, to keep the point under the fingers still.
    pub img_rect: egui::Rect,
    pub touch: crate::ui_canvas::Touch,
    /// Double tap on the photo: zoom there (or back to fit) next frame.
    pub touch_zoom: Option<egui::Pos2>,
    pub toast: crate::ui_canvas::Toast,
    /// Last file exported, offered for sharing on Android.
    pub last_export: Option<PathBuf>,
    /// Tablet portrait layout: the chain drawer is open.
    pub show_chain: bool,
    /// Effect being dragged in the chain panel.
    pub chain_drag: Option<usize>,
    pub looks: crate::looks::Looks,
    pub selected_swatch: usize,
    pub extract_count: usize,
    pub status: String,
    pub prefs: Prefs,
    pub accent: Accent,
    pub history: History,
    pub autosave: crate::autosave::Autosave,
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
    pub batch_format: io::BatchFormat,
    pub batch: Option<BatchJob>,
    /// Last status line written to the log, so each message is logged once.
    logged_status: String,
}

/// Options of the video export, kept between exports.
pub struct VideoExportUi {
    pub crf: u32,
    pub full_chroma: bool,
    pub keep_audio: bool,
    pub gif_fps: f64,
}

impl Default for VideoExportUi {
    fn default() -> Self {
        Self {
            crf: 16,
            full_chroma: false,
            keep_audio: true,
            gif_fps: 15.0,
        }
    }
}

impl App {
    /// The tool open in the inspector.
    pub fn tool(&self) -> Tool {
        if self.light_focus {
            return Tool::Light;
        }
        self.mode_tool()
    }

    /// The tool matching the render mode (and algorithm) of the settings.
    pub fn mode_tool(&self) -> Tool {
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
            }
            Tool::Dither => {
                self.settings.mode = Mode::Dither;
                if is_woodcut {
                    self.settings.algorithm = dither_core::Algorithm::default();
                }
            }
        }
        // Formats that only make sense for one tool.
        if self.export_format == ExportFormat::Txt && tool != Tool::Ascii {
            self.export_format = ExportFormat::Png;
        }
    }
    pub fn new(ctx: &egui::Context, prefs: Prefs) -> Self {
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
            history: History::new(&settings),
            autosave: Default::default(),
            settings,
            source: None,
            quality: PreviewQuality::Medium,
            generation: 0,
            shown_generation: 0,
            last_millis: 0,
            tex_result: None,
            result_img: None,
            presence: Vec::new(),
            highlight: None,
            remap_advanced: false,
            remap_dirty: false,
            tex_original: None,
            // With a finger, holding the photo shows the original.
            compare: if theme::touch() {
                Compare::Result
            } else {
                Compare::Split
            },
            split: 0.5,
            zoom: None,
            fit_zoom: 1.0,
            algo: ui_algo::Browser::default(),
            pal_pick: (false, None),
            palette: commands::Palette::default(),
            inspector_left_top: egui::Pos2::ZERO,
            selected_effect: None,
            selected_light: None,
            light_focus: false,
            left_tab: crate::ui_chain::LeftTab::default(),
            form: Default::default(),
            sheet_tab: Default::default(),
            sheet_open: true,
            sheet_height: None,
            menu_open: false,
            immersive: false,
            img_rect: egui::Rect::NOTHING,
            touch: Default::default(),
            touch_zoom: None,
            toast: Default::default(),
            last_export: None,
            show_chain: false,
            chain_drag: None,
            looks: crate::looks::Looks::load(),
            selected_swatch: 0,
            extract_count: 8,
            status: t("Pronto", "Ready").into(),
            prefs,
            accent,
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
            batch_format: io::BatchFormat::Png,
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

    /// The current settings for a preview reduced by `factor`, keeping the look of
    /// pixel-sized values.
    pub fn preview_settings(&self, factor: u32) -> Settings {
        scaled_settings(&self.settings, factor.max(1) as f32)
    }

    /// Queue a new preview render with the current settings.
    pub fn request(&mut self) {
        let Some(src) = &self.source else { return };
        self.generation += 1;
        let settings = self.preview_settings(src.factor);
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
    }

    /// A preview render is pending.
    pub fn busy(&self) -> bool {
        self.generation != self.shown_generation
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
                    t("Nuova tela", "New canvas").to_string()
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

    pub fn log_status(&mut self) {
        if self.status != self.logged_status {
            let lower = self.status.to_lowercase();
            if [
                "impossibile",
                t("non riusc", "failed"),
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
}

/// `settings` for an image reduced by `f`, keeping the look of pixel-sized values.
pub fn scaled_settings(settings: &Settings, f: f32) -> Settings {
    let mut settings = settings.clone();
    let f = f.max(1.0);
    let full_scale = settings.scale.max(1) as f32;
    settings.scale = (settings.scale as f32 / f).round().max(1.0) as u32;
    settings.shapes.cell = (settings.shapes.cell as f32 / f).round().max(3.0) as u32;
    if let dither_core::Algorithm::Woodcut {
        spacing, smoothing, ..
    } = &mut settings.algorithm
    {
        *spacing = (*spacing / f).max(2.0);
        *smoothing /= f;
    }
    // Snow keeps the same flakes: only its cells shrink with the picture. Before the
    // dither, the picture is already reduced by the pixel scale.
    let work = match settings.active_mode() {
        dither_core::Mode::Dither => f * settings.scale as f32 / full_scale,
        _ => f,
    };
    for l in &mut settings.effects {
        if let dither_core::Effect::Snow { pixel, .. } = &mut l.effect {
            *pixel /= match l.stage {
                dither_core::Stage::Before => work,
                dither_core::Stage::After => f,
            };
        }
    }
    settings
}

#[cfg(test)]
mod tests {
    use super::*;
    use dither_core::{Effect, Layer, Stage};

    #[test]
    fn preview_snow_keeps_its_flakes() {
        let snow = |stage| {
            let effect = Effect::all()
                .into_iter()
                .find(|e| matches!(e, Effect::Snow { .. }))
                .unwrap();
            Layer {
                stage,
                ..Layer::new(effect)
            }
        };
        let settings = Settings {
            scale: 4,
            effects: vec![snow(Stage::Before), snow(Stage::After)],
            ..Default::default()
        };
        let cells: Vec<f32> = scaled_settings(&settings, 2.0)
            .effects
            .iter()
            .map(|l| match l.effect {
                Effect::Snow { pixel, .. } => pixel,
                _ => unreachable!(),
            })
            .collect();
        // Before the dither the picture has the same size as in the export.
        assert_eq!(cells, [3.0, 1.5]);
    }
}
