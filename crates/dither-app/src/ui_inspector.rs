//! Right-hand inspector: algorithm, palette, adjustments and effects.

use crate::catalog;
use crate::i18n::t;
use crate::theme;
use crate::widgets::{self, slider_f32, slider_u32};
use crate::{ui_algo_params, ui_ascii, ui_effects, ui_shapes};
use crate::{App, Tool};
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
            contents(app, ui);
        });
    // Remember the width the user dragged the panel to.
    let w = shown.response.rect.width().round();
    if (w - width).abs() > 1.0 && !ui.input(|i| i.pointer.any_down()) {
        app.prefs.inspector_width = Some(w);
        app.prefs.save();
    }
}

/// Tool tabs and every section, scrolling.
pub fn contents(app: &mut App, ui: &mut egui::Ui) {
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            tool_tabs(app, ui);
            widgets::separator(ui);
            tool_sections(app, ui);
            palette(app, ui);
            adjustments(app, ui);
            effects(app, ui);
            crate::keyboard::reveal(ui);
        });
}

/// One group of the inspector, for the phone layout.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Tool,
    Palette,
    Adjust,
    Effects,
}

/// Only the sections of `part`, scrolling.
pub fn part(app: &mut App, ui: &mut egui::Ui, part: Part) {
    let ctx = ui.ctx().clone();
    egui::ScrollArea::vertical()
        .id_salt(part as u8)
        .auto_shrink(false)
        .show(ui, |ui| {
            match part {
                Part::Tool => {
                    tool_tabs(app, ui);
                    widgets::flat_section(&ctx, Some("sec-alg"));
                    tool_sections(app, ui);
                }
                Part::Palette => {
                    widgets::flat_section(&ctx, Some("sec-pal"));
                    palette(app, ui);
                }
                Part::Adjust => {
                    widgets::flat_section(&ctx, Some("sec-adj"));
                    adjustments(app, ui);
                }
                Part::Effects => {
                    widgets::flat_section(&ctx, Some("sec-fx"));
                    effects(app, ui);
                }
            }
            crate::keyboard::reveal(ui);
        });
    widgets::flat_section(&ctx, None);
}

fn tool_tabs(app: &mut App, ui: &mut egui::Ui) {
    let phone = app.form == crate::ui_layout::Form::Narrow;
    let tabs = [
        (Tool::Dither, "Dither"),
        (Tool::Ascii, "ASCII"),
        (Tool::Shapes, t("Forme", "Shapes")),
        (Tool::Woodcut, t("Incisione", "Woodcut")),
        (Tool::Light, t("Luce", "Light")),
    ];
    egui::Frame::new()
        .inner_margin(egui::Margin {
            left: 16,
            right: 16,
            top: if phone { 4 } else { 16 },
            bottom: if phone { 4 } else { 12 },
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut tool = app.tool();
            let mut changed = false;
            if phone {
                widgets::strip(ui, "tools", |ui| {
                    changed = widgets::segmented(ui, &mut tool, &tabs);
                });
            } else {
                changed = widgets::segmented(ui, &mut tool, &tabs);
            }
            if changed {
                app.set_tool(tool);
            }
            if !phone {
                ui.add_space(4.0);
                let sub = tool_hint(app.tool());
                ui.label(RichText::new(sub).size(12.0).color(theme::TEXT_MUTED));
            }
        });
}

