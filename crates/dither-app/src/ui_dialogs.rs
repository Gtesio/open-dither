//! Export / batch dialog, settings, palette library and the crash notice.

use crate::batch::{BatchJob, FileState};
use crate::files;
use crate::i18n::t;
use crate::theme;
use crate::ui_layout::Form;
use crate::widgets;
use crate::{logging, App, DialogTab, ExportFormat, Tool};
use dither_core::export::{svg_of, SvgColors};
use dither_core::io::{self, BatchFormat};
use eframe::egui::{self, Color32, RichText, Stroke, Vec2};
use std::path::PathBuf;

pub fn windows(app: &mut App, ctx: &egui::Context) {
    crash_notice(app, ctx);
    import_report(app, ctx);
    if app.show_dialog {
        export_dialog(app, ctx);
    }
    if app.show_settings {
        settings(app, ctx);
    }
    crate::palette_editor::window(app, ctx);
}

fn import_report(app: &mut App, ctx: &egui::Context) {
    let Some(r) = &app.import_report else {
        return;
    };
    let mut open = true;
    egui::Window::new(crate::trf!("Importato «{}»", "Imported «{}»", r.name))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .min_width(420.0f32.min(ctx.content_rect().width() - 40.0))
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(t(
                "Il file è stato importato. Alcune parti sono state adattate \
                    o non sono ancora disponibili:",
                "The file was imported. Some parts were adapted or aren't \
                    available yet:",
            ));
            ui.add_space(4.0);
            for n in &r.notes {
                ui.label(RichText::new(format!("•  {n}")).color(theme::TEXT_MUTED));
            }
        });
    if !open {
        app.import_report = None;
    }
}

fn crash_notice(app: &mut App, ctx: &egui::Context) {
    let Some(report) = app.crash_notice.clone() else {
        return;
    };
    let mut open = true;
    egui::Window::new(t(
        "Dither Forge si è chiuso inaspettatamente",
        "Dither Forge closed unexpectedly",
    ))
    .open(&mut open)
    .collapsible(false)
    .resizable(false)
    .min_width(470.0f32.min(ctx.content_rect().width() - 40.0))
    .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
    .show(ctx, |ui| {
        ui.label(t(
            "L'ultima sessione si è interrotta. È stato salvato un report \
                    qui:",
            "The last session was interrupted. A report was saved here:",
        ));
        ui.label(RichText::new(report.display().to_string()).monospace());
        ui.label(t(
            "Invialo insieme a una breve descrizione di cosa stavi \
                    facendo.",
            "Send it with a short description of what you were doing.",
        ));
        if !app.prefs.logging {
            ui.label(
                RichText::new(t(
                    "Suggerimento: attiva il log nelle Impostazioni per avere più \
                        dettagli la prossima volta.",
                    "Tip: turn on the log in Settings to get more details next \
                        time.",
                ))
                .color(theme::TEXT_MUTED),
            );
        }
    });
    if !open {
        app.crash_notice = None;
    }
}

fn export_dialog(app: &mut App, ctx: &egui::Context) {
    let mut open = true;
    egui::Window::new("export")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .fixed_size(crate::ui_layout::dialog_size(
            ctx,
            // Taller when the two halves stack (narrow windows).
            Vec2::new(
                840.0,
                if ctx.content_rect().width() < 840.0 {
                    860.0
                } else {
                    560.0
                },
            ),
        ))
        .frame(egui::Frame::window(&ctx.global_style()).inner_margin(0))
        .show(ctx, |ui| {
            // Header with tabs and close.
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        widgets::segmented(
                            ui,
                            &mut app.dialog_tab,
                            &[
                                (DialogTab::Export, t("Esporta", "Export")),
                                (DialogTab::Batch, "Batch"),
                            ],
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("✕").size(14.0))
                                        .min_size(Vec2::splat(theme::hit(0.0)))
                                        .fill(Color32::TRANSPARENT)
                                        .stroke(Stroke::NONE),
                                )
                                .clicked()
                            {
                                open = false;
                            }
                        });
                    });
                });
            widgets::separator(ui);
            let phone = app.form == Form::Narrow;
            // On phones the button stays in reach below the options.
            let foot = phone && app.dialog_tab == DialogTab::Export && app.source.is_some();
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .max_height(ui.available_height() - if foot { 76.0 } else { 0.0 })
                .show(ui, |ui| {
                    match app.dialog_tab {
                        DialogTab::Export => export_tab(app, ui),
                        DialogTab::Batch => batch_tab(app, ui, ctx),
                    }
                    crate::keyboard::reveal(ui);
                });
            if foot {
                widgets::separator(ui);
                egui::Frame::new().inner_margin(12).show(ui, |ui| {
                    ui.spacing_mut().interact_size.y = 50.0;
                    ui.vertical_centered_justified(|ui| export_action(app, ui));
                });
            }
        });
    if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.show_dialog = false;
    }
}

