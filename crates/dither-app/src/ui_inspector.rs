//! Right-hand inspector: algorithm, palette, adjustments and effects.

use crate::catalog;
use crate::effects_ui;
use crate::theme;
use crate::widgets::{self, slider_f32, slider_u32};
use crate::{ui_tools, App, Tool};
use dither_core::{ColorMetric, Palette};
use eframe::egui::{self, Color32, RichText, Sense, Stroke, Vec2};

pub fn inspector(app: &mut App, ui: &mut egui::Ui) {
    let frame = egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(Stroke::new(1.0, theme::BORDER));
    let width = app.prefs.inspector_width.unwrap_or(360.0);
    let shown = egui::Panel::right("inspector")
        .default_size(width)
        .size_range(320.0..=560.0)
        .resizable(true)
        .frame(frame)
        .show(ui, |ui| {
            app.inspector_left_top = ui.max_rect().left_top();
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    egui::Frame::new()
                        .inner_margin(egui::Margin {
                            left: 16,
                            right: 16,
                            top: 16,
                            bottom: 12,
                        })
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            let (title, sub) = match app.tool() {
                                Tool::Dither => (
                                    "Dithering",
                                    crate::i18n::t("Algoritmo, palette ed effetti. Tutto si aggiorna dal vivo.", "Algorithm, palette and effects. Everything updates live."),
                                ),
                                Tool::Ascii => {
                                    ("ASCII", crate::i18n::t("L'immagine diventa testo: un carattere per cella.", "The image becomes text: one character per cell."))
                                }
                                Tool::Shapes => (
                                    crate::i18n::t("Forme", "Shapes"),
                                    crate::i18n::t("Una forma per cella, scelta in base alla luminosità.", "One shape per cell, chosen by brightness."),
                                ),
                                Tool::Woodcut => (
                                    crate::i18n::t("Incisione", "Woodcut"),
                                    crate::i18n::t("Stili da xilografia medievale: linee e neri pieni.", "Medieval woodcut styles: lines and solid blacks."),
                                ),
                                Tool::Light => (
                                    crate::i18n::t("Luce", "Light"),
                                    crate::i18n::t("Lens flare, cielo, aurora e particelle sopra o dentro l'immagine.", "Lens flare, sky, aurora and particles over or inside the image."),
                                ),
                            };
                            ui.label(
                                RichText::new(title)
                                    .family(theme::display())
                                    .size(17.0)
                                    .color(theme::TEXT),
                            );
                            ui.label(RichText::new(sub).size(12.0).color(theme::TEXT_MUTED));
                        });
                    widgets::separator(ui);
                    match app.tool() {
                        Tool::Ascii => ui_tools::ascii_section(ui, &mut app.settings.ascii),
                        Tool::Shapes => ui_tools::shapes_section(ui, &mut app.settings.shapes),
                        Tool::Dither | Tool::Woodcut => algorithm(app, ui),
                        Tool::Light => light(app, ui),
                    }
                    palette(app, ui);
                    adjustments(app, ui);
                    effects(app, ui);
                });
        });
    // Remember the width the user dragged the panel to.
    let w = shown.response.rect.width().round();
    if (w - width).abs() > 1.0 && !ui.input(|i| i.pointer.any_down()) {
        app.prefs.inspector_width = Some(w);
        app.prefs.save();
    }
}

fn algorithm(app: &mut App, ui: &mut egui::Ui) {
    let entries = catalog::entries();
    let shown = app
        .algo
        .hover_restore
        .clone()
        .unwrap_or_else(|| app.settings.algorithm.clone());
    let (cur_fam, cur_label) = catalog::identify(&shown);
    let entry = entries
        .iter()
        .find(|e| e.fam == cur_fam && e.label == cur_label);
    // Modified: parameters differ from the catalogue entry, or a pixel scale is set.
    let modified = entry.is_some_and(|e| catalog::switch(&e.algorithm, &shown) != e.algorithm)
        || app.settings.scale != 1;
    let reset = widgets::section_ex(
        ui,
        "sec-alg",
        crate::i18n::t("Algoritmo", "Algorithm"),
        if modified {
            crate::i18n::t("modificato", "modified")
        } else {
            cur_label
        },
        modified,
        true,
        |ui| {
            crate::ui_algo::field(app, ui);
            effects_ui::algorithm_params(ui, &mut app.settings.algorithm);
            slider_u32(
                ui,
                crate::i18n::t("Scala pixel", "Pixel scale"),
                &mut app.settings.scale,
                1..=32,
                1,
                |v| format!("{v}×"),
            );
        },
    );
    if reset {
        if let Some(e) = entry {
            app.settings.algorithm = e.algorithm.clone();
        }
        app.settings.scale = 1;
    }
}