fn tool_sections(app: &mut App, ui: &mut egui::Ui) {
    match app.tool() {
        Tool::Ascii => ui_ascii::ascii_section(ui, &mut app.settings.ascii),
        Tool::Shapes => ui_shapes::shapes_section(ui, &mut app.settings.shapes),
        Tool::Dither | Tool::Woodcut => algorithm(app, ui),
        Tool::Light => light(app, ui),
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
        t("Algoritmo", "Algorithm"),
        if modified {
            t("modificato", "modified")
        } else {
            cur_label
        },
        modified,
        true,
        |ui| {
            if app.form == crate::ui_layout::Form::Narrow {
                crate::ui_algo::strip(app, ui);
            } else {
                crate::ui_algo::field(app, ui);
            }
            ui_algo_params::algorithm_params(ui, &mut app.settings.algorithm);
            slider_u32(
                ui,
                t("Scala pixel", "Pixel scale"),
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
                    RichText::new(t(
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
            if pick.clicked() {
                app.pal_pick = (!app.pal_pick.0, None);
            }
            if app.pal_pick.0 {
                let phone = app.form == crate::ui_layout::Form::Narrow;
                let screen = ui.ctx().content_rect();
                let pos = if phone {
                    // Over the panel, not over the photo: each pick shows at once.
                    let panel = ui.clip_rect();
                    egui::pos2(panel.left(), panel.top() - 24.0)
                        .min(screen.max - Vec2::splat(300.0))
                } else {
                    app.pal_pick.1.unwrap_or_else(|| {
                        egui::pos2(pick.rect.left() - 322.0, pick.rect.top())
                            .max(egui::pos2(76.0, 60.0))
                    })
                };
                let area = egui::Area::new(egui::Id::NULL.with("palette-picker"))
                    .order(egui::Order::Foreground)
                    .movable(!phone)
                    .constrain_to(screen)
                    .default_size(screen.size())
                    .current_pos(pos)
                    .show(ui.ctx(), |ui| {
                        egui::Frame::new()
                            .fill(theme::PANEL)
                            .stroke(Stroke::new(1.0, theme::BORDER_STRONG))
                            .corner_radius(12)
                            .shadow(egui::epaint::Shadow {
                                offset: [0, 16],
                                blur: 48,
                                spread: 0,
                                color: Color32::from_black_alpha(140),
                            })
                            .inner_margin(egui::Margin::same(12))
                            .show(ui, |ui| {
                                ui.set_width(if phone {
                                    screen.width().min(420.0) - 26.0
                                } else {
                                    290.0
                                });
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(t("⠿ Palette", "⠿ Palettes"))
                                            .family(theme::display())
                                            .size(15.0)
                                            .color(theme::TEXT),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if widgets::small_button(ui, "✕").clicked() {
                                                app.pal_pick.0 = false;
                                            }
                                        },
                                    );
                                });
                                egui::ScrollArea::vertical()
                                    .max_height(if phone {
                                        screen.bottom() - pos.y - 80.0
                                    } else {
                                        420.0
                                    })
                                    .auto_shrink([!phone, true])
                                    .show(ui, |ui| {
                                        for cat in app.library.categories() {
                                            widgets::overline(ui, &cat);
                                            for p in app.library.palettes.iter().filter(|p| {
                                                p.category.as_deref().unwrap_or(t("Altro", "Other"))
                                                    == cat
                                            }) {
                                                let r = ui.horizontal(|ui| {
                                                    if theme::touch() {
                                                        ui.set_min_width(ui.available_width());
                                                    }
                                                    widgets::swatches(
                                                        ui,
                                                        &p.colors[..p.colors.len().min(8)],
                                                        10.0,
                                                    );
                                                    ui.add(egui::Button::selectable(
                                                        p.name == pal.name
                                                            && p.category == pal.category,
                                                        &p.name,
                                                    ))
                                                });
                                                // On touch the whole row answers.
                                                let row = theme::touch()
                                                    && ui
                                                        .interact(
                                                            r.response.rect,
                                                            r.response.id.with("row"),
                                                            Sense::click(),
                                                        )
                                                        .clicked();
                                                if r.inner.clicked() || row {
                                                    picked = Some(p.clone());
                                                }
                                            }
                                        }
                                    });
                            });
                    });
                app.pal_pick.1 = Some(area.response.rect.min);
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    app.pal_pick.0 = false;
                }
            }
            if let Some(p) = picked {
                app.settings.palette = p;
                app.settings.remap = Default::default();
                app.highlight = None;
                app.selected_swatch = 0;
            }

            // Big swatches: drag one onto another to move it there.
            let cols = 5usize;
            let w = (ui.available_width() - 4.0 * (cols as f32 - 1.0)) / cols as f32;
            app.selected_swatch = app.selected_swatch.min(n.saturating_sub(1));
            let mut moved: Option<(usize, usize)> = None;
            egui::Grid::new("sw").spacing([4.0, 4.0]).show(ui, |ui| {
                for (i, c) in pal.colors.iter().enumerate() {
                    let (rect, r) = ui.allocate_exact_size(
                        Vec2::new(w, theme::hit(36.0)),
                        Sense::click_and_drag(),
                    );
                    if widgets::picked_up(ui, &r) {
                        egui::DragAndDrop::set_payload(ui.ctx(), i);
                    }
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
                    if let Some(from) = r.dnd_hover_payload::<usize>() {
                        if *from != i {
                            let x = if *from < i { rect.right() } else { rect.left() };
                            p.line_segment(
                                [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
                                Stroke::new(3.0, theme::TEXT),
                            );
                        }
                    }
                    if let Some(from) = r.dnd_release_payload::<usize>() {
                        moved = Some((*from, i));
                    }
                    if r.on_hover_text(format!(
                        "{}\n{}",
                        c.to_hex(),
                        t("Trascina per cambiare l'ordine", "Drag to reorder")
                    ))
                    .clicked()
                    {
                        app.selected_swatch = i;
                    }
                    if (i + 1) % cols == 0 {
                        ui.end_row();
                    }
                }
            });
            if let Some((from, to)) = moved.filter(|(a, b)| a != b) {
                app.move_swatch(from, to);
            }
            if uses_palette && n > 1 {
                ui.checkbox(
                    &mut app.settings.ordered_tones,
                    t("L'ordine decide i toni", "Order sets the tones"),
                )
                .on_hover_text(t(
                    "Il primo colore prende i toni più scuri, l'ultimo i più chiari, a fasce uguali. Trascina i campioni per cambiare quale fascia prende quale colore. Spento: ogni pixel prende il colore più vicino.",
                    "The first colour takes the darkest tones, the last the lightest, in equal bands. Drag swatches to change which band gets which colour. Off: each pixel takes its nearest colour.",
                ));
            }
            if uses_palette && n > 0 {
                crate::ui_remap::opacity_section(app, ui);
                tonal_map(ui, &mut app.settings);
            }
            if uses_palette && n > 0 {
                crate::ui_remap::section(app, ui);
            }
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
                            RichText::new(t("Estrai dall'immagine", "Extract from image"))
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
                        .suffix(t(" colori", " colours")),
                );
            });
            ui.columns(2, |cols| {
                let full = Vec2::new(cols[0].available_width(), 30.0);
                if cols[0]
                    .add(
                        egui::Button::new(RichText::new(t("Importa…", "Import…")).size(12.0))
                            .min_size(full),
                    )
                    .on_hover_text(t(
                        "Aggiungi file JSON alla libreria",
                        "Add JSON files to the library",
                    ))
                    .clicked()
                {
                    app.import_palettes();
                }
                if cols[1]
                    .add(
                        egui::Button::new(RichText::new(t("Esporta…", "Export…")).size(12.0))
                            .min_size(full),
                    )
                    .clicked()
                {
                    app.export_palette();
                }
            });
            if app.settings.palette.category.as_deref() == Some("Extracted")
                && widgets::secondary(ui, t("Salva nella libreria", "Save to the library"))
                    .clicked()
            {
                let mut p = app.settings.palette.clone();
                p.name = format!("{} {}", app.base_name(), p.colors.len());
                p.category = Some(t("Le mie palette", "My palettes").into());
                app.save_to_library(p.clone());
                app.settings.palette = p;
            }
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(t("Confronto colori", "Colour comparison")).color(theme::TEXT_2),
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
        t("nessuna modifica", "no changes").to_string()
    } else {
        crate::trf!("{modified} modificate", "{modified} changed")
    };
    let reset = widgets::section_ex(
        ui,
        "sec-adj",
        t("Regolazioni immagine", "Image adjustments"),
        &summary,
        modified > 0,
        false,
        |ui| {
            let a = &mut app.settings.adjustments;
            let signed = |v: f32| format!("{v:+.2}");
            slider_f32(
                ui,
                t("Luminosità", "Brightness"),
                &mut a.brightness,
                -1.0..=1.0,
                0.0,
                signed,
            );
            slider_f32(
                ui,
                t("Esposizione", "Exposure"),
                &mut a.exposure,
                0.0..=3.0,
                1.0,
                |v| format!("{:.0}%", v * 100.0),
            );
            slider_f32(
                ui,
                t("Contrasto", "Contrast"),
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
                t("Saturazione", "Saturation"),
                &mut a.saturation,
                -1.0..=1.0,
                0.0,
                signed,
            );
            slider_f32(
                ui,
                t("Luci", "Highlights"),
                &mut a.highlights,
                -1.0..=1.0,
                0.0,
                signed,
            );
            slider_f32(
                ui,
                t("Tonalità", "Hue"),
                &mut a.hue,
                -180.0..=180.0,
                0.0,
                |v| format!("{v:+.0}°"),
            );
            slider_f32(
                ui,
                t("Riduzione rumore", "Noise reduction"),
                &mut a.denoise,
                0.0..=1.0,
                0.0,
                |v| format!("{:.0}%", v * 100.0),
            );
            slider_u32(ui, t("Sfocatura", "Blur"), &mut a.blur, 0..=20, 0, |v| {
                v.to_string()
            });
            slider_f32(
                ui,
                t("Nitidezza", "Sharpen"),
                &mut a.sharpen,
                0.0..=3.0,
                0.0,
                |v| format!("{v:.1}"),
            );
            widgets::overline(ui, t("Livelli e curva", "Levels and curve"));
            let pct = |v: f32| format!("{:.0}%", v * 100.0);
            slider_f32(
                ui,
                t("Punto del nero", "Black point"),
                &mut a.black,
                0.0..=1.0,
                0.0,
                pct,
            );
            slider_f32(
                ui,
                t("Punto del bianco", "White point"),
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
                            t("Inverti ✓", "Invert ✓")
                        } else {
                            t("Inverti", "Invert")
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
        t("Nuova tela", "New canvas"),
        t("senza foto", "no photo"),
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
        t("Effetti", "Effects"),
        &crate::trf!("{active} attivi", "{active} on"),
        true,
        |ui| {
            ui_effects::effect_stack(
                ui,
                accent,
                &mut app.settings.effects,
                &mut app.selected_effect,
            );
        },
    );
}

/// One line on what a tool does, under the tool tabs.
fn tool_hint(tool: Tool) -> &'static str {
    match tool {
        Tool::Dither => t(
            "Algoritmo, palette ed effetti. Tutto si aggiorna dal vivo.",
            "Algorithm, palette and effects. Everything updates live.",
        ),
        Tool::Ascii => t(
            "L'immagine diventa testo: un carattere per cella.",
            "The image becomes text: one character per cell.",
        ),
        Tool::Shapes => t(
            "Una forma per cella, scelta in base alla luminosità.",
            "One shape per cell, chosen by brightness.",
        ),
        Tool::Woodcut => t(
            "Stili da xilografia medievale: linee e neri pieni.",
            "Medieval woodcut styles: lines and solid blacks.",
        ),
        Tool::Light => t(
            "Lens flare, cielo, aurora e particelle sopra o dentro l'immagine.",
            "Lens flare, sky, aurora and particles over or inside the image.",
        ),
    }
}

