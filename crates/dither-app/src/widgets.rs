//! Small widgets in the «Forgia» style.

use crate::theme::{self, Accent};
use eframe::egui::{self, Color32, CornerRadius, Response, RichText, Sense, Stroke, Ui, Vec2};

/// Solid accent button (the one primary action on screen).
pub fn primary(ui: &mut Ui, accent: Accent, text: &str) -> Response {
    ui.add(
        egui::Button::new(RichText::new(text).color(accent.on).family(theme::strong()))
            .fill(accent.base)
            .stroke(Stroke::NONE)
            .corner_radius(8)
            .min_size(Vec2::new(0.0, 34.0)),
    )
}

/// Bordered neutral button.
pub fn secondary(ui: &mut Ui, text: impl Into<egui::WidgetText>) -> Response {
    ui.add(
        egui::Button::new(text)
            .corner_radius(7)
            .min_size(Vec2::new(0.0, 30.0)),
    )
}

/// Dashed "add something" button spanning the width.
pub fn dashed(ui: &mut Ui, text: &str) -> Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 32.0), Sense::click());
    let col = if resp.hovered() {
        theme::TEXT
    } else {
        theme::TEXT_2
    };
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(rect, 8.0, theme::CONTROL);
    }
    dashed_rect(p, rect.shrink(0.5), Color32::from_rgb(0x34, 0x34, 0x3E));
    p.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        egui::FontId::proportional(12.0),
        col,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn dashed_rect(p: &egui::Painter, r: egui::Rect, col: Color32) {
    let s = Stroke::new(1.0, col);
    let pts = [
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
        r.left_top(),
    ];
    for w in pts.windows(2) {
        p.extend(egui::Shape::dashed_line(&[w[0], w[1]], s, 4.0, 3.0));
    }
}

/// Segmented control. Returns true if the value changed.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    let mut changed = false;
    egui::Frame::new()
        .fill(theme::APP_BG)
        .stroke(Stroke::new(1.0, theme::BORDER))
        .corner_radius(9)
        .inner_margin(egui::Margin::same(3))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            // Inside right-to-left parents, add the options backwards so they still read
            // left to right.
            let rtl = ui.layout().main_dir() == egui::Direction::RightToLeft;
            let ordered: Vec<&(T, &str)> = if rtl {
                options.iter().rev().collect()
            } else {
                options.iter().collect()
            };
            ui.horizontal(|ui| {
                for (v, label) in ordered {
                    let on = *value == *v;
                    let text = RichText::new(*label).size(12.0).color(if on {
                        theme::TEXT
                    } else {
                        theme::TEXT_MUTED
                    });
                    let b = egui::Button::new(text)
                        .fill(if on {
                            theme::ACTIVE
                        } else {
                            Color32::TRANSPARENT
                        })
                        .stroke(Stroke::NONE)
                        .corner_radius(6)
                        .min_size(Vec2::new(0.0, 24.0));
                    if ui.add(b).clicked() && !on {
                        *value = *v;
                        changed = true;
                    }
                }
            });
        });
    changed
}

/// iOS-style switch.
pub fn toggle(ui: &mut Ui, accent: Accent, on: &mut bool) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(32.0, 18.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.12);
    let track = lerp_color(Color32::from_rgb(0x3A, 0x3A, 0x44), accent.base, t);
    let p = ui.painter();
    p.rect_filled(rect, 9.0, track);
    let x = egui::lerp(rect.left() + 9.0..=rect.right() - 9.0, t);
    p.circle_filled(
        egui::pos2(x, rect.center().y),
        7.0,
        Color32::from_rgb(0xF4, 0xF2, 0xF8),
    );
    resp
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// A selectable card: accent border and tint when selected.
pub fn card(
    ui: &mut Ui,
    accent: Accent,
    selected: bool,
    size: Vec2,
    add: impl FnOnce(&mut Ui, Color32),
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let (bg, bd, fg) = if selected {
        (accent.soft, accent.base, accent.text)
    } else if resp.hovered() {
        (
            theme::HOVER,
            Color32::from_rgb(0x3A, 0x3A, 0x44),
            theme::TEXT,
        )
    } else {
        (
            theme::CONTROL,
            Color32::from_rgb(0x2A, 0x2A, 0x33),
            theme::TEXT_2,
        )
    };
    ui.painter().rect(
        rect,
        7.0,
        bg,
        Stroke::new(1.0, bd),
        egui::StrokeKind::Inside,
    );
    let mut child =
        ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(10.0, 0.0))));
    add(&mut child, fg);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Label + value on one line, full-width slider below. Double-click the slider to
/// reset it to `default`. Returns true if the value changed.
pub fn slider_f32(
    ui: &mut Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    default: f32,
    fmt: impl Fn(f32) -> String,
) -> bool {
    value_line(ui, label, &fmt(*value));
    let r = full_slider(ui, egui::Slider::new(&mut *value, range));
    reset_on_double_click(&r, value, default) || r.changed()
}