fn palette(app: &mut App, ui: &mut egui::Ui) {
    let n = app.settings.palette.colors.len();
    let uses_palette = app.settings.algorithm.uses_palette();
    widgets::section(
        ui,
        "sec-pal",
        "Palette",
        &crate::trf!("{n} colori", "{n} colours"),
        true,
        |ui| {
            if !uses_palette {
                ui.label(
                    RichText::new(crate::i18n::t(
                        "L'algoritmo scelto non usa la palette.",
                        "The chosen algorithm doesn't use the palette.",
                    ))
                    .small()
                    .color(theme::TEXT_MUTED),
                );
            }
            // Library picker.
            let pal = app.settings.palette.clone();
            let pick = ui.add(
                egui::Button::new(RichText::new(format!("{}   ▾", pal.name)).color(theme::TEXT))
                    .min_size(Vec2::new(ui.available_width(), 36.0))
                    .corner_radius(8),
            );
            let mut picked: Option<Palette> = None;
            egui::Popup::menu(&pick).width(300.0).show(|ui| {
                egui::ScrollArea::vertical()
                    .max_height(420.0)
                    .show(ui, |ui| {
                        for cat in app.library.categories() {
                            widgets::overline(ui, &cat);
                            for p in app.library.palettes.iter().filter(|p| {
                                p.category
                                    .as_deref()
                                    .unwrap_or(crate::i18n::t("Altro", "Other"))
                                    == cat
                            }) {
                                let r = ui.horizontal(|ui| {
                                    widgets::swatches(ui, &p.colors[..p.colors.len().min(8)], 10.0);
                                    ui.add(egui::Button::selectable(
                                        p.name == pal.name && p.category == pal.category,
                                        &p.name,
                                    ))
                                });
                                if r.inner.clicked() {
                                    picked = Some(p.clone());
                                }
                            }
                        }
                    });
            });
            if let Some(p) = picked {
                app.settings.palette = p;
                app.selected_swatch = 0;
            }

            // Big swatches.
            let cols = 5usize;
            let w = (ui.available_width() - 4.0 * (cols as f32 - 1.0)) / cols as f32;
            app.selected_swatch = app.selected_swatch.min(n.saturating_sub(1));
            egui::Grid::new("sw").spacing([4.0, 4.0]).show(ui, |ui| {
                for (i, c) in pal.colors.iter().enumerate() {
                    let (rect, r) = ui.allocate_exact_size(Vec2::new(w, 36.0), Sense::click());
                    let p = ui.painter();
                    p.rect_filled(rect, 6.0, Color32::from_rgb(c.0, c.1, c.2));
                    if i == app.selected_swatch {
                        p.rect_stroke(
                            rect,
                            6.0,
                            Stroke::new(2.0, theme::TEXT),
                            egui::StrokeKind::Inside,
                        );
                    }
                    if r.on_hover_text(c.to_hex()).clicked() {
                        app.selected_swatch = i;
                    }
                    if (i + 1) % cols == 0 {
                        ui.end_row();
                    }
                }
            });
            if let Some(c) = pal.colors.get(app.selected_swatch) {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(c.to_hex())
                            .monospace()
                            .size(11.0)
                            .color(theme::TEXT_MUTED),
                    );
                    if let Some(share) =
                        pal.shares.as_ref().and_then(|s| s.get(app.selected_swatch))
                    {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(crate::trf!(
                                    "copertura {share:.0}%",
                                    "coverage {share:.0}%"
                                ))
                                .monospace()
                                .size(11.0)
                                .color(theme::TEXT_MUTED),
                            );
                        });
                    }
                });
            }
            ui.columns(2, |cols| {
                let has = app.source.is_some();
                let full = Vec2::new(cols[0].available_width(), 30.0);
                if cols[0]
                    .add_enabled(
                        has,
                        egui::Button::new(
                            RichText::new(crate::i18n::t(
                                "Estrai dall'immagine",
                                "Extract from image",
                            ))
                            .size(12.0),
                        )
                        .min_size(full),
                    )
                    .clicked()
                {
                    app.extract_palette();
                }
                cols[1].add(
                    egui::DragValue::new(&mut app.extract_count)
                        .range(2..=32)
                        .suffix(crate::i18n::t(" colori", " colours")),
                );
            });
            ui.columns(2, |cols| {
                let full = Vec2::new(cols[0].available_width(), 30.0);
                if cols[0]
                    .add(
                        egui::Button::new(
                            RichText::new(crate::i18n::t("Importa…", "Import…")).size(12.0),
                        )
                        .min_size(full),
                    )
                    .on_hover_text(crate::i18n::t(
                        "Aggiungi file JSON alla libreria",
                        "Add JSON files to the library",
                    ))
                    .clicked()
                {
                    app.import_palettes();
                }
                if cols[1]
                    .add(
                        egui::Button::new(
                            RichText::new(crate::i18n::t("Esporta…", "Export…")).size(12.0),
                        )
                        .min_size(full),
                    )
                    .clicked()
                {
                    app.export_palette();
                }
            });
            if app.settings.palette.category.as_deref() == Some("Extracted")
                && widgets::secondary(
                    ui,
                    crate::i18n::t("Salva nella libreria", "Save to the library"),
                )
                .clicked()
            {
                let mut p = app.settings.palette.clone();
                p.name = format!("{} {}", app.base_name(), p.colors.len());
                p.category = Some(crate::i18n::t("Le mie palette", "My palettes").into());
                app.status = match app.library.add(p.clone()) {
                    Ok(()) => crate::trf!(
                        "«{}» salvata nella libreria",
                        "«{}» saved to the library",
                        p.name
                    ),
                    Err(e) => crate::trf!("Impossibile salvare: {e}", "Can't save: {e}"),
                };
                app.settings.palette = p;
            }
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(crate::i18n::t("Confronto colori", "Colour comparison"))
                        .color(theme::TEXT_2),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    widgets::segmented(
                        ui,
                        &mut app.settings.metric,
                        &[
                            (ColorMetric::Rgb, "RGB"),
                            (ColorMetric::OkLab, "OKLab"),
                            (ColorMetric::Redmean, "Redmean"),
                        ],
                    );
                });
            });
        },
    );
}

