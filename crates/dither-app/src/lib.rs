//! dither-forge app (desktop and Android). All image processing lives in `dither-core`; this crate is
//! only UI: it owns the settings, sends them to a worker thread that calls
//! `dither_core::process`, and shows the result. Look and layout follow the «Forgia»
//! design (see `theme.rs`).

#[cfg(target_os = "android")]
pub mod android;
mod app;
mod autosave;
mod batch;
mod catalog;
mod commands;
mod files;
mod history;
mod i18n;
mod keyboard;
mod library;
mod logging;
mod looks;
mod lut_io;
mod media;
mod palette_editor;
mod palette_io;
mod prefs;
mod project_io;
mod theme;
mod ui_algo;
mod ui_algo_params;
mod ui_ascii;
mod ui_canvas;
mod ui_chain;
mod ui_dialogs;
mod ui_effects;
mod ui_inspector;
mod ui_layout;
mod ui_light;
mod ui_phone;
mod ui_remap;
mod ui_shapes;
mod ui_shell;
mod ui_timeline;
mod video;
mod video_cache;
mod video_io;
mod widgets;
mod worker;

pub use app::{App, Compare, DialogTab, ExportFormat, PreviewQuality, Source, Tool, VideoExportUi};
use eframe::egui;
pub use media::{parse_canvas, to_texture};
pub use palette_io::{palette_save_dialog, read_palette, write_palette, PALETTE_IMPORT_EXTS};
use prefs::Prefs;
use std::path::PathBuf;

/// Start the app with the platform's window options; `initial` is a file to open.
pub fn run(mut options: eframe::NativeOptions, initial: Option<PathBuf>) -> eframe::Result {
    logging::install_panic_hook();
    let prefs = Prefs::load();
    i18n::set(prefs.language.unwrap_or_else(i18n::Lang::system));
    let level = logging::level_from_env_and_args().or(prefs.level());
    if let Err(e) = logging::set_level(level) {
        eprintln!("logging disabled: {e}");
    }
    options.viewport = options.viewport.with_title("Dither Forge");
    #[cfg(target_os = "android")]
    use android::run_native;
    #[cfg(not(target_os = "android"))]
    use eframe::run_native;
    run_native(
        "dither-forge",
        options,
        Box::new(move |cc| {
            theme::install_fonts(&cc.egui_ctx);
            files::init(&cc.egui_ctx);
            let mut app = App::new(&cc.egui_ctx, prefs);
            match initial {
                Some(path) => app.open_path(&cc.egui_ctx, path),
                None => app.restore_session(&cc.egui_ctx),
            }
            Ok(Box::new(app))
        }),
    )
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        // So windows, menus and the layout stay clear of the system bars.
        #[cfg(target_os = "android")]
        {
            let [left, top, right, bottom] = android::insets(ctx);
            raw.safe_area_insets = Some(egui::SafeAreaInsets(egui::epaint::MarginF32 {
                left,
                right,
                top,
                bottom,
            }));
        }
        #[cfg(not(target_os = "android"))]
        if theme::touch() {
            ui_canvas::mouse_as_finger(ctx, raw);
            keyboard::pretend(ctx, raw);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if let Some(done) = self.worker.poll() {
            if done.generation >= self.shown_generation {
                self.shown_generation = done.generation;
                match &done.image {
                    Ok(img) => {
                        self.result_img = Some(std::sync::Arc::new(img.clone()));
                        self.refresh_result(&ctx);
                        self.last_millis = done.millis;
                    }
                    Err(e) => self.status = crate::trf!("Errore: {e}", "Error: {e}"),
                }
            }
        }
        #[cfg(target_os = "android")]
        android::tick(&ctx);
        commands::shortcuts(self, &ctx);
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::BrowserBack))
            && !ui_phone::go_back(self, &ctx)
        {
            // Keep the work: the app goes to the background instead of closing.
            #[cfg(target_os = "android")]
            android::to_background();
        }
        self.open_dropped(&ctx);
        self.video_tick(&ctx);
        ui_algo::tick(self, &ctx);

        let before = self.settings.clone();
        let tl_before = self.video.as_ref().map(|v| v.timeline.clone());
        ui_layout::safe_area(ui);
        self.form = ui_layout::Form::of(&ctx);
        if self.form != ui_layout::Form::Narrow {
            self.immersive = false;
            ui_shell::top_bar(self, ui);
        }
        ui_layout::panels(self, ui);
        ui_canvas::canvas(self, ui);
        ui_phone::menu(self, &ctx);
        ui_algo::window(self, &ctx);
        if std::mem::take(&mut self.remap_dirty) {
            self.refresh_result(&ctx);
        }
        commands::palette_window(self, &ctx);
        ui_dialogs::windows(self, &ctx);
        // After the UI, so desktop dialogs (answered at once) act in the same frame.
        self.poll_files(&ctx);
        self.video_autokey(&before);
        let tl_changed = self.video.as_ref().map(|v| v.timeline.clone()) != tl_before;
        if self.settings != before || tl_changed {
            self.request();
        }
        self.commit_history(&ctx);
        self.autosave(&ctx);
        keyboard::end_frame(&ctx);
        self.log_status();
    }
}