/// Export formats as cards: format, name, description.
fn formats() -> [(ExportFormat, &'static str, &'static str); 7] {
    [
        (
            ExportFormat::Png,
            "PNG",
            t("Immagine senza perdita", "Lossless image"),
        ),
        (
            ExportFormat::Jpg,
            "JPG",
            t("Immagine compressa", "Compressed image"),
        ),
        (
            ExportFormat::Svg,
            "SVG",
            t("Vettoriale, per stampa", "Vector, for print"),
        ),
        (ExportFormat::Mp4, "MP4", t("Video H.264", "H.264 video")),
        (
            ExportFormat::Gif,
            "GIF",
            t("Animazione in loop", "Looping animation"),
        ),
        (
            ExportFormat::Sequence,
            t("Sequenza", "Sequence"),
            t("Un PNG per fotogramma", "One PNG per frame"),
        ),
        (ExportFormat::Txt, "TXT", t("Testo ASCII", "ASCII text")),
    ]
}

fn export_tab(app: &mut App, ui: &mut egui::Ui) {
    let Some(src) = &app.source else {
        egui::Frame::new().inner_margin(24).show(ui, |ui| {
            ui.label(t(
                "Apri prima un'immagine da esportare.",
                "Open an image to export first.",
            ));
        });
        return;
    };
    let video = app.view_is_video();
    let size = match &app.video {
        Some(v) if video => (v.info.width, v.info.height),
        _ => (src.full.width(), src.full.height()),
    };
    let tool = app.tool();
    let available = |f: ExportFormat| match f {
        ExportFormat::Png => true,
        ExportFormat::Jpg => !video,
        ExportFormat::Svg => !video && matches!(tool, Tool::Dither | Tool::Woodcut),
        ExportFormat::Txt => !video && tool == Tool::Ascii,
        ExportFormat::Mp4 | ExportFormat::Gif | ExportFormat::Sequence => video,
    };
    if !available(app.export_format) {
        app.export_format = ExportFormat::Png;
    }
    // Side by side, or stacked when the window is narrow (phones, tablets upright).
    let stacked = ui.available_width() < 820.0;
    let layout = if stacked {
        egui::Layout::top_down(egui::Align::Min)
    } else {
        egui::Layout::left_to_right(egui::Align::Min)
    };
    ui.with_layout(layout, |ui| {
        // Format and options.
        let pad = if stacked { 14 } else { 20 };
        egui::Frame::new().inner_margin(pad).show(ui, |ui| {
            ui.set_width(if stacked { ui.available_width() } else { 500.0 });
            if app.form == Form::Narrow {
                ui.vertical_centered(|ui| result_image(app, ui));
                ui.add_space(6.0);
            }
            ui.vertical(|ui| {
                format_grid(app, ui, video, available);
                ui.add_space(10.0);
                format_options(app, ui);
                ui.add_space(10.0);
                if cfg!(target_os = "android") {
                    ui.label(
                        RichText::new(t(
                            "Le immagini vanno in Immagini/Dither Forge, i video in \
                             Film/Dither Forge.",
                            "Images go to Pictures/Dither Forge, videos to \
                             Movies/Dither Forge.",
                        ))
                        .small()
                        .color(theme::TEXT_MUTED),
                    );
                    return;
                }
                ui.label(t("Salva in", "Save to"));
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut app.export_path)
                            .desired_width((ui.available_width() - 90.0).min(400.0))
                            .font(egui::TextStyle::Monospace)
                            .align(egui::Align2::LEFT_CENTER)
                            .hint_text(t("Scegli un percorso…", "Choose a path…")),
                    );
                    if ui.button(t("Sfoglia…", "Browse…")).clicked() {
                        save_dialog(app, EXPORT_BROWSE);
                    }
                    if let Some(p) = files::take(EXPORT_BROWSE) {
                        app.export_path = p.display().to_string();
                    }
                });
            });
        });
        if stacked {
            widgets::separator(ui);
        } else {
            ui.painter().vline(
                ui.cursor().left(),
                ui.max_rect().y_range(),
                Stroke::new(1.0, theme::BORDER),
            );
        }
        // Preview and action.
        egui::Frame::new().inner_margin(pad).show(ui, |ui| {
            ui.set_width(if stacked { ui.available_width() } else { 260.0 });
            ui.vertical(|ui| preview_panel(app, ui, video, size));
        });
    });
}

