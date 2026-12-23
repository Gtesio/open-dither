//! Colour mapping: replace palette colours in the result, with the share of each colour.

use crate::i18n::t;
use crate::theme;
use crate::App;
use dither_core::remap::Entry;
use dither_core::Rgb;
use eframe::egui::{self, Color32, RichText, Stroke, Vec2};

fn col(c: Rgb) -> Color32 {
    Color32::from_rgb(c.0, c.1, c.2)
}

pub fn section(app: &mut App, ui: &mut egui::Ui) {
    let n = app.settings.palette.colors.len();
    if n == 0 {
        return;
    }
    let mut changed = false;
    let mut highlight = app.highlight;
    widgets_header(app, ui);
    let pal = app.settings.palette.clone();
    let sel = app.selected_swatch.min(n - 1);
    let rows: Vec<usize> = if app.remap_advanced {
        (0..n).collect()
    } else {
        vec![sel]
    };
    for i in rows {
        let base = pal.colors[i];
        let cur = app.settings.remap.get(i);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(22.0), egui::Sense::hover());
            ui.painter().rect_filled(r, 5.0, col(base));
            ui.label(RichText::new("→").color(theme::TEXT_MUTED));
            let mut c = cur.map(|e| e.color).unwrap_or([base.0, base.1, base.2]);
            if ui.color_edit_button_srgb(&mut c).changed() {
                let amount = cur.map(|e| e.amount).unwrap_or(1.0);
                app.settings.remap.set(i, Some(Entry { color: c, amount }));
                changed = true;
            }
            if let Some(e) = cur {
                let mut a = e.amount * 100.0;
                if ui
                    .add(egui::Slider::new(&mut a, 0.0..=100.0).suffix("%").integer())
                    .on_hover_text(t("Intensità della sostituzione", "Replacement strength"))
                    .changed()
                {
                    app.settings.remap.set(
                        i,
                        Some(Entry {
                            amount: a / 100.0,
                            ..e
                        }),
                    );
                    changed = true;
                }
                if crate::widgets::small_button(ui, "↺")
                    .on_hover_text(t("Ripristina questo colore", "Reset this colour"))
                    .clicked()
                {
                    app.settings.remap.set(i, None);
                    changed = true;
                }
            }
            let on = highlight == Some(i);
            if ui
                .selectable_label(on, "👁")
                .on_hover_text(t(
                    "Evidenzia sul disegno i pixel di questo colore",
                    "Highlight this colour's pixels on the canvas",
                ))
                .clicked()
            {
                highlight = if on { None } else { Some(i) };
            }
        });
        if app.remap_advanced {
            share_bar(ui, app.presence.get(i).copied().unwrap_or(0.0), base);
        }
    }
    if !app.remap_advanced {
        ui.horizontal(|ui| {
            if ui
                .button(t("Inverti", "Invert"))
                .on_hover_text(t(
                    "Sostituisce il colore con il suo negativo",
                    "Replace the colour with its negative",
                ))
                .clicked()
            {
                let b = pal.colors[sel];
                app.settings.remap.set(
                    sel,
                    Some(Entry {
                        color: [255 - b.0, 255 - b.1, 255 - b.2],
                        amount: 1.0,
                    }),
                );
                changed = true;
            }
            if let Some(e) = app.settings.remap.get(sel) {
                if ui
                    .button(t("Deriva gli altri", "Derive the others"))
                    .on_hover_text(t(
                        "Sposta tutti gli altri colori della stessa differenza (per canale)",
                        "Shift every other colour by the same per-channel difference",
                    ))
                    .clicked()
                {
                    let b = pal.colors[sel];
                    let d = [
                        e.color[0] as i32 - b.0 as i32,
                        e.color[1] as i32 - b.1 as i32,
                        e.color[2] as i32 - b.2 as i32,
                    ];
                    for (i, c) in pal.colors.iter().enumerate() {
                        if i != sel {
                            let f = |v: u8, d: i32| (v as i32 + d).clamp(0, 255) as u8;
                            app.settings.remap.set(
                                i,
                                Some(Entry {
                                    color: [f(c.0, d[0]), f(c.1, d[1]), f(c.2, d[2])],
                                    amount: e.amount,
                                }),
                            );
                        }
                    }
                    changed = true;
                }
            }
        });
    }
    if app.remap_advanced {
        changed |= ranges_ui(app, ui);
    }
    if app.settings.remap.recolours() && ui.button(t("Azzera mappatura", "Clear mapping")).clicked()
    {
        app.settings.remap.entries.clear();
        app.settings.remap.ranges.clear();
        changed = true;
    }
    if highlight != app.highlight {
        app.highlight = highlight;
        changed = true;
    }
    if changed {
        app.remap_dirty = true;
    }
}

