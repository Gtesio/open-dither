//! The central canvas: dotted backdrop, image with split/original/result compare,
//! floating controls for compare mode, render status and zoom / preview quality.

use crate::i18n::t;
use crate::theme;
use crate::widgets;
use crate::{App, Compare, PreviewQuality};
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};

/// Fingers on the photo. One: pan (when zoomed in), hold for the original, tap to hide
/// or show the bars, double tap to zoom in there and back. Two: pinch and pan.
#[derive(Default)]
pub struct Touch {
    /// The original is showing because of a hold.
    holding: bool,
    /// This touch was a hold or a pinch: letting go is not a tap.
    spent: bool,
    /// When a tap ended, while it could still become a double tap.
    tapped: Option<f64>,
}

/// Short message over the photo: phones have no status bar.
#[derive(Default)]
pub struct Toast {
    text: String,
    until: f64,
}

pub fn canvas(app: &mut App, ui: &mut egui::Ui) {
    let frame = egui::Frame::new().fill(theme::CANVAS);
    egui::CentralPanel::default().frame(frame).show(ui, |ui| {
        let area = ui.max_rect();
        draw_dots(ui.painter(), area);
        let ctx = ui.ctx().clone();

        let Some(src) = &app.source else {
            empty_state(app, ui, area, &ctx);
            if app.form == crate::ui_layout::Form::Narrow {
                toast(app, ui, area);
            }
            return;
        };
        let full = Vec2::new(src.full.width() as f32, src.full.height() as f32);
        let narrow = app.form == crate::ui_layout::Form::Narrow;
        let margin = if narrow { 12.0 } else { 48.0 };
        let bars = if narrow { 0.0 } else { 40.0 };
        app.fit_zoom = ((area.width() - margin * 2.0) / full.x)
            .min((area.height() - margin * 2.0 - bars) / full.y)
            .clamp(0.02, 32.0);

        let tap = ui.interact(area, ui.scope_id().with("tap"), Sense::click());
        let hold = touch(app, ui, &tap, area);

        // Ctrl + scroll or a pinch zooms, keeping the point under it still; two fingers
        // also pan.
        let pinch = ui.input(|i| i.multi_touch());
        let zd = ui.input(|i| i.zoom_delta());
        let focus = pinch
            .map(|m| m.center_pos)
            .or(ui.input(|i| i.pointer.latest_pos()))
            .filter(|p| area.contains(*p));
        let mut offset = None;
        if let Some(f) = focus.filter(|_| zd != 1.0 || pinch.is_some()) {
            if pinch.is_some() || ui.rect_contains_pointer(area) {
                let pan = pinch.map_or(Vec2::ZERO, |m| m.translation_delta);
                let z = app.zoom.unwrap_or(app.fit_zoom);
                // Not much smaller than the view: it would only get lost.
                let min = if narrow { app.fit_zoom.min(1.0) } else { 0.02 };
                let new = (z * zd).clamp(min, 32.0);
                offset = zoom_to(app.img_rect, area, full * new, margin, f, pan);
                app.zoom = (new > min || !narrow).then_some(new);
            }
        }
        if let Some(f) = app.touch_zoom.take() {
            // Double tap: actual pixels (or 3× the fitted size), then back to fit.
            if app.zoom.is_some() {
                app.zoom = None;
            } else {
                let new = (app.fit_zoom * 3.0).max(1.0);
                offset = zoom_to(app.img_rect, area, full * new, margin, f, Vec2::ZERO);
                app.zoom = Some(new);
            }
        }
        let z = app.zoom.unwrap_or(app.fit_zoom);
        let size = full * z;

        let compare = if hold
            || ui.input(|i| i.key_down(egui::Key::Space)) && !ctx.egui_wants_keyboard_input()
        {
            Compare::Original
        } else {
            app.compare
        };

        // Image (scrollable when larger than the view).
        let mut img_rect = Rect::NOTHING;
        let mut scroll = egui::ScrollArea::both().auto_shrink(false);
        if narrow {
            scroll =
                scroll.scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
        }
        if pinch.is_some() {
            // The first finger also moves the pointer: don't pan twice.
            scroll = scroll.scroll_source(egui::scroll_area::ScrollSource::NONE);
        }
        if let Some(o) = offset {
            scroll = scroll.scroll_offset(o);
        }
        scroll.show(ui, |ui| {
            // Middle button drag pans the image.
            if ui.input(|i| i.pointer.middle_down()) && ui.rect_contains_pointer(area) {
                ui.scroll_with_delta(ui.input(|i| i.pointer.delta()));
                ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
            }
            let avail = ui.available_size();
            let pad = padding(avail, size, margin);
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
            // A checkerboard shows where removed colours left the result transparent.
            if app.settings.remap.fades() && !app.settings.bypass.remap {
                checkerboard(p, img_rect.intersect(area), img_rect.min);
            }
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

        app.img_rect = img_rect;

        // Split divider and labels (drawn over the scroll area, clipped to it).
        if compare == Compare::Split && img_rect.is_positive() {
            let p = ui.painter().with_clip_rect(area);
            let sx = img_rect.left() + img_rect.width() * app.split;
            let line = Color32::from_rgb(0xFC, 0xEE, 0xC8);
            let handle_rect =
                Rect::from_center_size(Pos2::new(sx, img_rect.center().y), Vec2::new(30.0, 30.0));
            let reach = if theme::touch() { 22.0 } else { 6.0 };
            let line_hit = Rect::from_x_y_ranges(sx - reach..=sx + reach, img_rect.y_range());
            let r = ui.interact(
                line_hit.union(handle_rect).intersect(area),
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
                // Skipped when the photo is too small for both.
                if area.contains_rect(r) && img_rect.width() > 170.0 {
                    p.rect_filled(r, 5.0, Color32::from_rgba_unmultiplied(15, 15, 18, 205));
                    p.galley(r.min + Vec2::new(8.0, 3.0), galley, theme::TEXT);
                }
            }
        }

        if hold {
            let g = ui.painter().layout_no_wrap(
                t("Originale", "Original").into(),
                egui::FontId::proportional(13.0),
                theme::TEXT,
            );
            let r = Rect::from_center_size(
                Pos2::new(area.center().x, area.top() + 28.0),
                g.size() + Vec2::new(24.0, 12.0),
            );
            let p = ui.painter();
            p.rect_filled(r, r.height() / 2.0, Color32::from_black_alpha(190));
            p.galley(r.center() - g.size() / 2.0, g, theme::TEXT);
        }
        if narrow {
            phone_overlays(app, ui, area);
        } else {
            overlays(app, ui, area);
        }
    });
}

/// Space around the image inside the scrolling canvas: at least `margin`, or what
/// centres it.
fn padding(area: Vec2, img: Vec2, margin: f32) -> Vec2 {
    ((area - img) / 2.0).max(Vec2::splat(margin))
}

/// Scroll offset that keeps the image point (of the image drawn at `old`) now under `focus` there, moved by `pan`,
/// once the image is drawn at `size`.
fn zoom_to(old: Rect, area: Rect, size: Vec2, margin: f32, focus: Pos2, pan: Vec2) -> Option<Vec2> {
    if !old.is_positive() {
        return None;
    }
    let at = (focus - old.min) / old.size();
    let min = focus + pan - at * size;
    Some((area.min + padding(area.size(), size, margin) - min).max(Vec2::ZERO))
}

/// One-finger gestures on the photo (see [`Touch`]). Returns true while it is held to
/// show the original.
fn touch(app: &mut App, ui: &egui::Ui, tap: &egui::Response, area: Rect) -> bool {
    const HOLD: f64 = 0.22;
    const DOUBLE: f64 = 0.3;
    if !theme::touch() {
        return false;
    }
    let ctx = ui.ctx();
    let now = ctx.input(|i| i.time);
    let (since, moved, pinch) = ctx.input(|i| {
        let p = &i.pointer;
        (
            p.press_start_time(),
            p.press_origin()
                .zip(p.latest_pos())
                .map_or(0.0, |(a, b)| a.distance(b)),
            i.multi_touch().is_some(),
        )
    });
    let touch = &mut app.touch;
    if tap.is_pointer_button_down_on() {
        if pinch {
            touch.spent = true;
            touch.holding = false;
        } else if !touch.spent && moved < 8.0 {
            let left = since.map_or(HOLD, |s| HOLD - (now - s));
            if left <= 0.0 {
                touch.holding = true;
                touch.spent = true;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
            }
        }
        return touch.holding;
    }
    let spent = std::mem::take(&mut touch.spent);
    touch.holding = false;
    if spent {
        touch.tapped = None;
    } else if tap.double_clicked() {
        touch.tapped = None;
        app.touch_zoom = tap.interact_pointer_pos().filter(|p| area.contains(*p));
    } else if tap.clicked() {
        touch.tapped = Some(now);
    }
    if let Some(at) = app.touch.tapped {
        if now - at >= DOUBLE {
            app.touch.tapped = None;
            if app.form == crate::ui_layout::Form::Narrow {
                app.immersive = !app.immersive;
                ctx.request_repaint();
            }
        } else {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(DOUBLE - (now - at)));
        }
    }
    false
}

/// Desktop with `DITHER_FORGE_TOUCH`: the mouse also sends touches, like a phone screen.
#[cfg(not(target_os = "android"))]
pub fn mouse_as_finger(ctx: &egui::Context, raw: &mut egui::RawInput) {
    let mut down = ctx.input(|i| i.pointer.primary_down());
    let mut out = Vec::with_capacity(raw.events.len());
    for e in raw.events.drain(..) {
        let touch = |phase, pos| egui::Event::Touch {
            device_id: egui::TouchDeviceId(0),
            id: egui::TouchId(0),
            phase,
            pos,
            force: None,
        };
        match e {
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                ..
            } => {
                down = pressed;
                if pressed {
                    out.push(egui::Event::PointerMoved(pos));
                    out.push(touch(egui::TouchPhase::Start, pos));
                    out.push(e);
                } else {
                    out.push(e);
                    out.push(touch(egui::TouchPhase::End, pos));
                    out.push(egui::Event::PointerGone);
                }
            }
            egui::Event::PointerMoved(pos) => {
                if down {
                    out.push(touch(egui::TouchPhase::Move, pos));
                    out.push(e);
                }
            }
            e => out.push(e),
        }
    }
    raw.events = out;
}

