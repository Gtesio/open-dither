//! Opening images, videos and blank canvases.

use crate::i18n::t;
use crate::video_io;
use crate::{App, Source};
use dither_core::compat;
use dither_core::io::{self, has_ext};
use dither_core::Image;

// Keys of the file pickers asked by menu commands, answered in `App::poll_files`.
pub const OPEN_MEDIA: &str = "open-media";
pub const OPEN_VIDEO: &str = "open-video";
pub const OPEN_PROJECT: &str = "open-project";
pub const SAVE_PROJECT: &str = "save-project";
pub const IMPORT_EXTERNAL: &str = "import-external";
pub const SAVE_PRESET: &str = "save-preset";
pub const LOAD_PRESET: &str = "load-preset";
pub const EXPORT_LUT: &str = "export-lut";
pub const IMPORT_PALETTES: &str = "import-palettes";
pub const EXPORT_PALETTE: &str = "export-palette";
pub const EXPORT: &str = "export";
use eframe::egui;
use std::path::PathBuf;
use std::sync::Arc;

impl App {
    /// Rebuilds the result texture and colour shares from the last result image,
    /// dimming everything but the highlighted palette colour.
    pub fn refresh_result(&mut self, ctx: &egui::Context) {
        let Some(img) = self.result_img.clone() else {
            return;
        };
        let pal = &self.settings.palette;
        self.presence = self.settings.remap.presence(pal, &img);
        let tex = match self
            .highlight
            .and_then(|i| pal.colors.get(i).map(|&c| (i, c)))
        {
            Some((i, base)) => {
                let o = self.settings.remap.output(i, base);
                let mut dim = (*img).clone();
                for p in dim.pixels_mut() {
                    if [p[0], p[1], p[2]] != [o.0, o.1, o.2] {
                        let g = ((p[0] as u16 + p[1] as u16 + p[2] as u16) / 3 / 4 + 20) as u8;
                        *p = [g, g, g, p[3]];
                    }
                }
                to_texture(ctx, "result", &dim)
            }
            None => to_texture(ctx, "result", &img),
        };
        self.tex_result = Some(tex);
    }

    /// Open files dropped on the window: a project or preset first, otherwise an image.
    pub fn open_dropped(&mut self, ctx: &egui::Context) {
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
        if let Some(p) = dropped
            .into_iter()
            .find(|p| video_io::is_video(p) || has_ext(p, io::IMAGE_EXTS))
        {
            self.load_image(ctx, p);
        }
    }

    /// Act on the answers of file pickers asked by menu commands.
    pub fn poll_files(&mut self, ctx: &egui::Context) {
        use crate::files::{take, take_all};
        if let Some(p) = take(OPEN_MEDIA) {
            self.load_image(ctx, p);
        }
        if let Some(p) = take(OPEN_VIDEO) {
            self.open_video(ctx, p);
        }
        if let Some(p) = take(OPEN_PROJECT) {
            self.open_project(ctx, &p);
        }
        if let Some(p) = take(SAVE_PROJECT) {
            self.write_project(p);
        }
        if let Some(p) = take(IMPORT_EXTERNAL) {
            self.import_external(ctx, &p);
        }
        if let Some(p) = take(SAVE_PRESET) {
            self.write_preset(p);
        }
        if let Some(p) = take(LOAD_PRESET) {
            self.read_preset(p);
        }
        if let Some(p) = take(EXPORT_LUT) {
            self.write_mapping_lut(p);
        }
        if let Some(p) = take_all(IMPORT_PALETTES) {
            self.import_palette_files(p);
        }
        if let Some(p) = take(EXPORT_PALETTE) {
            self.write_current_palette(p);
        }
        if let Some(p) = take(EXPORT) {
            crate::ui_dialogs::export_to(self, p);
        }
    }

    pub fn open_image(&mut self) {
        crate::files::Dialog::new()
            .filter(
                t("Immagini e video", "Images and videos"),
                &[io::IMAGE_EXTS, video_io::VIDEO_EXTS].concat(),
            )
            .filter(t("Immagini", "Images"), io::IMAGE_EXTS)
            .filter("Video", video_io::VIDEO_EXTS)
            .directory(self.prefs.last_open_dir.as_ref())
            .open(OPEN_MEDIA);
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
        self.video = None;
        self.view_video = false;
        let img = Image::new(w.max(1), h.max(1), [color.0, color.1, color.2, 255]);
        self.status = crate::trf!("Nuova tela {w}×{h}", "New canvas {w}×{h}");
        self.set_image(ctx, PathBuf::from(canvas_name(w, h, color)), img);
    }

    /// Make `img` the source and render it.
    fn set_image(&mut self, ctx: &egui::Context, path: PathBuf, img: Image) {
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

    /// Start over: no image, default settings.
    pub fn new_project(&mut self) {
        self.close_media();
        self.settings = dither_core::Settings::default();
        self.light_focus = false;
        self.selected_effect = None;
        self.preset_name = None;
        self.project_path = None;
        self.status = t("Nuovo progetto", "New project").into();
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
                self.set_image(ctx, path, img);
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
