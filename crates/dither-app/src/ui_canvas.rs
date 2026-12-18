//! The central canvas: dotted backdrop, image with split/original/result compare,
//! floating controls for compare mode, render status and zoom / preview quality.

use crate::i18n::t;
use crate::theme;
use crate::widgets;
use crate::{App, Compare, PreviewQuality};
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};

pub fn canvas(app: &mut App, ui: &mut egui::Ui) {
    let frame = egui::Frame::new().fill(theme::CANVAS);
    egui::CentralPanel::default().frame(frame).show(ui, |ui| {
        let area = ui.max_rect();
        draw_dots(ui.painter(), area);
        let ctx = ui.ctx().clone();

        let Some(src) = &app.source else {
            empty_state(app, ui, area, &ctx);
            return;
        };
        let full = Vec2::new(src.full.width() as f32, src.full.height() as f32);
        let narrow = app.form == crate::ui_layout::Form::Narrow;
        let margin = if narrow { 12.0 } else { 48.0 };
        let bars = if narrow { 110.0 } else { 40.0 };
        app.fit_zoom = ((area.width() - margin * 2.0) / full.x)
            .min((area.height() - margin * 2.0 - bars) / full.y)
            .clamp(0.02, 32.0);

        // Ctrl + scroll zooms.
        let zd = ui.input(|i| i.zoom_delta());
        if zd != 1.0 && ui.rect_contains_pointer(area) {
            app.zoom = Some((app.zoom.unwrap_or(app.fit_zoom) * zd).clamp(0.02, 32.0));
        }
        let z = app.zoom.unwrap_or(app.fit_zoom);
        let size = full * z;

        let compare =
            if ui.input(|i| i.key_down(egui::Key::Space)) && !ctx.egui_wants_keyboard_input() {
                Compare::Original
            } else {
                app.compare
            };

        // Image (scrollable when larger than the view).
        let mut img_rect = Rect::NOTHING;
        egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
            // Middle button drag, or two fingers, pan the image.
            if ui.input(|i| i.pointer.middle_down()) && ui.rect_contains_pointer(area) {
                ui.scroll_with_delta(ui.input(|i| i.pointer.delta()));
                ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
            }
            if let Some(touch) = ui.input(|i| i.multi_touch()) {
                ui.scroll_with_delta(touch.translation_delta);
            }
            let avail = ui.available_size();
            let pad = Vec2::new(
                ((avail.x - size.x) / 2.0).max(margin),
                ((avail.y - size.y) / 2.0).max(margin),
            );
            let (outer, _) = ui.allocate_exact_size(size + pad * 2.0, Sense::hover());
            img_rect = Rect::from_min_size(outer.min + pad, size);
            let p = ui.painter();
            // Soft shadow.
            p.rect_filled(
                img_rect.translate(Vec2::new(0.0, 12.0)).expand(8.0),
                12.0,
                Color32::from_black_alpha(60),
            );
            let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            let orig = app.tex_original.as_ref().map(|t| t.id());
            let res = app.tex_result.as_ref().map(|t| t.id()).or(orig);
            match (compare, orig, res) {
                (Compare::Original, Some(o), _) => {
                    p.image(o, img_rect, uv, Color32::WHITE);
                }
                (Compare::Result, _, Some(r)) => {
                    p.image(r, img_rect, uv, Color32::WHITE);
                }
                (Compare::Split, Some(o), Some(r)) => {
                    let sx = img_rect.left() + img_rect.width() * app.split;
                    let left = Rect::from_min_max(img_rect.min, Pos2::new(sx, img_rect.bottom()));
                    let right = Rect::from_min_max(Pos2::new(sx, img_rect.top()), img_rect.max);
                    p.image(
                        o,
                        left,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(app.split, 1.0)),
                        Color32::WHITE,
                    );
                    p.image(
                        r,
                        right,
                        Rect::from_min_max(Pos2::new(app.split, 0.0), Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
                _ => {}
            }
        });

        // Split divider and labels (drawn over the scroll area, clipped to it).
        if compare == Compare::Split && img_rect.is_positive() {
            let p = ui.painter().with_clip_rect(area);
            let sx = img_rect.left() + img_rect.width() * app.split;
            let line = Color32::from_rgb(0xFC, 0xEE, 0xC8);
            let handle_rect =
                Rect::from_center_size(Pos2::new(sx, img_rect.center().y), Vec2::new(30.0, 30.0));
            let line_hit = Rect::from_min_max(
                Pos2::new(sx - 6.0, img_rect.top()),
                Pos2::new(sx + 6.0, img_rect.bottom()),
            );
            let r = ui.interact(
                line_hit.union(handle_rect),
                ui.scope_id().with("split"),
                Sense::drag(),
            );
            if r.dragged() {
                if let Some(pos) = r.interact_pointer_pos() {
                    app.split = ((pos.x - img_rect.left()) / img_rect.width()).clamp(0.0, 1.0);
                }
            }
            if r.hovered() || r.dragged() {
                ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            p.vline(sx, img_rect.y_range(), Stroke::new(2.0, line));
            p.circle_filled(handle_rect.center(), 15.0, line);
            p.text(
                handle_rect.center(),
                egui::Align2::CENTER_CENTER,
                "‹ ›",
                egui::FontId::proportional(13.0),
                Color32::from_rgb(0x16, 0x10, 0x1E),
            );
            for (text, pos, align) in [
                (
                    t("Originale", "Original"),
                    img_rect.left_bottom() + Vec2::new(10.0, -10.0),
                    egui::Align2::LEFT_BOTTOM,
                ),
                (
                    t("Risultato", "Result"),
                    img_rect.right_bottom() + Vec2::new(-10.0, -10.0),
                    egui::Align2::RIGHT_BOTTOM,
                ),
            ] {
                let galley =
                    p.layout_no_wrap(text.into(), egui::FontId::proportional(11.0), theme::TEXT);
                let r = align
                    .anchor_size(pos, galley.size())
                    .expand2(Vec2::new(8.0, 3.0));
                if area.contains_rect(r) {
                    p.rect_filled(r, 5.0, Color32::from_rgba_unmultiplied(15, 15, 18, 205));
                    p.galley(r.min + Vec2::new(8.0, 3.0), galley, theme::TEXT);
                }
            }
        }

        overlays(app, ui, area);
    });
}

fn draw_dots(p: &egui::Painter, area: Rect) {
    let step = 16.0;
    let mut y = (area.top() / step).ceil() * step;
    while y < area.bottom() {
        let mut x = (area.left() / step).ceil() * step;
        while x < area.right() {
            p.circle_filled(Pos2::new(x, y), 0.8, theme::DOT);
            x += step;
        }
        y += step;
    }
}

fn empty_state(app: &mut App, ui: &mut egui::Ui, area: Rect, ctx: &egui::Context) {
    let card = Rect::from_center_size(area.center(), Vec2::new(420.0, 210.0));
    let hovering_file = ctx.input(|i| !i.raw.hovered_files.is_empty());
    let p = ui.painter();
    p.rect(
        card,
        14.0,
        theme::PANEL,
        Stroke::new(
            1.0,
            if hovering_file {
                app.accent.base
            } else {
                theme::BORDER
            },
        ),
        egui::StrokeKind::Inside,
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(card.shrink(28.0))
            .layout(egui::Layout::top_down(egui::Align::Center)),
    );
    child.add_space(8.0);
    child.label(
        RichText::new(t("Trascina qui un'immagine", "Drop an image here"))
            .family(theme::display())
            .size(20.0)
            .color(theme::TEXT),
    );
    child.label(
        RichText::new(t(
            "PNG o JPG. L'anteprima si aggiorna dal vivo mentre regoli.",
            "PNG or JPG. The preview updates live as you adjust.",
        ))
        .color(theme::TEXT_MUTED),
    );
    child.add_space(14.0);
    if widgets::primary(
        &mut child,
        app.accent,
        t("Apri un'immagine…", "Open an image…"),
    )
    .clicked()
    {
        app.open_image();
    }
    child.add_space(6.0);
    if widgets::secondary(&mut child, t("Nuova tela vuota", "New blank canvas"))
        .on_hover_text(t(
            "Tela nera 1920×1080, per lavorare con lo strumento Luce",
            "Black 1920×1080 canvas, for working with the Light tool",
        ))
        .clicked()
    {
        app.new_canvas(ctx, 1920, 1080, dither_core::Rgb(0, 0, 0));
        app.set_tool(crate::Tool::Light);
    }
    child.add_space(6.0);
    child.label(
        RichText::new(t("oppure Ctrl+O", "or Ctrl+O"))
            .small()
            .color(theme::TEXT_FAINT),
    );
}

fn overlays(app: &mut App, ui: &mut egui::Ui, area: Rect) {
    // Floating bars would sit on top of the dialogs.
    if app.show_dialog || app.show_settings || app.palette_editor.is_some() {
        return;
    }
    // Compare mode, top-left.
    egui::Area::new(ui.scope_id().with("cmp"))
        .fixed_pos(area.left_top() + Vec2::new(14.0, 14.0))
        .order(egui::Order::Foreground)
        .show(ui.ctx(), |ui| {
            widgets::segmented(
                ui,
                &mut app.compare,
                &[
                    (Compare::Split, t("Diviso", "Split")),
                    (Compare::Original, t("Originale", "Original")),
                    (Compare::Result, t("Risultato", "Result")),
                ],
            );
        });

    // Render status, top-right (just the dot and time on phones).
    let narrow = app.form == crate::ui_layout::Form::Narrow;
    let status_w = if narrow { 90.0 } else { 240.0 };
    egui::Area::new(ui.scope_id().with("status"))
        .fixed_pos(Pos2::new(area.right() - status_w - 14.0, area.top() + 14.0))
        .order(egui::Order::Foreground)
        .show(ui.ctx(), |ui| {
            ui.set_width(status_w);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                widgets::floating().show(ui, |ui| {
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        if app.busy() {
                            ui.add(egui::Spinner::new().size(10.0).color(app.accent.base));
                            if !narrow {
                                ui.label(
                                    RichText::new(t("Elaborazione…", "Processing…"))
                                        .size(12.0)
                                        .color(theme::TEXT_2),
                                );
                            }
                        } else {
                            let (r, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                            ui.painter().circle_filled(r.center(), 4.0, theme::OK);
                            if !narrow {
                                ui.label(
                                    RichText::new(t("Anteprima aggiornata ·", "Preview updated ·"))
                                        .size(12.0)
                                        .color(theme::TEXT_2),
                                );
                            }
                            ui.label(
                                RichText::new(format!("{} ms", app.last_millis))
                                    .monospace()
                                    .color(theme::TEXT_2),
                            );
                        }
                    });
                });
            });
        });

    // Zoom and preview quality, bottom-centre.
    // Phones keep only the zoom (quality is in the View menu).
    let bar_w = if narrow { 210.0 } else { 470.0 };
    egui::Area::new(ui.scope_id().with("zoom"))
        .fixed_pos(Pos2::new(
            area.center().x - bar_w / 2.0,
            area.bottom() - 54.0,
        ))
        .order(egui::Order::Foreground)
        .show(ui.ctx(), |ui| {
            widgets::floating().show(ui, |ui| {
                ui.horizontal(|ui| {
                    let z = app.zoom.unwrap_or(app.fit_zoom);
                    if ui
                        .add(flat("−"))
                        .on_hover_text(t("Riduci zoom", "Zoom out"))
                        .clicked()
                    {
                        app.zoom = Some((z / 1.25).max(0.02));
                    }
                    ui.add_sized(
                        [44.0, 22.0],
                        egui::Label::new(RichText::new(format!("{:.0}%", z * 100.0)).monospace()),
                    );
                    if ui
                        .add(flat("+"))
                        .on_hover_text(t("Aumenta zoom", "Zoom in"))
                        .clicked()
                    {
                        app.zoom = Some((z * 1.25).min(32.0));
                    }
                    let fit_on = app.zoom.is_none();
                    if ui
                        .add(
                            egui::Button::new(RichText::new(t("Adatta", "Fit")).size(12.0))
                                .fill(if fit_on { theme::ACTIVE } else { theme::HOVER })
                                .stroke(Stroke::NONE),
                        )
                        .clicked()
                    {
                        app.zoom = None;
                    }
                    if ui
                        .add(
                            egui::Button::new(RichText::new("1:1").size(12.0))
                                .fill(theme::HOVER)
                                .stroke(Stroke::NONE),
                        )
                        .clicked()
                    {
                        app.zoom = Some(1.0);
                    }
                    if narrow {
                        return;
                    }
                    ui.separator();
                    ui.label(
                        RichText::new(t("Qualità anteprima", "Preview quality"))
                            .size(12.0)
                            .color(theme::TEXT_MUTED),
                    );
                    let before = app.quality;
                    widgets::segmented(
                        ui,
                        &mut app.quality,
                        &[
                            (PreviewQuality::Low, t("Bassa", "Low")),
                            (PreviewQuality::Medium, t("Media", "Medium")),
                            (PreviewQuality::Full, t("Piena", "Full")),
                        ],
                    );
                    if app.quality != before {
                        app.rebuild_preview_source();
                        app.request();
                    }
                });
            });
        });
}

fn flat(t: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(t).size(16.0).color(theme::TEXT_2))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .min_size(Vec2::splat(26.0))
}