/// Over the photo on phones: only what matters right now (rendering, zoom, messages).
fn phone_overlays(app: &mut App, ui: &mut egui::Ui, area: Rect) {
    let p = ui.painter().with_clip_rect(area);
    if app.busy() {
        let r =
            Rect::from_center_size(area.right_top() + Vec2::new(-24.0, 24.0), Vec2::splat(20.0));
        p.circle_filled(r.center(), 15.0, Color32::from_black_alpha(150));
        egui::Spinner::new()
            .size(18.0)
            .color(app.accent.base)
            .paint_at(ui, r);
    }
    if let (Some(z), false) = (app.zoom, app.immersive) {
        // Zoomed in: how much, and a way back.
        let r = Rect::from_min_size(area.min + Vec2::splat(8.0), Vec2::new(116.0, 44.0));
        let resp = ui.interact(r, ui.scope_id().with("fit"), Sense::click());
        let pill = r.shrink2(Vec2::new(0.0, 6.0));
        let p = ui.painter();
        p.rect_filled(pill, 16.0, Color32::from_rgba_unmultiplied(20, 20, 24, 230));
        p.text(
            pill.center(),
            egui::Align2::CENTER_CENTER,
            format!("{:.0}%  ·  {}", z * 100.0, t("Adatta", "Fit")),
            egui::FontId::proportional(12.5),
            theme::TEXT,
        );
        if resp.clicked() {
            app.zoom = None;
        }
    }
    toast(app, ui, area);
}

