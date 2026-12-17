//! Top bar, tool rail and status bar.

use crate::theme;
use crate::widgets;
use crate::{App, DialogTab, Tool};
use eframe::egui::{self, Color32, RichText, Sense, Stroke, Vec2};

pub fn top_bar(app: &mut App, ui: &mut egui::Ui) {
    let frame = egui::Frame::new()
        .fill(theme::PANEL)
        .inner_margin(egui::Margin {
            left: 16,
            right: 12,
            top: 0,
            bottom: 0,
        })
        .stroke(Stroke::new(1.0, theme::BORDER));
    egui::Panel::top("top")
        .exact_size(52.0)
        .frame(frame)
        .show(ui, |ui| {
            let ctx = ui.ctx().clone();
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                widgets::logo(ui, app.accent.base);
                ui.label(
                    RichText::new("Dither Forge")
                        .family(theme::display())
                        .size(15.0)
                        .color(theme::TEXT),
                );
                // Menus.
                let items = crate::commands::all();
                ui.spacing_mut().item_spacing.x = 0.0;
                for title in [
                    crate::i18n::t("File", "File"),
                    crate::i18n::t("Modifica", "Edit"),
                    crate::i18n::t("Vista", "View"),
                ] {
                    crate::commands::menu(app, ui, title, &items);
                }
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.label(RichText::new("/").color(theme::TEXT_FAINT));
                match app.file_label() {
                    Some((name, dims)) => {
                        let r = ui.add(
                            egui::Label::new(RichText::new(name).color(theme::TEXT_2))
                                .truncate()
                                .sense(Sense::click()),
                        );
                        if r.on_hover_text(crate::i18n::t("Apri un'altra immagine (Ctrl+O)", "Open another image (Ctrl+O)")).clicked() {
                            app.open_image(&ctx);
                        }
                        ui.label(
                            RichText::new(dims)
                                .monospace()
                                .size(11.0)
                                .color(theme::TEXT_MUTED),
                        );
                    }
                    None => {
                        if ui.link(crate::i18n::t("Apri un'immagine…", "Open an image…")).clicked() {
                            app.open_image(&ctx);
                        }
                    }
                }

                // Mode switch, centred in the remaining space.
                let right_w = 470.0;
                let avail = ui.available_width() - right_w;
                ui.add_space((avail / 2.0 - 90.0).max(8.0));
                let mut mode = u8::from(app.view_is_video());
                let before_mode = mode;
                egui::Frame::new()
                    .fill(theme::APP_BG)
                    .stroke(Stroke::new(1.0, theme::BORDER))
                    .corner_radius(9)
                    .inner_margin(egui::Margin::same(3))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        ui.horizontal(|ui| {
                            mode_button(ui, &mut mode, 0, crate::i18n::t("Immagine", "Image"), true)
                                .on_hover_text(crate::i18n::t("Lavora su un'immagine (con un video aperto: il fotogramma corrente)", "Work on an image (with a video open: the current frame)"));
                            mode_button(ui, &mut mode, 1, "Video", true)
                                .on_hover_text(crate::i18n::t("Timeline, keyframe ed esportazione MP4/GIF: apre un video, oppure anima l'immagine caricata", "Timeline, keyframes and MP4/GIF export: opens a video, or animates the loaded image"));
                        });
                    });
                if mode != before_mode {
                    if mode == 1 {
                        if app.video.is_some() {
                            app.view_video = true;
                            app.request();
                        } else if app.source.is_some() {
                            app.animate_still(ui.ctx(), 5.0, 30.0);
                        } else {
                            app.open_video_dialog(ui.ctx());
                        }
                    } else {
                        app.view_video = false;
                        if let Some(v) = app.video.as_mut() {
                            v.playing = false;
                        }
                        app.request();
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if widgets::primary(ui, app.accent, crate::i18n::t("Esporta", "Export"))
                        .on_hover_text("Ctrl+E")
                        .clicked()
                    {
                        app.show_dialog = true;
                        app.dialog_tab = DialogTab::Export;
                    }
                    let preset = app.preset_name.clone().unwrap_or_else(|| crate::i18n::t("Nessuno", "None").into());
                    let pr = ui.add(
                        egui::Button::new(
                            RichText::new(format!("Preset · {preset}  ▾")).color(theme::TEXT),
                        )
                        .truncate()
                        .min_size(Vec2::new(0.0, 34.0))
                        .corner_radius(8),
                    );
                    let mut run = None;
                    egui::Popup::menu(&pr).show(|ui| {
                        use crate::commands::Cmd;
                        for (cmd, label) in [
                            (Cmd::LoadPreset, crate::i18n::t("Carica preset…", "Load preset…")),
                            (Cmd::SavePreset, crate::i18n::t("Salva preset…", "Save preset…")),
                            (
                                Cmd::ImportExternal,
                                crate::i18n::t("Importa preset esterno…", "Import external preset…"),
                            ),
                            (Cmd::ResetAll, crate::i18n::t("Ripristina tutto", "Reset all")),
                        ] {
                            if cmd == Cmd::ResetAll {
                                ui.separator();
                            }
                            if ui.button(label).clicked() {
                                run = Some(cmd);
                            }
                        }
                    });
                    if let Some(c) = run {
                        crate::commands::run(app, &ctx, c);
                    }
                    let k = ui
                        .add(
                            egui::Button::new(
                                RichText::new(crate::i18n::t("⌕  Comandi   Ctrl K", "⌕  Commands   Ctrl K"))
                                    .size(12.0)
                                    .color(theme::TEXT_MUTED),
                            )
                            .fill(theme::APP_BG)
                            .min_size(Vec2::new(0.0, 34.0))
                            .corner_radius(8),
                        )
                        .on_hover_text(crate::i18n::t(
                            "Cerca ed esegui qualsiasi comando, effetto o algoritmo",
                            "Search and run any command, effect or algorithm",
                        ));
                    if k.clicked() {
                        app.palette.toggle();
                    }
                    let redo = ui
                        .add_enabled(app.history.can_redo(), icon_button("↷"))
                        .on_hover_text(crate::i18n::t("Ripeti (Ctrl+Shift+Z)", "Redo (Ctrl+Shift+Z)"));
                    if redo.clicked() {
                        app.redo();
                    }
                    let undo = ui
                        .add_enabled(app.history.can_undo(), icon_button("↶"))
                        .on_hover_text(crate::i18n::t("Annulla (Ctrl+Z)", "Undo (Ctrl+Z)"));
                    if undo.clicked() {
                        app.undo();
                    }
                });
            });
        });
}

