//! Top bar and status bar.

use crate::i18n::t;
use crate::theme;
use crate::ui_layout::Form;
use crate::widgets;
use crate::{App, DialogTab};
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
            let form = app.form;
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                widgets::logo(ui, app.accent.base);
                if form == Form::Medium {
                    let label = RichText::new("▤").size(16.0).color(if app.show_chain {
                        app.accent.text
                    } else {
                        theme::TEXT_2
                    });
                    if ui
                        .add(egui::Button::new(label).fill(Color32::TRANSPARENT))
                        .on_hover_text(t("Catena e look", "Chain and looks"))
                        .clicked()
                    {
                        app.show_chain = !app.show_chain;
                    }
                }
                if form == Form::Wide {
                    ui.label(
                        RichText::new("Dither Forge")
                            .family(theme::display())
                            .size(15.0)
                            .color(theme::TEXT),
                    );
                }
                // Menus.
                let items = crate::commands::all();
                ui.spacing_mut().item_spacing.x = 0.0;
                if form == Form::Narrow {
                    crate::commands::compact_menu(app, ui, &items);
                } else {
                    for title in [t("File", "File"), t("Modifica", "Edit"), t("Vista", "View")] {
                        crate::commands::menu(app, ui, title, &items);
                    }
                }
                ui.spacing_mut().item_spacing.x = 10.0;
                if form == Form::Wide {
                    file_label(app, ui);
                }

                // Mode switch, centred in the remaining space.
                let right_w = match form {
                    Form::Wide => 470.0,
                    Form::Medium => 200.0,
                    Form::Narrow => 0.0,
                };
                let avail = ui.available_width() - right_w;
                if form != Form::Narrow {
                    ui.add_space((avail / 2.0 - 90.0).max(8.0));
                }
                mode_switch(app, ui, form);

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if widgets::primary(ui, app.accent, t("Esporta", "Export"))
                        .on_hover_text("Ctrl+E")
                        .clicked()
                    {
                        app.show_dialog = true;
                        app.dialog_tab = DialogTab::Export;
                    }
                    if form == Form::Wide {
                        preset_menu(app, ui);
                        commands_button(app, ui);
                    }
                    undo_redo(app, ui);
                });
            });
        });
}

fn file_label(app: &mut App, ui: &mut egui::Ui) {
    ui.label(RichText::new("/").color(theme::TEXT_FAINT));
    match app.file_label() {
        Some((name, dims)) => {
            let r = ui.add(
                egui::Label::new(RichText::new(name).color(theme::TEXT_2))
                    .truncate()
                    .sense(Sense::click()),
            );
            if r.on_hover_text(t(
                "Apri un'altra immagine (Ctrl+O)",
                "Open another image (Ctrl+O)",
            ))
            .clicked()
            {
                app.open_image();
            }
            ui.label(
                RichText::new(dims)
                    .monospace()
                    .size(11.0)
                    .color(theme::TEXT_MUTED),
            );
        }
        None => {
            if ui.link(t("Apri un'immagine…", "Open an image…")).clicked() {
                app.open_image();
            }
        }
    }
}

fn mode_switch(app: &mut App, ui: &mut egui::Ui, form: Form) {
    let mut mode = u8::from(app.view_is_video());
    let before_mode = mode;
    let (w, image) = if form == Form::Narrow {
        (52.0, t("Foto", "Image"))
    } else {
        (76.0, t("Immagine", "Image"))
    };
    egui::Frame::new()
        .fill(theme::APP_BG)
        .stroke(Stroke::new(1.0, theme::BORDER))
        .corner_radius(9)
        .inner_margin(egui::Margin::same(3))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.horizontal(|ui| {
                mode_button(ui, &mut mode, 0, image, w).on_hover_text(t(
                    "Lavora su un'immagine (con un video aperto: il fotogramma \
                            corrente)",
                    "Work on an image (with a video open: the current frame)",
                ));
                mode_button(ui, &mut mode, 1, "Video", w).on_hover_text(t(
                    "Timeline, keyframe ed esportazione MP4/GIF: apre un video, \
                            oppure anima l'immagine caricata",
                    "Timeline, keyframes and MP4/GIF export: opens a video, or \
                            animates the loaded image",
                ));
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
                app.open_video_dialog();
            }
        } else {
            app.view_video = false;
            if let Some(v) = app.video.as_mut() {
                v.playing = false;
            }
            app.request();
        }
    }
}

fn preset_menu(app: &mut App, ui: &mut egui::Ui) {
    let preset = app
        .preset_name
        .clone()
        .unwrap_or_else(|| t("Nessuno", "None").into());
    let pr = ui.add(
        egui::Button::new(RichText::new(format!("Preset · {preset}  ▾")).color(theme::TEXT))
            .truncate()
            .min_size(Vec2::new(0.0, 34.0))
            .corner_radius(8),
    );
    let mut run = None;
    egui::Popup::menu(&pr).show(|ui| {
        use crate::commands::Cmd;
        for (cmd, label) in [
            (Cmd::LoadPreset, t("Carica preset…", "Load preset…")),
            (Cmd::SavePreset, t("Salva preset…", "Save preset…")),
            (
                Cmd::ImportExternal,
                t("Importa preset esterno…", "Import external preset…"),
            ),
            (Cmd::ResetAll, t("Ripristina tutto", "Reset all")),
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
        crate::commands::run(app, c);
    }
}

fn commands_button(app: &mut App, ui: &mut egui::Ui) {
    let k = ui
        .add(
            egui::Button::new(
                RichText::new(t("⌕  Comandi   Ctrl K", "⌕  Commands   Ctrl K"))
                    .size(12.0)
                    .color(theme::TEXT_MUTED),
            )
            .fill(theme::APP_BG)
            .min_size(Vec2::new(0.0, 34.0))
            .corner_radius(8),
        )
        .on_hover_text(t(
            "Cerca ed esegui qualsiasi comando, effetto o algoritmo",
            "Search and run any command, effect or algorithm",
        ));
    if k.clicked() {
        app.palette.toggle();
    }
}

fn undo_redo(app: &mut App, ui: &mut egui::Ui) {
    let redo = ui
        .add_enabled(app.history.can_redo(), icon_button("↷"))
        .on_hover_text(t("Ripeti (Ctrl+Shift+Z)", "Redo (Ctrl+Shift+Z)"));
    if redo.clicked() {
        app.redo();
    }
    let undo = ui
        .add_enabled(app.history.can_undo(), icon_button("↶"))
        .on_hover_text(t("Annulla (Ctrl+Z)", "Undo (Ctrl+Z)"));
    if undo.clicked() {
        app.undo();
    }
}

fn icon_button(glyph: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(glyph).size(16.0).color(theme::TEXT_2))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .min_size(Vec2::splat(34.0))
        .corner_radius(8)
}

fn mode_button(ui: &mut egui::Ui, mode: &mut u8, v: u8, label: &str, w: f32) -> egui::Response {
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
    .min_size(Vec2::new(w, 26.0));
    let r = ui.add(b);
    if r.clicked() {
        *mode = v;
    }
    r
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
                    if app.form != Form::Wide {
                        return;
                    }
                    ui.label(small(
                        t(
                            "Doppio clic su uno slider: predefinito · Spazio: originale · \
                                    Ctrl+K: comandi",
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