/// Shows a new status message for a few seconds; with "Share" after an export.
fn toast(app: &mut App, ui: &mut egui::Ui, area: Rect) {
    let now = ui.input(|i| i.time);
    if app.toast.text != app.status {
        // Nothing to say when the app starts empty.
        let first = app.status == t("Pronto", "Ready");
        app.toast.text.clone_from(&app.status);
        if !first {
            let read = 2.0 + app.status.chars().count() as f64 * 0.04;
            app.toast.until =
                now + read.min(7.0) + if app.last_export.is_some() { 3.0 } else { 0.0 };
        }
    }
    if now >= app.toast.until {
        app.last_export = None;
        return;
    }
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_secs_f64(app.toast.until - now));
    let share = cfg!(target_os = "android") && app.last_export.is_some();
    let w = (area.width() - 24.0).min(420.0);
    egui::Area::new(ui.scope_id().with("toast"))
        .order(egui::Order::Middle)
        .pivot(egui::Align2::CENTER_BOTTOM)
        .fixed_pos(area.center_bottom() - Vec2::new(0.0, 12.0))
        .show(ui.ctx(), |ui| {
            widgets::floating().show(ui, |ui| {
                ui.set_max_width(w - 16.0);
                ui.horizontal(|ui| {
                    let text_w = ui.available_width() - if share { 110.0 } else { 0.0 };
                    ui.scope(|ui| {
                        ui.set_max_width(text_w);
                        ui.add(
                            egui::Label::new(
                                RichText::new(&app.toast.text).size(13.0).color(theme::TEXT),
                            )
                            .wrap(),
                        );
                    });
                    if share && widgets::secondary(ui, t("Condividi", "Share")).clicked() {
                        crate::ui_dialogs::share(app);
                    }
                });
            });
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
    if app.form == crate::ui_layout::Form::Narrow {
        phone_empty_state(app, ui, area, ctx);
        return;
    }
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

fn phone_empty_state(app: &mut App, ui: &mut egui::Ui, area: Rect, ctx: &egui::Context) {
    let w = (area.width() - 48.0).min(300.0);
    let h = 232.0f32.min(area.height());
    let mut ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(Rect::from_center_size(area.center(), Vec2::new(w, h)))
            .layout(egui::Layout::top_down(egui::Align::Center)),
    );
    let button = |ui: &mut egui::Ui, text: &str| {
        ui.add(
            egui::Button::new(RichText::new(text).size(14.0))
                .corner_radius(10)
                .min_size(Vec2::new(w, 48.0)),
        )
        .clicked()
    };
    ui.label(
        RichText::new(t("Inizia da una foto", "Start with a photo"))
            .family(theme::display())
            .size(20.0)
            .color(theme::TEXT),
    );
    ui.add_space(8.0);
    let open = egui::Button::new(
        RichText::new(t("Apri foto o video", "Open a photo or video"))
            .size(15.0)
            .family(theme::strong())
            .color(app.accent.on),
    )
    .fill(app.accent.base)
    .corner_radius(10)
    .min_size(Vec2::new(w, 52.0));
    if ui.add(open).clicked() {
        app.open_image();
    }
    if button(&mut ui, t("Apri un progetto", "Open a project")) {
        app.open_project_dialog();
    }
    if button(&mut ui, t("Nuova tela vuota", "New blank canvas")) {
        app.new_canvas(ctx, 1080, 1920, dither_core::Rgb(0, 0, 0));
        app.set_tool(crate::Tool::Light);
        app.sheet_tab = crate::ui_phone::SheetTab::Tool;
        app.sheet_open = true;
    }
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

    // Render status, top-right (just the dot and time when there is little room).
    let narrow = area.width() < if theme::touch() { 680.0 } else { 500.0 };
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
    // With little room, only the zoom (quality is in the View menu).
    egui::Area::new(ui.scope_id().with("zoom"))
        .pivot(egui::Align2::CENTER_BOTTOM)
        .fixed_pos(area.center_bottom() - Vec2::new(0.0, 14.0))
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
        .min_size(Vec2::splat(theme::hit(26.0)))
}

/// Grey squares of 8 points filling `rect`, aligned to `origin`.
fn checkerboard(p: &egui::Painter, rect: Rect, origin: Pos2) {
    if !rect.is_positive() {
        return;
    }
    let id = egui::Id::unique("checkerboard");
    let tex = p
        .ctx()
        .data(|d| d.get_temp::<egui::TextureHandle>(id))
        .unwrap_or_else(|| {
            let (a, b) = (Color32::from_gray(58), Color32::from_gray(84));
            let tex = p.ctx().load_texture(
                "checkerboard",
                egui::ColorImage::new([2, 2], vec![a, b, b, a]),
                egui::TextureOptions::NEAREST_REPEAT,
            );
            p.ctx().data_mut(|d| d.insert_temp(id, tex.clone()));
            tex
        });
    let uv = Rect::from_min_max(
        ((rect.min - origin) / 16.0).to_pos2(),
        ((rect.max - origin) / 16.0).to_pos2(),
    );
    p.image(tex.id(), rect, uv, Color32::WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_keeps_the_point_under_the_fingers() {
        let area = Rect::from_min_size(Pos2::new(0.0, 52.0), Vec2::new(360.0, 360.0));
        let old = Rect::from_center_size(area.center(), Vec2::new(300.0, 300.0));
        let (focus, size, margin) = (Pos2::new(230.0, 200.0), Vec2::splat(900.0), 12.0);
        let offset = zoom_to(old, area, size, margin, focus, Vec2::ZERO).unwrap();
        // Where the canvas then draws the image.
        let min = area.min + padding(area.size(), size, margin) - offset;
        let at = |img: Rect| (focus - img.min) / img.size();
        let (a, b) = (at(old), at(Rect::from_min_size(min, size)));
        assert!((a - b).length() < 1e-4, "{a:?} {b:?}");
    }
}