fn icon_button(glyph: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(glyph).size(16.0).color(theme::TEXT_2))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .min_size(Vec2::splat(34.0))
        .corner_radius(8)
}

fn mode_button(
    ui: &mut egui::Ui,
    mode: &mut u8,
    v: u8,
    label: &str,
    enabled: bool,
) -> egui::Response {
    let on = *mode == v;
    let b = egui::Button::new(RichText::new(label).color(if on {
        theme::TEXT
    } else {
        theme::TEXT_MUTED
    }))
    .fill(if on {
        theme::BORDER
    } else {
        Color32::TRANSPARENT
    })
    .stroke(Stroke::NONE)
    .corner_radius(6)
    .min_size(Vec2::new(76.0, 26.0));
    let r = ui.add_enabled(enabled, b);
    if r.clicked() {
        *mode = v;
    }
    r
}

pub fn rail(app: &mut App, ui: &mut egui::Ui) {
    let frame = egui::Frame::new()
        .fill(theme::PANEL)
        .inner_margin(egui::Margin::symmetric(6, 10));
    egui::Panel::left("rail")
        .exact_size(64.0)
        .resizable(false)
        .frame(frame)
        .show(ui, |ui| {
            ui.painter().vline(
                ui.max_rect().right() + 6.0,
                ui.max_rect().y_range(),
                Stroke::new(1.0, theme::BORDER),
            );
            ui.spacing_mut().item_spacing.y = 4.0;
            let tools = [
                (Tool::Dither, "▚", "Dither", true),
                (Tool::Ascii, "A#", "ASCII", true),
                (Tool::Shapes, "◆", crate::i18n::t("Forme", "Shapes"), true),
                (
                    Tool::Woodcut,
                    "≋",
                    crate::i18n::t("Incisione", "Woodcut"),
                    true,
                ),
                (Tool::Light, "✷", crate::i18n::t("Luce", "Light"), true),
            ];
            for (t, glyph, label, enabled) in tools {
                let r = rail_button(
                    ui,
                    app,
                    app.tool() == t,
                    enabled,
                    |p, rect, col| {
                        p.text(
                            rect.center_top() + Vec2::new(0.0, 18.0),
                            egui::Align2::CENTER_CENTER,
                            glyph,
                            egui::FontId::monospace(15.0),
                            col,
                        );
                    },
                    label,
                );
                if r.clicked() {
                    app.set_tool(t);
                }
                if !enabled {
                    r.on_hover_text(crate::i18n::t(
                        "In arrivo con il passo 4",
                        "Coming in step 4",
                    ));
                }
            }
            let pal: Vec<Color32> = app
                .settings
                .palette
                .colors
                .iter()
                .take(4)
                .map(|c| Color32::from_rgb(c.0, c.1, c.2))
                .collect();
            // Utilities, at the bottom: they open windows rather than change the tool.
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                let r = ui.add(
                    egui::Button::new(RichText::new("⚙").size(18.0).color(theme::TEXT_MUTED))
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::NONE)
                        .min_size(Vec2::new(52.0, 40.0)),
                );
                if r.on_hover_text(crate::i18n::t("Impostazioni", "Settings"))
                    .clicked()
                {
                    app.show_settings = true;
                }
                let r = rail_button(
                    ui,
                    app,
                    false,
                    true,
                    |p, rect, col| {
                        p.text(
                            rect.center_top() + Vec2::new(0.0, 18.0),
                            egui::Align2::CENTER_CENTER,
                            "⧉",
                            egui::FontId::proportional(17.0),
                            col,
                        );
                    },
                    "Batch",
                );
                if r.on_hover_text(crate::i18n::t("Elabora una cartella", "Process a folder"))
                    .clicked()
                {
                    app.show_dialog = true;
                    app.dialog_tab = DialogTab::Batch;
                }
                let r = rail_button(
                    ui,
                    app,
                    false,
                    true,
                    |p, rect, _| {
                        let o = rect.center_top() + Vec2::new(-8.0, 10.0);
                        for (i, c) in pal.iter().enumerate() {
                            let off = Vec2::new((i % 2) as f32 * 9.0, (i / 2) as f32 * 9.0);
                            p.rect_filled(
                                egui::Rect::from_min_size(o + off, Vec2::splat(7.0)),
                                1.0,
                                *c,
                            );
                        }
                    },
                    "Palette",
                );
                if r.on_hover_text(crate::i18n::t(
                    "Editor e libreria palette",
                    "Palette editor and library",
                ))
                .clicked()
                {
                    app.palette_editor = Some(crate::palette_editor::PaletteEditor::new(
                        &app.settings.palette,
                    ));
                }
                ui.add_space(2.0);
                ui.label(
                    RichText::new(crate::i18n::t("UTILITÀ", "UTILITIES"))
                        .size(8.0)
                        .color(theme::TEXT_FAINT)
                        .extra_letter_spacing(0.6),
                );
                let y = ui.cursor().bottom() - 6.0;
                ui.painter().hline(
                    ui.max_rect().center().x - 16.0..=ui.max_rect().center().x + 16.0,
                    y,
                    Stroke::new(1.0, theme::BORDER),
                );
            });
        });
}