pub fn slider_u32(
    ui: &mut Ui,
    label: &str,
    value: &mut u32,
    range: std::ops::RangeInclusive<u32>,
    default: u32,
    fmt: impl Fn(u32) -> String,
) -> bool {
    value_line(ui, label, &fmt(*value));
    let r = full_slider(ui, egui::Slider::new(&mut *value, range));
    reset_on_double_click(&r, value, default) || r.changed()
}

/// Puts `value` back to `default` when the widget behind `r` was double-clicked.
/// Returns true if the value was reset.
///
/// `egui::Slider` only senses drags, so `Response::double_clicked` never fires on it:
/// look at the pointer instead.
pub fn reset_on_double_click<T: PartialEq + Copy>(r: &Response, value: &mut T, default: T) -> bool {
    let double = r.contains_pointer()
        && r.ctx.input(|i| {
            i.pointer
                .button_double_clicked(egui::PointerButton::Primary)
        });
    if double && *value != default {
        *value = default;
        r.ctx.request_repaint();
        return true;
    }
    false
}

/// Hover hint shown on every slider that resets on double-click.
pub fn reset_hint(r: Response) -> Response {
    r.on_hover_text(crate::i18n::t(
        "Doppio clic per ripristinare",
        "Double-click to reset",
    ))
}

fn value_line(ui: &mut Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).color(theme::TEXT_2));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(value).monospace().color(theme::TEXT_2));
        });
    });
}

fn full_slider(ui: &mut Ui, slider: egui::Slider) -> Response {
    ui.spacing_mut().slider_width = ui.available_width();
    let r = reset_hint(ui.add(slider.show_value(false)));
    ui.add_space(4.0);
    r
}

/// Collapsible inspector section with a bold title and a muted summary on the right.
pub fn section(
    ui: &mut Ui,
    id: &str,
    title: &str,
    summary: &str,
    default_open: bool,
    body: impl FnOnce(&mut Ui),
) {
    let id = ui.make_persistent_id(id);
    let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(
        ui.ctx(),
        id,
        default_open,
    );
    let open = state.is_open();
    let header = egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(16, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let chev = if open { "▼" } else { "▶" };
                ui.label(RichText::new(chev).size(9.0).color(theme::TEXT_FAINT));
                ui.label(
                    RichText::new(title)
                        .family(theme::strong())
                        .color(theme::TEXT),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(summary).size(12.0).color(theme::TEXT_MUTED));
                });
            });
        });
    let resp = ui.interact(header.response.rect, id.with("hdr"), Sense::click());
    if resp.clicked() {
        state.toggle(ui);
    }
    state.store(ui.ctx());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if open {
        egui::Frame::new()
            .inner_margin(egui::Margin {
                left: 16,
                right: 16,
                top: 0,
                bottom: 14,
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                body(ui);
            });
    }
    separator(ui);
}

pub fn separator(ui: &mut Ui) {
    let r = ui.available_rect_before_wrap();
    let y = ui.cursor().top();
    ui.painter()
        .hline(r.x_range(), y, Stroke::new(1.0, theme::BORDER));
    ui.add_space(1.0);
}

/// Uppercase small header used inside lists.
pub fn overline(ui: &mut Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(
        RichText::new(text.to_uppercase())
            .size(11.0)
            .color(theme::TEXT_MUTED)
            .extra_letter_spacing(0.6),
    );
}

/// Floating translucent panel used over the canvas.
pub fn floating() -> egui::Frame {
    egui::Frame::new()
        .fill(Color32::from_rgba_unmultiplied(20, 20, 24, 240))
        .stroke(Stroke::new(1.0, Color32::from_rgb(0x2A, 0x2A, 0x33)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(8, 5))
}

/// A row of colour swatches.
pub fn swatches(ui: &mut Ui, colors: &[dither_core::Rgb], size: f32) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for c in colors {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
            ui.painter()
                .rect_filled(rect, 2.0, Color32::from_rgb(c.0, c.1, c.2));
        }
    });
}

/// The pixel-squares logo mark.
pub fn logo(ui: &mut Ui, accent: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
    let p = ui.painter();
    let o = rect.min;
    for (x, y, w) in [
        (0.0, 0.0, 10.0),
        (12.0, 12.0, 10.0),
        (12.0, 0.0, 4.0),
        (18.0, 6.0, 4.0),
        (0.0, 12.0, 4.0),
        (6.0, 18.0, 4.0),
    ] {
        p.rect_filled(
            egui::Rect::from_min_size(o + Vec2::new(x, y), Vec2::splat(w)),
            0.0,
            accent,
        );
    }
}