fn format_grid(
    app: &mut App,
    ui: &mut egui::Ui,
    video: bool,
    available: impl Fn(ExportFormat) -> bool,
) {
    ui.label(RichText::new(t("Formato", "Format")).family(theme::strong()));
    let phone = app.form == Form::Narrow;
    let cols = if phone {
        3
    } else {
        (((ui.available_width() + 8.0) / 164.0) as usize).clamp(1, 3)
    };
    let card = if phone {
        Vec2::new(((ui.available_width() + 8.0) / 3.0 - 8.0).floor(), 48.0)
    } else {
        Vec2::new(156.0, 68.0)
    };
    // Phones show only what can be picked now: there is no hover to explain the rest.
    let shown = formats().into_iter().filter(|f| !phone || available(f.0));
    egui::Grid::new("fmts").spacing([8.0, 8.0]).show(ui, |ui| {
        for (i, (fmt, name, sub)) in shown.enumerate() {
            let enabled = available(fmt);
            let r = ui
                .add_enabled_ui(enabled, |ui| {
                    let on = fmt == app.export_format;
                    widgets::card(ui, app.accent, on, card, |ui, fg| {
                        if phone {
                            ui.centered_and_justified(|ui| {
                                ui.label(
                                    RichText::new(name)
                                        .family(theme::display())
                                        .size(15.0)
                                        .color(fg),
                                );
                            });
                            return;
                        }
                        ui.vertical(|ui| {
                            ui.add_space(14.0);
                            ui.label(
                                RichText::new(name)
                                    .family(theme::display())
                                    .size(16.0)
                                    .color(fg),
                            );
                            ui.label(RichText::new(sub).size(11.0).color(theme::TEXT_MUTED));
                        });
                    })
                })
                .inner;
            if !enabled {
                r.on_hover_text(match fmt {
                    f if f.is_video() => {
                        t("Disponibile in modalità Video", "Available in Video mode")
                    }
                    ExportFormat::Txt if video => t(
                        "Non disponibile in modalità Video",
                        "Not available in Video mode",
                    ),
                    ExportFormat::Txt => t(
                        "Disponibile con lo strumento ASCII",
                        "Available with the ASCII tool",
                    ),
                    _ => t(
                        "Non disponibile per ASCII e Forme",
                        "Not available for ASCII and Shapes",
                    ),
                });
            } else if r.clicked() {
                app.export_format = fmt;
            }
            if i % cols == cols - 1 {
                ui.end_row();
            }
        }
    });
}

/// Options of the chosen format.
fn format_options(app: &mut App, ui: &mut egui::Ui) {
    let note = |ui: &mut egui::Ui, text: &str| {
        ui.label(RichText::new(text).small().color(theme::TEXT_MUTED));
    };
    let name = app.export_format.label();
    ui.label(
        RichText::new(crate::trf!("Opzioni {name}", "{name} options")).family(theme::strong()),
    );
    egui::Frame::new()
        .fill(theme::CONTROL)
        .stroke(Stroke::new(1.0, theme::BORDER))
        .corner_radius(10)
        .inner_margin(14)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let accent = app.accent;
            if !matches!(app.export_format, ExportFormat::Svg | ExportFormat::Txt) {
                option_row(ui, t("Scala", "Scale"), |ui| {
                    widgets::segmented(
                        ui,
                        &mut app.export_scale,
                        &[(1, "1×"), (2, "2×"), (4, "4×")],
                    );
                });
            }
            if app.settings.remap.fades() && !app.settings.bypass.remap {
                let warning = match app.export_format {
                    ExportFormat::Jpg | ExportFormat::Mp4 => Some(t(
                        "Questo formato non ha trasparenza: i colori rimossi diventano neri. \
                         Per tenerla esporta in PNG.",
                        "This format has no transparency: removed colours turn black. \
                         Export as PNG to keep it.",
                    )),
                    ExportFormat::Gif => Some(t(
                        "Nelle GIF restano trasparenti solo i colori allo 0%; quelli \
                         parziali si scuriscono.",
                        "GIFs keep only 0% colours transparent; partial ones get darker.",
                    )),
                    _ => None,
                };
                if let Some(w) = warning {
                    note(ui, w);
                }
            }
            match app.export_format {
                ExportFormat::Png | ExportFormat::Jpg => {}
                ExportFormat::Mp4 => {
                    let o = &mut app.video_opts;
                    widgets::slider_u32(
                        ui,
                        t(
                            "Qualità (CRF, più basso = migliore)",
                            "Quality (CRF, lower = better)",
                        ),
                        &mut o.crf,
                        0..=40,
                        16,
                        |v| v.to_string(),
                    );
                    option_row(
                        ui,
                        t(
                            "Colore pieno (yuv444, pixel più nitidi)",
                            "Full colour (yuv444, sharper pixels)",
                        ),
                        |ui| widgets::toggle(ui, accent, &mut o.full_chroma),
                    );
                    option_row(ui, t("Mantieni l'audio", "Keep the audio"), |ui| {
                        widgets::toggle(ui, accent, &mut o.keep_audio)
                    });
                    note(
                        ui,
                        t(
                            "Il colore pieno è più fedele ma alcuni lettori non lo supportano.",
                            "Full colour is more faithful but some players don't support it.",
                        ),
                    );
                }
                ExportFormat::Gif => {
                    let mut fps = app.video_opts.gif_fps as f32;
                    if widgets::slider_f32(
                        ui,
                        t("Fotogrammi al secondo", "Frames per second"),
                        &mut fps,
                        2.0..=50.0,
                        15.0,
                        |v| format!("{v:.0}"),
                    ) {
                        app.video_opts.gif_fps = fps.round() as f64;
                    }
                    note(
                        ui,
                        t(
                            "Con la palette del dither ogni fotogramma usa i colori \
                                    esatti, senza perdite.",
                            "With the dither palette every frame uses the exact colours, \
                                    losslessly.",
                        ),
                    );
                }
                ExportFormat::Sequence => note(
                    ui,
                    t(
                        "I file sono numerati: nome_00001.png, nome_00002.png…",
                        "Files are numbered: name_00001.png, name_00002.png…",
                    ),
                ),
                ExportFormat::Txt => {
                    ui.label(t(
                        "Testo semplice UTF-8, una riga per riga di caratteri.",
                        "Plain UTF-8 text, one line per row of characters.",
                    ));
                    note(
                        ui,
                        t(
                            "Usa un font a spaziatura fissa per vederlo allineato.",
                            "Use a monospaced font to see it aligned.",
                        ),
                    );
                }
                ExportFormat::Svg => {
                    option_row(
                        ui,
                        t(
                            "Solo il colore più scuro (plotter e ricamo)",
                            "Darkest colour only (plotters and embroidery)",
                        ),
                        |ui| widgets::toggle(ui, accent, &mut app.svg_ink_only),
                    );
                    note(
                        ui,
                        t(
                            "I pixel adiacenti dello stesso colore sono uniti in un unico \
                                    tracciato.",
                            "Adjacent pixels of the same colour are merged into one path.",
                        ),
                    );
                }
            }
        });
}