/// One opacity slider per palette colour: 100% shows the colour, 0% removes it.
pub fn opacity_section(app: &mut App, ui: &mut egui::Ui) {
    let colors = app.settings.palette.colors.clone();
    if colors.is_empty() {
        return;
    }
    let mut changed = false;
    crate::widgets::overline(ui, t("Opacità dei colori", "Colour opacity"));
    egui::ScrollArea::vertical()
        .id_salt("opacity")
        .max_height(theme::hit(24.0) * 8.0)
        .show(ui, |ui| {
            for (i, &c) in colors.iter().enumerate() {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(18.0), egui::Sense::hover());
                    ui.painter().rect_filled(r, 4.0, col(c));
                    let mut o = app.settings.remap.opacity(i) * 100.0;
                    if ui
                        .add(egui::Slider::new(&mut o, 0.0..=100.0).suffix("%").integer())
                        .on_hover_text(t(
                            "100%: colore pieno. 0%: colore rimosso, trasparente nei PNG",
                            "100%: solid colour. 0%: colour removed, transparent in PNGs",
                        ))
                        .changed()
                    {
                        app.settings.remap.set_opacity(i, o / 100.0);
                        changed = true;
                    }
                });
            }
        });
    if app.settings.remap.fades()
        && ui
            .button(t("Tutti opachi", "All opaque"))
            .on_hover_text(t(
                "Riporta ogni colore al 100%",
                "Set every colour back to 100%",
            ))
            .clicked()
    {
        app.settings.remap.opacity.clear();
        changed = true;
    }
    if changed {
        app.remap_dirty = true;
    }
}

fn widgets_header(app: &mut App, ui: &mut egui::Ui) {
    crate::widgets::overline(ui, t("Mappatura colori", "Colour mapping"));
    ui.horizontal(|ui| {
        ui.selectable_value(&mut app.remap_advanced, false, t("Semplice", "Simple"));
        ui.selectable_value(&mut app.remap_advanced, true, t("Avanzata", "Advanced"));
    });
}

/// How much of the result a palette colour covers.
fn share_bar(ui: &mut egui::Ui, pct: f32, c: Rgb) {
    let (rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 8.0), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 4.0, theme::APP_BG);
    let mut f = rect;
    f.set_width(rect.width() * (pct / 100.0).clamp(0.0, 1.0));
    p.rect_filled(f, 4.0, col(c));
    p.rect_stroke(
        rect,
        4.0,
        Stroke::new(1.0, theme::BORDER),
        egui::StrokeKind::Inside,
    );
    ui.label(
        RichText::new(format!("{pct:.1}%"))
            .monospace()
            .size(10.0)
            .color(theme::TEXT_MUTED),
    );
}

/// Rules that replace every palette colour in a hue / lightness range.
fn ranges_ui(app: &mut App, ui: &mut egui::Ui) -> bool {
    use dither_core::remap::RangeRule;
    let mut changed = false;
    crate::widgets::overline(ui, t("Per intervallo", "By range"));
    let mut remove = None;
    for (k, r) in app.settings.remap.ranges.iter_mut().enumerate() {
        egui::Frame::new()
            .stroke(Stroke::new(1.0, theme::BORDER))
            .corner_radius(8)
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(t("Tinta", "Hue"));
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut r.hue_from)
                                .range(0.0..=360.0)
                                .suffix("°"),
                        )
                        .changed();
                    ui.label("–");
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut r.hue_to)
                                .range(0.0..=720.0)
                                .suffix("°"),
                        )
                        .changed();
                });
                ui.horizontal(|ui| {
                    ui.label(t("Luminosità", "Lightness"));
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut r.light_from)
                                .range(0.0..=1.0)
                                .speed(0.01),
                        )
                        .changed();
                    ui.label("–");
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut r.light_to)
                                .range(0.0..=1.0)
                                .speed(0.01),
                        )
                        .changed();
                });
                ui.horizontal(|ui| {
                    ui.label("→");
                    changed |= ui.color_edit_button_srgb(&mut r.color).changed();
                    let mut a = r.amount * 100.0;
                    if ui
                        .add(egui::Slider::new(&mut a, 0.0..=100.0).suffix("%").integer())
                        .changed()
                    {
                        r.amount = a / 100.0;
                        changed = true;
                    }
                    if crate::widgets::small_button(ui, "✕").clicked() {
                        remove = Some(k);
                    }
                });
            });
    }
    if let Some(k) = remove {
        app.settings.remap.ranges.remove(k);
        changed = true;
    }
    if ui
        .button(t("+ Regola per intervallo", "+ Range rule"))
        .on_hover_text(t(
            "Sostituisce tutti i colori della palette con tinta e luminosità nell'intervallo (es. tutti i blu). I colori impostati a mano hanno la precedenza.",
            "Replaces every palette colour whose hue and lightness fall in the range (e.g. all blues). Colours set by hand take precedence.",
        ))
        .clicked()
    {
        app.settings.remap.ranges.push(RangeRule::new([255, 0, 0]));
        changed = true;
    }
    changed
}