/// Grey ramp (top) next to the palette colour each grey is replaced with (bottom).
fn tonal_map(ui: &mut egui::Ui, st: &mut dither_core::Settings) {
    widgets::overline(ui, t("Cosa sostituisce", "What it replaces"));
    let pal = st.palette.clone();
    let n = pal.colors.len();
    let ordered = st.ordered_tones && n > 1;
    let m = dither_core::color::Matcher::new(&pal.colors, st.metric);
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::hover());
    // Band edges (grey 0..=1) when ordered; handles below move them.
    let mut cuts = st.tone_cuts.clone();
    if ordered && cuts.len() != n - 1 {
        cuts = dither_core::equal_tone_cuts(n);
    }
    let steps = 64usize;
    let w = rect.width() / steps as f32;
    let p = ui.painter();
    for i in 0..steps {
        let x01 = i as f32 / (steps - 1) as f32;
        let v = (x01 * 255.0).round();
        let c = if ordered {
            pal.colors[cuts.iter().filter(|c| **c <= x01).count()]
        } else {
            pal.colors[m.nearest(v, v, v)]
        };
        let x = rect.left() + i as f32 * w;
        let g = v as u8;
        p.rect_filled(
            egui::Rect::from_min_size(egui::pos2(x, rect.top()), Vec2::new(w + 0.5, 13.0)),
            0.0,
            Color32::from_rgb(g, g, g),
        );
        p.rect_filled(
            egui::Rect::from_min_size(egui::pos2(x, rect.top() + 15.0), Vec2::new(w + 0.5, 15.0)),
            0.0,
            Color32::from_rgb(c.0, c.1, c.2),
        );
    }
    let mut changed = false;
    if ordered {
        const GAP: f32 = 0.02;
        for k in 0..cuts.len() {
            let x = rect.left() + cuts[k] * rect.width();
            let hit = egui::Rect::from_center_size(
                egui::pos2(x, rect.center().y),
                Vec2::new(10.0, rect.height()),
            );
            let r = ui
                .interact(
                    hit,
                    egui::Id::NULL.with(("tone-cut", k)),
                    Sense::click_and_drag(),
                )
                .on_hover_cursor(egui::CursorIcon::ResizeHorizontal)
                .on_hover_text(t(
                    "Trascina per allargare o restringere la fascia. Doppio clic: fasce uguali.",
                    "Drag to widen or narrow the band. Double-click: equal bands.",
                ));
            if r.dragged() {
                let lo = if k > 0 { cuts[k - 1] + GAP } else { 0.0 };
                let hi = cuts.get(k + 1).map_or(1.0, |c| c - GAP);
                cuts[k] = ((cuts[k] + r.drag_delta().x / rect.width()).clamp(lo, hi)).min(hi);
                changed = true;
            }
            if r.double_clicked() {
                cuts = dither_core::equal_tone_cuts(n);
                changed = true;
            }
            let hot = r.hovered() || r.dragged();
            ui.painter().rect_filled(
                egui::Rect::from_center_size(
                    egui::pos2(x, rect.top() + 22.0),
                    Vec2::new(if hot { 5.0 } else { 3.0 }, 22.0),
                ),
                2.0,
                theme::TEXT,
            );
        }
    }
    if changed {
        st.tone_cuts = if cuts == dither_core::equal_tone_cuts(n) {
            Vec::new()
        } else {
            cuts
        };
    }
    resp.on_hover_text(if ordered {
        t(
            "Sopra: toni di grigio dell'originale. Sotto: il colore che li sostituisce, nell'ordine della palette. Le manopole spostano il confine tra due colori.",
            "Top: grey tones of the original. Bottom: the colour that replaces them, in palette order. The handles move the edge between two colours.",
        )
    } else {
        t(
            "Sopra: toni di grigio dell'originale. Sotto: il colore della palette che li sostituisce (il più vicino). Attiva «L'ordine decide i toni» per regolare le fasce.",
            "Top: grey tones of the original. Bottom: the palette colour that replaces them (nearest). Turn on “Order sets the tones” to adjust the bands.",
        )
    });
}