fn rail_button(
    ui: &mut egui::Ui,
    app: &App,
    on: bool,
    enabled: bool,
    icon: impl FnOnce(&egui::Painter, egui::Rect, Color32),
    label: &str,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(52.0, 54.0),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let p = ui.painter();
    let fg = if !enabled {
        Color32::from_rgb(0x5A, 0x57, 0x66)
    } else if on {
        app.accent.text
    } else if resp.hovered() {
        theme::TEXT
    } else {
        theme::TEXT_MUTED
    };
    if on {
        p.rect_filled(rect, 10.0, app.accent.soft);
    } else if enabled && resp.hovered() {
        p.rect_filled(rect, 10.0, theme::CONTROL);
    }
    icon(p, rect, fg);
    p.text(
        rect.center_bottom() - Vec2::new(0.0, 12.0),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(10.0),
        fg,
    );
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

pub fn footer(app: &mut App, ui: &mut egui::Ui) {
    let frame = egui::Frame::new()
        .fill(theme::PANEL)
        .inner_margin(egui::Margin::symmetric(14, 0))
        .stroke(Stroke::new(1.0, theme::BORDER));
    egui::Panel::bottom("footer")
        .exact_size(30.0)
        .frame(frame)
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                let small = |t: String| RichText::new(t).size(11.0).color(theme::TEXT_MUTED);
                ui.label(small(app.status.clone()));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 16.0;
                    ui.label(small(
                        crate::i18n::t(
                            "Doppio clic su uno slider: predefinito · Spazio: originale · Ctrl+K: comandi",
                            "Double-click a slider: default · Space: original · Ctrl+K: commands",
                        )
                        .into(),
                    ));
                    if let Some(s) = &app.source {
                        ui.label(
                            RichText::new(crate::trf!(
                                "{}×{} · scala pixel {}×",
                                "{}×{} · pixel scale {}×",
                                s.full.width(),
                                s.full.height(),
                                app.settings.scale
                            ))
                            .monospace()
                            .size(11.0)
                            .color(theme::TEXT_MUTED),
                        );
                    }
                });
            });
        });
}