/// Preview, output size, progress and the export button.
fn preview_panel(app: &mut App, ui: &mut egui::Ui, video: bool, (w, h): (u32, u32)) {
    let phone = app.form == Form::Narrow;
    if !phone {
        ui.label(RichText::new(t("Anteprima", "Preview")).family(theme::strong()));
        result_image(app, ui);
    }
    match app.export_format {
        ExportFormat::Txt => {
            let cw = app.settings.ascii.cell.max(2);
            kv(
                ui,
                t("Caratteri", "Characters"),
                &format!("{}×{}", w.div_ceil(cw), h.div_ceil(cw * 2)),
            );
        }
        ExportFormat::Svg => kv(ui, t("Dimensione", "Size"), &format!("{w}×{h}")),
        _ => {
            let s = app.export_scale;
            kv(ui, t("Dimensione", "Size"), &format!("{}×{}", w * s, h * s));
        }
    }
    if let Some(v) = app.video.as_ref().filter(|_| video) {
        kv(
            ui,
            t("Fotogrammi", "Frames"),
            &format!("{} · {:.2} fps", v.info.frames, v.info.fps),
        );
        if app.export_format == ExportFormat::Png {
            kv(ui, t("Fotogramma", "Frame"), &format!("{}", v.frame + 1));
        }
    }
    if !phone {
        let running = export_running(app);
        ui.add_space(if running { 20.0 } else { 120.0 });
        export_action(app, ui);
    }
}

fn result_image(app: &App, ui: &mut egui::Ui) {
    if let Some(tex) = app.tex_result.as_ref().or(app.tex_original.as_ref()) {
        let s = tex.resolution_vec2();
        let k = (260.0 / s.x).min(180.0 / s.y);
        ui.add(egui::Image::new((tex.id(), s * k)).corner_radius(8));
    }
}

/// A video export is being written.
fn export_running(app: &App) -> bool {
    app.video
        .as_ref()
        .and_then(|v| v.export.as_ref())
        .is_some_and(|p| !p.lock().unwrap().finished)
}

/// The export button, or the progress of the running export.
fn export_action(app: &mut App, ui: &mut egui::Ui) {
    let video = app.view_is_video();
    let progress = app.video.as_ref().and_then(|v| v.export.clone());
    let running = progress
        .as_ref()
        .is_some_and(|p| !p.lock().unwrap().finished);
    let phone = app.form == Form::Narrow;
    // Phones: one button in this place, no history of the last export.
    if let Some(p) = progress.filter(|_| running || !phone) {
        let mut g = p.lock().unwrap();
        if !g.finished {
            let frac = g.done as f32 / g.total.max(1) as f32;
            ui.add(
                egui::ProgressBar::new(frac)
                    .text(format!("{} / {}", g.done, g.total))
                    .fill(app.accent.base),
            );
            ui.spacing_mut().interact_size.y = 28.0;
            if widgets::secondary(ui, t("Annulla esportazione", "Cancel export")).clicked() {
                g.cancel = true;
            }
        } else if let Some(e) = &g.error {
            ui.label(RichText::new(e).small().color(theme::ERROR));
        } else {
            ui.label(
                RichText::new(t("Esportazione completata", "Export finished"))
                    .small()
                    .color(theme::OK),
            );
        }
    }
    let label = if app.export_format == ExportFormat::Png && video {
        t("Esporta fotogramma PNG", "Export PNG frame").to_string()
    } else {
        crate::trf!("Esporta {}", "Export {}", app.export_format.label())
    };
    if !running && widgets::primary(ui, app.accent, &label).clicked() {
        do_export(app);
    }
}