/// Tone curve editor: drag points, click on empty space to add one, right-click a
/// point to remove it, double-click to reset. Returns true if the curve changed.
pub fn curve_editor(ui: &mut Ui, accent: Accent, curve: &mut Vec<[f32; 2]>) -> bool {
    let side = ui.available_width().min(220.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(side), Sense::click_and_drag());
    let p = ui.painter_at(rect.expand(4.0));
    p.rect_filled(rect, 6.0, theme::CONTROL);
    for i in 1..4 {
        let t = i as f32 / 4.0;
        let x = rect.left() + rect.width() * t;
        let y = rect.top() + rect.height() * t;
        p.vline(x, rect.y_range(), Stroke::new(1.0, theme::BORDER));
        p.hline(rect.x_range(), y, Stroke::new(1.0, theme::BORDER));
    }
    let to_screen = |v: [f32; 2]| {
        egui::pos2(
            rect.left() + v[0] * rect.width(),
            rect.bottom() - v[1] * rect.height(),
        )
    };
    let from_screen = |q: egui::Pos2| {
        [
            ((q.x - rect.left()) / rect.width()).clamp(0.0, 1.0),
            ((rect.bottom() - q.y) / rect.height()).clamp(0.0, 1.0),
        ]
    };
    let mut changed = false;
    let drag_id = ui.make_persistent_id("curve-drag");
    let mut dragging: Option<usize> = ui.data(|d| d.get_temp(drag_id)).flatten();
    let hit = |curve: &[[f32; 2]], q: egui::Pos2| {
        curve.iter().position(|&v| to_screen(v).distance(q) < 10.0)
    };
    if resp.double_clicked() {
        curve.clear();
        dragging = None;
        changed = true;
    } else if let Some(q) = resp.interact_pointer_pos() {
        if resp.drag_started() || resp.clicked() {
            let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(q);
            dragging = hit(curve, origin);
            if dragging.is_none() {
                curve.push(from_screen(origin));
                dragging = Some(curve.len() - 1);
                changed = true;
            }
        }
        if resp.dragged() {
            if let Some(i) = dragging.filter(|&i| i < curve.len()) {
                curve[i] = from_screen(q);
                changed = true;
            }
        }
    }
    if resp.secondary_clicked() {
        if let Some(i) = resp.interact_pointer_pos().and_then(|q| hit(curve, q)) {
            curve.remove(i);
            changed = true;
        }
    }
    if resp.drag_stopped() || resp.clicked() {
        dragging = None;
        // Keep points sorted so indices match the drawing order.
        curve.sort_by(|a, b| a[0].total_cmp(&b[0]));
    }
    ui.data_mut(|d| d.insert_temp(drag_id, dragging));

    let c = dither_core::adjust::Curve::new(curve);
    let pts: Vec<egui::Pos2> = (0..=64)
        .map(|i| {
            let x = i as f32 / 64.0;
            to_screen([x, c.eval(x)])
        })
        .collect();
    p.add(egui::Shape::line(pts, Stroke::new(2.0, accent.base)));
    for &v in curve.iter() {
        p.circle(
            to_screen(v),
            4.5,
            theme::PANEL,
            Stroke::new(1.5, accent.base),
        );
    }
    resp.on_hover_text(
        crate::i18n::t("Clic per aggiungere un punto, trascina per spostarlo, clic destro per toglierlo, doppio clic per ripristinare", "Click to add a point, drag to move it, right-click to remove it, double-click to reset"),
    );
    ui.add_space(4.0);
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(ctx: &egui::Context, t: f64, events: Vec<egui::Event>, value: &mut f32) -> bool {
        let input = egui::RawInput {
            time: Some(t),
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(400.0, 300.0),
            )),
            events,
            ..Default::default()
        };
        let mut changed = false;
        let mut out = ctx.run_ui(input, |ui| {
            changed = slider_f32(ui, "x", value, 0.0..=10.0, 3.0, |v| v.to_string());
        });
        out.textures_delta.clear();
        changed
    }

    fn press(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        }
    }

    #[test]
    fn double_click_resets_slider() {
        let ctx = egui::Context::default();
        let mut v = 8.0;
        frame(&ctx, 0.0, vec![], &mut v);
        // The slider sits under the label line, near the top left; aim inside it.
        let pos = egui::pos2(60.0, 30.0);
        frame(&ctx, 0.1, vec![egui::Event::PointerMoved(pos)], &mut v);
        frame(&ctx, 0.2, vec![press(pos, true)], &mut v);
        frame(&ctx, 0.25, vec![press(pos, false)], &mut v);
        assert_ne!(v, 8.0, "a single click moves the handle");
        frame(&ctx, 0.3, vec![press(pos, true)], &mut v);
        let changed = frame(&ctx, 0.35, vec![press(pos, false)], &mut v);
        assert!(changed);
        assert_eq!(v, 3.0);
    }
}