fn adjustments(app: &mut App, ui: &mut egui::Ui) {
    let a = &app.settings.adjustments;
    let d = dither_core::Adjustments::default();
    let modified = [
        a.brightness != d.brightness,
        a.exposure != d.exposure,
        a.contrast != d.contrast,
        a.gamma != d.gamma,
        a.saturation != d.saturation,
        a.highlights != d.highlights,
        a.hue != d.hue,
        a.denoise != d.denoise,
        a.blur != d.blur,
        a.sharpen != d.sharpen,
        a.invert,
        a.black != d.black,
        a.white != d.white,
        !a.curve.is_empty(),
    ]
    .iter()
    .filter(|b| **b)
    .count();
    let summary = if modified == 0 {
        crate::i18n::t("nessuna modifica", "no changes").to_string()
    } else {
        crate::trf!("{modified} modificate", "{modified} changed")
    };
    let reset = widgets::section_ex(
        ui,
        "sec-adj",
        crate::i18n::t("Regolazioni immagine", "Image adjustments"),
        &summary,
        modified > 0,
        false,
        |ui| {
            let a = &mut app.settings.adjustments;
            let signed = |v: f32| format!("{v:+.2}");
            slider_f32(
                ui,
                crate::i18n::t("Luminosità", "Brightness"),
                &mut a.brightness,
                -1.0..=1.0,
                0.0,
                signed,
            );
            slider_f32(
                ui,
                crate::i18n::t("Esposizione", "Exposure"),
                &mut a.exposure,
                0.0..=3.0,
                1.0,
                |v| format!("{:.0}%", v * 100.0),
            );
            slider_f32(
                ui,
                crate::i18n::t("Contrasto", "Contrast"),
                &mut a.contrast,
                -1.0..=1.0,
                0.0,
                signed,
            );
            slider_f32(ui, "Gamma", &mut a.gamma, 0.2..=3.0, 1.0, |v| {
                format!("{v:.2}")
            });
            slider_f32(
                ui,
                crate::i18n::t("Saturazione", "Saturation"),
                &mut a.saturation,
                -1.0..=1.0,
                0.0,
                signed,
            );
            slider_f32(
                ui,
                crate::i18n::t("Luci", "Highlights"),
                &mut a.highlights,
                -1.0..=1.0,
                0.0,
                signed,
            );
            slider_f32(
                ui,
                crate::i18n::t("Tonalità", "Hue"),
                &mut a.hue,
                -180.0..=180.0,
                0.0,
                |v| format!("{v:+.0}°"),
            );
            slider_f32(
                ui,
                crate::i18n::t("Riduzione rumore", "Noise reduction"),
                &mut a.denoise,
                0.0..=1.0,
                0.0,
                |v| format!("{:.0}%", v * 100.0),
            );
            slider_u32(
                ui,
                crate::i18n::t("Sfocatura", "Blur"),
                &mut a.blur,
                0..=20,
                0,
                |v| v.to_string(),
            );
            slider_f32(
                ui,
                crate::i18n::t("Nitidezza", "Sharpen"),
                &mut a.sharpen,
                0.0..=3.0,
                0.0,
                |v| format!("{v:.1}"),
            );
            widgets::overline(ui, crate::i18n::t("Livelli e curva", "Levels and curve"));
            let pct = |v: f32| format!("{:.0}%", v * 100.0);
            slider_f32(
                ui,
                crate::i18n::t("Punto del nero", "Black point"),
                &mut a.black,
                0.0..=1.0,
                0.0,
                pct,
            );
            slider_f32(
                ui,
                crate::i18n::t("Punto del bianco", "White point"),
                &mut a.white,
                0.0..=1.0,
                1.0,
                pct,
            );
            crate::widgets::curve_editor(ui, app.accent, &mut a.curve);
            let inv = a.invert;
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(if inv {
                            crate::i18n::t("Inverti ✓", "Invert ✓")
                        } else {
                            crate::i18n::t("Inverti", "Invert")
                        })
                        .size(12.0),
                    )
                    .selected(inv)
                    .min_size(Vec2::new(ui.available_width(), 30.0)),
                )
                .clicked()
            {
                a.invert = !a.invert;
            }
        },
    );
    if reset {
        app.settings.adjustments = Default::default();
    }
}

fn light(app: &mut App, ui: &mut egui::Ui) {
    let accent = app.accent;
    crate::ui_light::light_section(
        ui,
        accent,
        &mut app.settings.light,
        &mut app.settings.mode,
        &mut app.selected_light,
    );
    let mut create = None;
    widgets::section(
        ui,
        "sec-canvas",
        crate::i18n::t("Nuova tela", "New canvas"),
        crate::i18n::t("senza foto", "no photo"),
        false,
        |ui| {
            create = crate::ui_light::canvas_picker(ui);
        },
    );
    if let Some((w, h, c)) = create {
        let ctx = ui.ctx().clone();
        app.new_canvas(&ctx, w, h, c);
    }
}

fn effects(app: &mut App, ui: &mut egui::Ui) {
    let active = app.settings.effects.iter().filter(|l| l.enabled).count();
    let accent = app.accent;
    widgets::section(
        ui,
        "sec-fx",
        crate::i18n::t("Effetti", "Effects"),
        &crate::trf!("{active} attivi", "{active} on"),
        true,
        |ui| {
            effects_ui::effect_stack(
                ui,
                accent,
                &mut app.settings.effects,
                &mut app.selected_effect,
            );
        },
    );
}