/// A plain label on the left, controls on the right.
fn option_row<R>(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui) -> R) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add);
    });
}

fn kv(ui: &mut egui::Ui, k: &str, v: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(k).color(theme::TEXT_MUTED));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(v).monospace());
        });
    });
}

const EXPORT_BROWSE: &str = "export-browse";

fn save_dialog(app: &App, key: &str) {
    let (filter, ext) = (app.export_format.label(), app.export_format.ext());
    files::Dialog::new()
        .filter(filter, &[ext])
        .file_name(format!("{}.{ext}", app.base_name()))
        .save(key);
}

/// Export to the path typed in the dialog, or ask for one.
fn do_export(app: &mut App) {
    let want_ext = app.export_format.ext();
    let path_ok = std::path::Path::new(app.export_path.trim())
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(want_ext));
    // Android always gets a new file in the shared folders.
    if app.export_path.trim().is_empty() || !path_ok || cfg!(target_os = "android") {
        save_dialog(app, crate::media::EXPORT);
    } else {
        export_to(app, PathBuf::from(app.export_path.trim()));
    }
}

pub(crate) fn export_to(app: &mut App, path: PathBuf) {
    if app.export_format.is_video() {
        let o = &app.video_opts;
        let opts = crate::video_io::ExportOptions {
            format: match app.export_format {
                ExportFormat::Gif => crate::video_io::VideoFormat::Gif,
                ExportFormat::Sequence => crate::video_io::VideoFormat::PngSequence,
                _ => crate::video_io::VideoFormat::Mp4,
            },
            path: path.clone(),
            scale: app.export_scale,
            crf: o.crf,
            full_chroma: o.full_chroma,
            keep_audio: o.keep_audio,
            gif_fps: o.gif_fps,
        };
        app.export_path = path.display().to_string();
        app.start_video_export(opts);
        return;
    }
    // In video mode, PNG exports the current frame at full resolution.
    let video_frame = match &app.video {
        Some(v) if app.view_video && v.still.is_some() => {
            Some((v.still.clone().unwrap(), v.timeline.clone(), v.frame))
        }
        Some(v) if app.view_video => {
            match crate::video_io::decode_frame(
                &v.path,
                &v.info,
                v.frame,
                (v.info.width, v.info.height),
            ) {
                Ok(img) => Some((std::sync::Arc::new(img), v.timeline.clone(), v.frame)),
                Err(e) => {
                    app.status =
                        crate::trf!("Esportazione non riuscita: {e}", "Export failed: {e}");
                    return;
                }
            }
        }
        _ => None,
    };
    let Some(src) = &app.source else { return };
    let result = match app.export_format {
        ExportFormat::Png | ExportFormat::Jpg => {
            let mut out = match &video_frame {
                Some((img, tl, f)) => tl.process_frame(img, &app.settings, *f),
                None => dither_core::process(&src.full, &app.settings),
            };
            if app.export_scale > 1 {
                let s = app.export_scale;
                out = out.upscale_nearest(s, out.width() * s, out.height() * s);
            }
            io::save(&out, &path).map_err(|e| e.to_string())
        }
        ExportFormat::Mp4 | ExportFormat::Gif | ExportFormat::Sequence => return,
        ExportFormat::Txt => {
            let art = dither_core::ascii_art(&src.full, &app.settings);
            std::fs::write(&path, art.to_text()).map_err(|e| e.to_string())
        }
        ExportFormat::Svg => {
            let colors = match (app.svg_ink_only, app.settings.palette.darkest()) {
                (true, Some(ink)) => SvgColors::Only(ink),
                _ => SvgColors::All,
            };
            std::fs::write(&path, svg_of(&src.full, &app.settings, colors))
                .map_err(|e| e.to_string())
        }
    };
    app.status = match result {
        Ok(()) => {
            app.export_path = path.display().to_string();
            if app.form == Form::Narrow {
                // Back to the photo, where the message (and Share) shows.
                app.show_dialog = false;
                app.last_export = Some(path.clone());
            }
            crate::trf!("Esportato {}", "Exported {}", shown_path(&path))
        }
        Err(e) => crate::trf!("Esportazione non riuscita: {e}", "Export failed: {e}"),
    };
}

/// What to call an exported file: on phones the folder and name are enough.
fn shown_path(path: &std::path::Path) -> String {
    let short = || {
        let name = path.file_name()?.to_string_lossy();
        let dir = path.parent()?.file_name()?.to_string_lossy();
        Some(format!("{dir}/{name}"))
    };
    if theme::touch() { short() } else { None }.unwrap_or_else(|| path.display().to_string())
}

/// Hand the last exported file to another app.
pub(crate) fn share(app: &mut App) {
    if let Some(p) = app.last_export.take() {
        #[cfg(target_os = "android")]
        crate::android::share(&p);
        #[cfg(not(target_os = "android"))]
        log::debug!("nothing to share {} with", p.display());
    }
}

fn batch_tab(app: &mut App, ui: &mut egui::Ui, ctx: &egui::Context) {
    egui::Frame::new().inner_margin(20).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new(t(
                "Applica le impostazioni correnti (algoritmo, palette, effetti) \
                 a tutte le immagini di una cartella.",
                "Apply the current settings (algorithm, palette, effects) \
                 to every image in a folder.",
            ))
            .color(theme::TEXT_MUTED),
        );
        ui.add_space(6.0);
        let running = app
            .batch
            .as_ref()
            .is_some_and(|b| !b.progress.lock().map(|p| p.finished).unwrap_or(true));
        ui.add_enabled_ui(!running, |ui| {
            let cols = if app.form == Form::Narrow { 1 } else { 2 };
            ui.columns(cols, |c| {
                let (input, output) = (&mut app.batch_input, &mut app.batch_output);
                folder_field(
                    &mut c[0],
                    t("Cartella di origine", "Input folder"),
                    input,
                    false,
                );
                folder_field(
                    &mut c[cols - 1],
                    t("Cartella di destinazione", "Output folder"),
                    output,
                    true,
                );
            });
            ui.horizontal(|ui| {
                ui.label(t("Formato", "Format"));
                widgets::segmented(
                    ui,
                    &mut app.batch_format,
                    &[(BatchFormat::Png, "PNG"), (BatchFormat::Svg, "SVG")],
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let preset = app
                        .preset_name
                        .as_deref()
                        .unwrap_or(t("impostazioni correnti", "current settings"));
                    ui.label(RichText::new(format!("Preset: {preset}")).color(theme::TEXT_MUTED));
                });
            });
        });
        ui.add_space(8.0);
        if let Some(job) = &app.batch {
            batch_progress(ui, app.accent, job);
        }
        ui.add_space(8.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if running {
                if widgets::secondary(ui, t("Annulla", "Cancel")).clicked() {
                    if let Some(j) = &app.batch {
                        j.cancel();
                    }
                }
                return;
            }
            let (Some(input), Some(output)) = (&app.batch_input, &app.batch_output) else {
                ui.add_enabled_ui(false, |ui| {
                    widgets::primary(ui, app.accent, t("Avvia batch", "Start batch"))
                });
                return;
            };
            if widgets::primary(ui, app.accent, t("Avvia batch", "Start batch")).clicked() {
                let (input, output) = (input.clone(), output.clone());
                let settings = app.settings.clone();
                match BatchJob::start(ctx.clone(), input, output, settings, app.batch_format) {
                    Ok(job) => app.batch = Some(job),
                    Err(e) => {
                        app.status = crate::trf!("Batch non riuscito: {e}", "Batch failed: {e}")
                    }
                }
            }
        });
    });
}

/// Progress bar and per-file status of a batch run.
fn batch_progress(ui: &mut egui::Ui, accent: theme::Accent, job: &BatchJob) {
    let p = job.progress.lock().unwrap_or_else(|e| e.into_inner());
    ui.horizontal(|ui| {
        ui.label(if p.finished {
            crate::trf!(
                "Completato: {} scritti, {} non riusciti",
                "Done: {} written, {} failed",
                p.ok,
                p.errors.len()
            )
        } else {
            t("Elaborazione in corso…", "Processing…").into()
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(format!("{} / {}", p.done.min(p.total), p.total)).monospace());
        });
    });
    let frac = if p.finished {
        1.0
    } else {
        p.done as f32 / p.total.max(1) as f32
    };
    ui.add(
        egui::ProgressBar::new(frac)
            .fill(accent.base)
            .desired_height(8.0),
    );
    let idle = Color32::from_rgb(0x4A, 0x4A, 0x55);
    egui::Frame::new()
        .stroke(Stroke::new(1.0, theme::BORDER))
        .corner_radius(10)
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .max_height(220.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for (name, st) in &p.files {
                        let (dot, text, col) = match st {
                            FileState::Done => {
                                (theme::OK, t("Fatto", "Done").into(), theme::TEXT_MUTED)
                            }
                            FileState::Running => (
                                accent.base,
                                t("In corso", "Running").into(),
                                theme::TEXT_MUTED,
                            ),
                            FileState::Waiting => {
                                (idle, t("In attesa", "Waiting").into(), theme::TEXT_MUTED)
                            }
                            FileState::Skipped => {
                                (idle, t("Annullato", "Cancelled").into(), theme::TEXT_MUTED)
                            }
                            FileState::Failed(e) => (
                                Color32::from_rgb(0xFF, 0x6B, 0x6B),
                                crate::trf!("Errore: {e}", "Error: {e}"),
                                theme::ERROR,
                            ),
                        };
                        ui.horizontal(|ui| {
                            ui.add_space(8.0);
                            let (r, _) =
                                ui.allocate_exact_size(Vec2::splat(8.0), egui::Sense::hover());
                            ui.painter().circle_filled(r.center(), 4.0, dot);
                            ui.label(RichText::new(name).monospace());
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.add_space(8.0);
                                    ui.label(RichText::new(text).size(12.0).color(col));
                                },
                            );
                        });
                    }
                });
        });
}

fn folder_field(ui: &mut egui::Ui, label: &str, dir: &mut Option<PathBuf>, output: bool) {
    let key = if output {
        "batch-output"
    } else {
        "batch-input"
    };
    ui.label(label);
    ui.horizontal(|ui| {
        let mut text = dir
            .as_ref()
            .map(|d| d.display().to_string())
            .unwrap_or_default();
        let r = ui.add(
            egui::TextEdit::singleline(&mut text)
                .desired_width(ui.available_width() - 80.0)
                .font(egui::TextStyle::Monospace)
                .hint_text(t("Nessuna cartella", "No folder")),
        );
        if r.changed() {
            *dir = if text.trim().is_empty() {
                None
            } else {
                Some(PathBuf::from(text.trim()))
            };
        }
        if ui.button(t("Sfoglia…", "Browse…")).clicked() {
            let d = files::Dialog::new().file_name(t("Lotto", "Batch"));
            if output {
                d.output_folder(key);
            } else {
                d.folder(key);
            }
        }
        if let Some(d) = files::take(key) {
            *dir = Some(d);
        }
    });
}

fn settings(app: &mut App, ctx: &egui::Context) {
    let mut open = true;
    let screen = ctx.content_rect().size();
    let mut window = egui::Window::new(t("Impostazioni", "Settings"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO);
    window = if app.form == Form::Narrow {
        // The whole screen, minus the title and margins.
        window
            .fixed_size(screen - Vec2::new(36.0, 94.0))
            .vscroll(true)
    } else {
        window
            .default_width(440.0)
            .max_height(screen.y - 80.0)
            .vscroll(theme::touch())
    };
    window.show(ctx, |ui| {
        ui.label(RichText::new(t("Lingua", "Language")).family(theme::strong()));
        let mut lang = crate::i18n::current();
        if widgets::segmented(
            ui,
            &mut lang,
            &[
                (crate::i18n::Lang::Italian, "Italiano"),
                (crate::i18n::Lang::English, "English"),
            ],
        ) {
            crate::i18n::set(lang);
            app.prefs.language = Some(lang);
            app.prefs.save();
        }
        ui.add_space(10.0);
        ui.label(RichText::new(t("Aspetto", "Appearance")).family(theme::strong()));
        ui.label(RichText::new(t("Colore d'accento", "Accent colour")).color(theme::TEXT_MUTED));
        let mut pick = None;
        ui.horizontal(|ui| {
            for (it, en, c) in theme::ACCENTS {
                let name = t(it, en);
                let (rect, r) = ui.allocate_exact_size(Vec2::splat(30.0), egui::Sense::click());
                ui.painter().circle_filled(rect.center(), 13.0, c);
                if app.accent.base == c {
                    ui.painter()
                        .circle_stroke(rect.center(), 15.0, Stroke::new(2.0, theme::TEXT));
                }
                if r.on_hover_text(name).clicked() {
                    pick = Some(c);
                }
            }
            let mut custom = app.accent.base;
            if egui::color_picker::color_edit_button_srgba(
                ui,
                &mut custom,
                egui::color_picker::Alpha::Opaque,
            )
            .changed()
            {
                pick = Some(custom);
            }
        });
        if let Some(c) = pick {
            app.set_accent(ctx, c);
        }
        ui.add_space(12.0);
        ui.label(RichText::new(t("Lavoro", "Work")).family(theme::strong()));
        if ui
            .checkbox(
                &mut app.prefs.reopen_last,
                t(
                    "All'avvio riprendi l'ultimo lavoro",
                    "Pick up the last work at start",
                ),
            )
            .on_hover_text(t(
                "Il lavoro si salva da solo dopo ogni modifica, senza toccare i file di progetto.",
                "Work is saved on its own after each change, without touching project files.",
            ))
            .changed()
        {
            app.prefs.save();
        }
        ui.add_space(12.0);
        ui.label(RichText::new("Video").family(theme::strong()));
        let ok = *app.ffmpeg_ok.get_or_insert_with(crate::video_io::available);
        ui.horizontal_wrapped(|ui| {
            let (col, txt) = if ok {
                (
                    theme::OK,
                    t(
                        "ffmpeg trovato: puoi aprire ed esportare video",
                        "ffmpeg found: you can open and export videos",
                    ),
                )
            } else {
                (
                    theme::ERROR,
                    t(
                        "ffmpeg non trovato: serve per i video",
                        "ffmpeg not found: needed for videos",
                    ),
                )
            };
            let (r, _) = ui.allocate_exact_size(Vec2::splat(8.0), egui::Sense::hover());
            ui.painter().circle_filled(r.center(), 4.0, col);
            ui.label(txt);
            if widgets::small_button(ui, t("Ricontrolla", "Check again")).clicked() {
                app.ffmpeg_ok = None;
            }
        });
        if ok {
            ui.label(
                RichText::new(crate::video_io::location())
                    .small()
                    .color(theme::TEXT_MUTED),
            );
        }
        let cache_changed = ui.horizontal_wrapped(|ui| {
            let a = ui
                .checkbox(
                    &mut app.prefs.preview_cache,
                    t("Anteprima video in memoria", "Video preview in memory"),
                )
                .on_hover_text(t(
                    "Elabora in anticipo i fotogrammi dell'anteprima, così la riproduzione \
                        va a velocità piena. L'esportazione resta a piena qualità.",
                    "Processes preview frames ahead so playback runs at full speed. \
                        Export stays at full quality.",
                ));
            ui.label(RichText::new(t("limite", "limit")).color(theme::TEXT_MUTED));
            let b = ui.add(
                egui::DragValue::new(&mut app.prefs.preview_cache_mb)
                    .range(128..=16384)
                    .speed(16)
                    .suffix(" MB"),
            );
            a.changed() || b.changed()
        });
        if cache_changed.inner {
            app.prefs.save();
        }
        if !ok {
            ui.label(
                RichText::new(t(
                    "Installa ffmpeg (Linux: dal gestore pacchetti; Windows: \
                            ffmpeg.exe e ffprobe.exe nella cartella dell'app o nel \
                            PATH), oppure indica la cartella con la variabile \
                            DITHER_FORGE_FFMPEG.",
                    "Install ffmpeg (Linux: from the package manager; Windows: \
                            ffmpeg.exe and ffprobe.exe in the app folder or on the \
                            PATH), or point the DITHER_FORGE_FFMPEG variable at its \
                            folder.",
                ))
                .small()
                .color(theme::TEXT_MUTED),
            );
        }
        ui.add_space(12.0);
        ui.label(
            RichText::new(t("Log e diagnostica", "Log and diagnostics")).family(theme::strong()),
        );
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.label(t(
                "Scrivi un file di log (per il debug)",
                "Write a log file (for debugging)",
            ));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                changed |= widgets::toggle(ui, app.accent, &mut app.prefs.logging).changed();
            });
        });
        ui.add_enabled_ui(app.prefs.logging, |ui| {
            ui.horizontal(|ui| {
                ui.label(t("Livello", "Level"));
                egui::ComboBox::from_id_salt("lvl")
                    .selected_text(&app.prefs.log_level)
                    .show_ui(ui, |ui| {
                        for l in ["error", "warn", "info", "debug", "trace"] {
                            changed |= ui
                                .selectable_value(&mut app.prefs.log_level, l.to_string(), l)
                                .changed();
                        }
                    });
            });
        });
        if changed {
            app.prefs.save();
            if let Err(e) = logging::set_level(app.prefs.level()) {
                app.status = crate::trf!(
                    "Impossibile avviare il log: {e}",
                    "Can't start the log: {e}"
                );
            }
        }
        if let Some(dir) = logging::log_dir() {
            ui.label(
                RichText::new(crate::trf!(
                    "Cartella log: {}",
                    "Log folder: {}",
                    dir.display()
                ))
                .small()
                .color(theme::TEXT_MUTED),
            );
        }
        if let Some(dir) = logging::crash_dir() {
            ui.label(
                RichText::new(crate::trf!(
                    "Report di crash (sempre salvati): {}",
                    "Crash reports (always saved): {}",
                    dir.display()
                ))
                .small()
                .color(theme::TEXT_MUTED),
            );
        }
        if theme::touch() {
            return;
        }
        ui.label(
            RichText::new(t(
                "Puoi anche avviare l'app con --log oppure --log=trace.",
                "You can also start the app with --log or --log=trace.",
            ))
            .small()
            .color(theme::TEXT_MUTED),
        );
        crate::keyboard::reveal(ui);
    });
    if !open {
        app.show_settings = false;
    }
}
