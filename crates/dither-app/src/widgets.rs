//! Small widgets in the «Forgia» style.

use crate::i18n::t;
use crate::theme::{self, Accent};
use eframe::egui::{self, Color32, CornerRadius, Response, RichText, Sense, Stroke, Ui, Vec2};

/// Value formatters for sliders.
pub mod fmt {
    pub fn pct(v: f32) -> String {
        format!("{:.0}%", v * 100.0)
    }
    pub fn px(v: f32) -> String {
        format!("{v:.0} px")
    }
    pub fn px_u(v: u32) -> String {
        format!("{v} px")
    }
    pub fn deg(v: f32) -> String {
        format!("{v:.0}°")
    }
    pub fn num(v: f32) -> String {
        format!("{v:.2}")
    }
}

/// A label on the left and controls (added right to left) on the right.
pub fn row<R>(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).color(theme::TEXT_2));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add)
            .inner
    })
    .inner
}

pub fn check(ui: &mut Ui, label: &str, v: &mut bool) -> bool {
    row(ui, label, |ui| ui.checkbox(v, "").changed())
}

/// Random seed with a "New" button.
pub fn seed(ui: &mut Ui, seed: &mut u32) -> bool {
    row(ui, t("Seme casuale", "Random seed"), |ui| {
        let mut c = false;
        if small_button(ui, t("Nuovo", "New")).clicked() {
            *seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345) % 100_000;
            c = true;
        }
        c | ui.add(egui::DragValue::new(seed)).changed()
    })
}

/// Colour picker for a `#rrggbb` string (`fallback` when it doesn't parse).
pub fn hex_color(ui: &mut Ui, hex: &mut String, fallback: dither_core::Rgb) -> bool {
    let c = dither_core::Rgb::from_hex(hex).unwrap_or(fallback);
    let mut c32 = Color32::from_rgb(c.0, c.1, c.2);
    let changed = egui::color_picker::color_edit_button_srgba(
        ui,
        &mut c32,
        egui::color_picker::Alpha::Opaque,
    )
    .changed();
    if changed {
        *hex = dither_core::Rgb(c32.r(), c32.g(), c32.b()).to_hex();
    }
    changed
}

/// A colour stored as `#rrggbb`, empty meaning "from the palette".
pub fn color_or_palette(ui: &mut Ui, label: &str, hex: &mut String) {
    row(ui, label, |ui| {
        let mut auto = hex.is_empty();
        if !auto {
            hex_color(ui, hex, dither_core::Rgb(255, 255, 255));
        }
        if ui
            .checkbox(
                &mut auto,
                crate::i18n::t("dalla palette", "from the palette"),
            )
            .on_hover_text(t(
                "Usa il colore più chiaro / più scuro della palette",
                "Use the lightest / darkest palette colour",
            ))
            .changed()
        {
            *hex = if auto {
                String::new()
            } else {
                "#ffffff".into()
            };
        }
    });
}

/// A compact button; finger-sized on touch screens.
pub fn small_button(ui: &mut Ui, text: &str) -> Response {
    if theme::touch() {
        ui.add(egui::Button::new(text).min_size(Vec2::splat(theme::hit(0.0))))
    } else {
        ui.small_button(text)
    }
}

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

/// Rounded filter button.
pub fn chip(ui: &mut Ui, accent: Accent, on: bool, label: &str) -> Response {
    let (h, r): (f32, u8) = if theme::touch() {
        (36.0, 18)
    } else {
        (26.0, 13)
    };
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = h.min(ui.spacing().interact_size.y);
        ui.add(
            egui::Button::new(RichText::new(label).size(12.5).color(if on {
                accent.text
            } else {
                theme::TEXT_2
            }))
            .fill(if on { accent.soft } else { theme::CONTROL })
            .stroke(Stroke::new(
                1.0,
                if on {
                    accent.base
                } else {
                    theme::BORDER_STRONG
                },
            ))
            .corner_radius(r)
            .min_size(Vec2::new(0.0, h)),
        )
    })
    .inner
}

/// A row that scrolls sideways under the finger; dragged up or down, it scrolls the
/// panel it is in.
pub fn strip(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui)) {
    let out = egui::ScrollArea::horizontal()
        .id_salt(id)
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .auto_shrink([false, true])
        .show(ui, |ui| ui.horizontal(add));
    let (origin, delta, released) = ui.input(|i| {
        let p = &i.pointer;
        (p.press_origin(), p.delta(), p.any_released())
    });
    let vertical_id = ui.make_persistent_id((id, "vertical"));
    let mut vertical: bool = ui.data(|d| d.get_temp(vertical_id)).unwrap_or(false);
    if released {
        if vertical {
            fling(ui);
        }
        vertical = false;
    } else if origin.is_some_and(|o| out.inner_rect.contains(o) && ui.clip_rect().contains(o)) {
        let moved = ui.input(|i| i.pointer.latest_pos()).zip(origin);
        let m = moved.map_or(Vec2::ZERO, |(a, b)| a - b);
        vertical |= m.y.abs() > 8.0 && m.y.abs() > m.x.abs() * 1.5;
        if vertical {
            ui.scroll_with_delta_animation(
                Vec2::new(0.0, delta.y),
                egui::style::ScrollAnimation::none(),
            );
        }
    }
    ui.data_mut(|d| d.insert_temp(vertical_id, vertical));
}

/// Dashed "add something" button spanning the width.
pub fn dashed(ui: &mut Ui, text: &str) -> Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, theme::hit(32.0)), Sense::click());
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
            if theme::touch() {
                ui.spacing_mut().interact_size.y = 38.0;
                ui.spacing_mut().button_padding.x = 10.0;
            }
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
    let (rect, mut resp) = if theme::touch() {
        // A bigger switch inside a finger-sized target.
        let (hit, resp) = ui.allocate_exact_size(Vec2::new(48.0, 44.0), Sense::click());
        let size = Vec2::new(44.0, 26.0);
        (egui::Rect::from_center_size(hit.center(), size), resp)
    } else {
        ui.allocate_exact_size(Vec2::new(32.0, 18.0), Sense::click())
    };
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.12);
    let track = lerp_color(Color32::from_rgb(0x3A, 0x3A, 0x44), accent.base, t);
    let p = ui.painter();
    let r = rect.height() / 2.0;
    p.rect_filled(rect, r, track);
    let x = egui::lerp(rect.left() + r..=rect.right() - r, t);
    p.circle_filled(
        egui::pos2(x, rect.center().y),
        r - 2.0,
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

/// One compact parameter row: name | slider | number you can type or drag | ↺.
/// The slider shows a tick at the default; double-click it (or press ↺, shown only
/// when the value differs) to go back. Hold Shift while dragging for fine steps.
/// Returns true if the value changed.
pub fn slider_f32(
    ui: &mut Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    default: f32,
    fmt: impl Fn(f32) -> String,
) -> bool {
    let mut v = *value as f64;
    let changed = param_row(
        ui,
        label,
        &mut v,
        *range.start() as f64,
        *range.end() as f64,
        default as f64,
        false,
        &|x| fmt(x as f32),
    );
    if changed {
        *value = v as f32;
    }
    changed
}

pub fn slider_u32(
    ui: &mut Ui,
    label: &str,
    value: &mut u32,
    range: std::ops::RangeInclusive<u32>,
    default: u32,
    fmt: impl Fn(u32) -> String,
) -> bool {
    let mut v = *value as f64;
    let changed = param_row(
        ui,
        label,
        &mut v,
        *range.start() as f64,
        *range.end() as f64,
        default as f64,
        true,
        &|x| fmt(x.round().max(0.0) as u32),
    );
    if changed {
        *value = v.round().max(0.0) as u32;
    }
    changed
}

/// Rail of the sliders: light enough to read as a control on the panels (3:1).
const RAIL: Color32 = Color32::from_rgb(0x4A, 0x4A, 0x57);

#[allow(clippy::too_many_arguments)]
fn param_row(
    ui: &mut Ui,
    label: &str,
    v: &mut f64,
    lo: f64,
    hi: f64,
    default: f64,
    integer: bool,
    fmt: &dyn Fn(f64) -> String,
) -> bool {
    if theme::touch() {
        return touch_param_row(ui, label, v, lo, hi, default, integer, fmt);
    }
    let before = *v;
    let w = ui.available_width();
    let h = 28.0;
    let gap = 8.0;
    let label_w = (w * 0.38).clamp(72.0, 136.0);
    let num_w = 60.0;
    let reset_w = 18.0;
    let slider_w = (w - label_w - num_w - reset_w - 3.0 * gap).max(40.0);
    let (row, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let mut x = row.left();
    let cell =
        |x: f32, cw: f32| egui::Rect::from_min_size(egui::pos2(x, row.top()), Vec2::new(cw, h));

    // Name, cut with an ellipsis when it doesn't fit (full name on hover).
    let lrect = cell(x, label_w);
    let mut lui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(lrect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    let lr = lui.add(
        egui::Label::new(RichText::new(label).color(theme::TEXT_2))
            .truncate()
            .sense(Sense::click()),
    );
    if lr.double_clicked() {
        *v = default;
    }
    x += label_w + gap;

    // Slider.
    let srect = cell(x, slider_w);
    let id = ui.auto_id_with(("param", label));
    let resp = ui.interact(srect, id, Sense::click_and_drag());
    let span = (hi - lo).max(f64::EPSILON);
    let rail = egui::Rect::from_center_size(srect.center(), Vec2::new(srect.width() - 14.0, 4.0));
    let to_x = |val: f64| rail.left() + ((val - lo) / span).clamp(0.0, 1.0) as f32 * rail.width();
    let shift = ui.input(|i| i.modifiers.shift);
    if resp.dragged() && shift {
        let dx = resp.drag_delta().x as f64;
        *v = (*v + dx / rail.width() as f64 * span * 0.1).clamp(lo, hi);
    } else if resp.is_pointer_button_down_on() || resp.clicked() {
        if let Some(p) = resp.interact_pointer_pos() {
            let t = ((p.x - rail.left()) / rail.width()).clamp(0.0, 1.0) as f64;
            *v = lo + t * span;
        }
    }
    if resp.has_focus() {
        let step = if integer { 1.0 } else { span / 100.0 };
        let (l, r) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::ArrowDown),
                i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::ArrowUp),
            )
        });
        if l {
            *v = (*v - step).clamp(lo, hi);
        }
        if r {
            *v = (*v + step).clamp(lo, hi);
        }
    }
    if resp.double_clicked() {
        *v = default;
    }
    wheel_adjust(ui, row, v, lo, hi, integer);
    if integer {
        *v = v.round();
    }
    let accent = ui.visuals().selection.stroke.color;
    let p = ui.painter();
    p.rect_filled(rail, 2.0, RAIL);
    let hx = to_x(*v);
    // Fill from the default to the value: a bipolar slider (-1..1, default 0) fills
    // outwards from its middle.
    let base_x = to_x(default.clamp(lo, hi));
    p.rect_filled(
        egui::Rect::from_min_max(
            egui::pos2(base_x.min(hx), rail.top()),
            egui::pos2(base_x.max(hx), rail.bottom()),
        ),
        2.0,
        accent,
    );
    if default > lo && default <= hi {
        let dx = to_x(default);
        p.vline(
            dx,
            egui::Rangef::new(rail.center().y - 6.0, rail.center().y + 6.0),
            Stroke::new(2.0, theme::TEXT_FAINT),
        );
    }
    let active = resp.hovered() || resp.dragged() || resp.has_focus();
    let handle = egui::pos2(hx, rail.center().y);
    p.circle_filled(
        handle,
        if active { 8.0 } else { 7.0 },
        Color32::from_rgb(0xF4, 0xF2, 0xF8),
    );
    if resp.has_focus() {
        p.circle_stroke(handle, 10.0, Stroke::new(1.5, accent));
    }
    resp.on_hover_cursor(egui::CursorIcon::ResizeHorizontal)
        .on_hover_text(t(
            "Doppio clic: valore predefinito · Maiusc: regolazione fine · frecce: un passo",
            "Double-click: default value · Shift: fine control · arrows: one step",
        ));
    x += slider_w + gap;

    // Number: type a value, or drag on it.
    let nrect = cell(x, num_w).shrink2(Vec2::new(0.0, 3.0));
    let mut nui = ui.new_child(egui::UiBuilder::new().max_rect(nrect));
    let speed = if integer {
        (span / 200.0).max(0.05)
    } else {
        span / 300.0
    };
    let dv = egui::DragValue::new(v)
        .range(lo..=hi)
        .speed(speed)
        .custom_formatter(|n, _| fmt(n))
        .custom_parser(|s| parse_shown(s, lo, hi, fmt));
    nui.add_sized(nrect.size(), dv).on_hover_text(t(
        "Clic per scrivere un valore, trascina per regolarlo",
        "Click to type a value, drag to adjust it",
    ));
    if integer {
        *v = v.round();
    }
    x += num_w + gap;

    // Reset, only when there is something to reset.
    if (*v - default).abs() > 1e-6 {
        let rrect = cell(x, reset_w);
        let rr = ui.interact(rrect, id.with("reset"), Sense::click());
        ui.painter().text(
            rrect.center(),
            egui::Align2::CENTER_CENTER,
            "↺",
            egui::FontId::proportional(14.0),
            if rr.hovered() { theme::TEXT } else { accent },
        );
        if rr
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(crate::trf!("Ripristina ({})", "Reset ({})", fmt(default)))
            .clicked()
        {
            *v = default;
        }
    }
    ui.add_space(2.0);
    let changed = *v != before;
    if changed {
        ui.ctx().request_repaint();
    }
    changed
}

/// What a finger that went down on a slider is doing.
#[derive(Clone, Copy)]
enum Finger {
    /// Moving the value; the unrounded, unsnapped position.
    Slide(f64),
    /// Scrolling the panel: the slider only happened to be under the finger.
    Scroll,
}

/// The parameter row for fingers: name and number above, a full-width slider below.
/// The value follows the finger from where it is (no jump to the touched point), a tap
/// beside the handle moves one step, a double tap on the handle resets. A vertical drag
/// scrolls the panel instead of changing the value.
#[allow(clippy::too_many_arguments)]
fn touch_param_row(
    ui: &mut Ui,
    label: &str,
    v: &mut f64,
    lo: f64,
    hi: f64,
    default: f64,
    integer: bool,
    fmt: &dyn Fn(f64) -> String,
) -> bool {
    const TOP: f32 = 30.0;
    const HEIGHT: f32 = 62.0;
    const NUM_W: f32 = 76.0;
    let before = *v;
    let span = (hi - lo).max(f64::EPSILON);
    let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), HEIGHT), Sense::hover());
    let id = ui.auto_id_with(("param", label));
    let resp = ui.interact(row, id, Sense::click_and_drag());
    let rail = egui::Rect::from_center_size(
        egui::pos2(row.center().x, row.top() + TOP + (HEIGHT - TOP) / 2.0),
        Vec2::new(row.width() - 22.0, 6.0),
    );
    let to_x = |val: f64| rail.left() + ((val - lo) / span).clamp(0.0, 1.0) as f32 * rail.width();

    let finger_id = id.with("finger");
    let mut finger: Option<Finger> = ui.data(|d| d.get_temp(finger_id));
    if resp.dragged() {
        let moved = ui.input(|i| {
            let p = &i.pointer;
            p.latest_pos().zip(p.press_origin()).map(|(a, b)| a - b)
        });
        match finger {
            None => {
                let m = moved.unwrap_or_default();
                if m.length() > 6.0 {
                    finger = Some(if m.x.abs() >= m.y.abs() {
                        Finger::Slide(*v)
                    } else {
                        Finger::Scroll
                    });
                }
            }
            Some(Finger::Slide(raw)) => {
                let dx = resp.drag_delta().x as f64 / rail.width() as f64;
                let raw = (raw + dx * span).clamp(lo, hi);
                // The default is slightly sticky, so it is easy to come back to.
                let snap = !integer && (raw - default).abs() < span * 0.012;
                *v = if snap { default } else { raw };
                finger = Some(Finger::Slide(raw));
            }
            Some(Finger::Scroll) => pass_scroll(ui, &resp),
        }
    } else {
        if resp.drag_stopped() && matches!(finger, Some(Finger::Scroll)) {
            fling(ui);
        }
        finger = None;
        if let Some(p) = resp.interact_pointer_pos().filter(|_| resp.clicked()) {
            let from_handle = p.x - to_x(*v);
            let step = if integer { 1.0 } else { span / 100.0 };
            if p.y < rail.top() - 14.0 {
                // The name: nothing to do.
            } else if from_handle.abs() > 22.0 {
                *v = (*v + step * from_handle.signum() as f64).clamp(lo, hi);
            } else if resp.double_clicked() {
                *v = default;
            }
        }
    }
    ui.data_mut(|d| match finger {
        Some(f) => {
            d.insert_temp(finger_id, f);
        }
        None => d.remove::<Finger>(finger_id),
    });
    let sliding = matches!(finger, Some(Finger::Slide(_)));
    wheel_adjust(ui, row, v, lo, hi, integer);
    if integer {
        *v = v.round();
    }

    // Number at the right: tap to type. Reset next to it, when there is something to undo.
    let accent = ui.visuals().selection.stroke.color;
    let nrect = egui::Rect::from_min_size(
        egui::pos2(row.right() - NUM_W, row.top()),
        Vec2::new(NUM_W, TOP),
    );
    touch_number(ui, id.with("num"), nrect, v, lo, hi, fmt, sliding);
    let mut name_right = nrect.left() - 8.0;
    if (*v - default).abs() > 1e-6 {
        let r = egui::Rect::from_min_size(
            egui::pos2(nrect.left() - 44.0, row.top()),
            Vec2::new(44.0, TOP),
        );
        name_right = r.left();
        let rr = ui.interact(r, id.with("reset"), Sense::click());
        ui.painter().text(
            r.center(),
            egui::Align2::CENTER_CENTER,
            "↺",
            egui::FontId::proportional(18.0),
            theme::TEXT_MUTED,
        );
        if rr.clicked() {
            *v = default;
        }
    }
    let name = egui::Rect::from_min_max(row.min, egui::pos2(name_right, row.top() + TOP));
    ui.new_child(
        egui::UiBuilder::new()
            .max_rect(name)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    )
    .add(egui::Label::new(RichText::new(label).color(theme::TEXT_2)).truncate());

    let p = ui.painter();
    p.rect_filled(rail, 3.0, RAIL);
    let (hx, base_x) = (to_x(*v), to_x(default));
    p.rect_filled(
        egui::Rect::from_x_y_ranges(base_x.min(hx)..=base_x.max(hx), rail.y_range()),
        3.0,
        accent,
    );
    if default > lo && default < hi {
        p.vline(
            base_x,
            egui::Rangef::new(rail.center().y - 8.0, rail.center().y + 8.0),
            Stroke::new(2.0, theme::TEXT_FAINT),
        );
    }
    let handle = egui::pos2(hx, rail.center().y);
    p.circle_filled(
        handle,
        if sliding { 13.0 } else { 11.0 },
        Color32::from_rgb(0xF4, 0xF2, 0xF8),
    );
    let changed = *v != before;
    if changed {
        ui.ctx().request_repaint();
    }
    changed
}

/// The number of a touch parameter row: tap it to type a value.
#[allow(clippy::too_many_arguments)]
fn touch_number(
    ui: &mut Ui,
    id: egui::Id,
    rect: egui::Rect,
    v: &mut f64,
    lo: f64,
    hi: f64,
    fmt: &dyn Fn(f64) -> String,
    sliding: bool,
) {
    // Always made, editing or not: the ids of the rows below must not change when the
    // edit ends, or the next number tapped loses its focus.
    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    let editing: Option<String> = ui.data(|d| d.get_temp(id));
    if let Some(mut text) = editing {
        let field = egui::TextEdit::singleline(&mut text)
            .id(id.with("edit"))
            .align(egui::Align2::RIGHT_CENTER)
            .font(egui::TextStyle::Monospace);
        inner.spacing_mut().interact_size.y = 0.0;
        let r = inner.put(rect, field);
        if r.lost_focus() {
            if let Some(n) = parse_shown(&text, lo, hi, fmt) {
                *v = n.clamp(lo, hi);
            }
            ui.data_mut(|d| d.remove::<String>(id));
        } else {
            ui.data_mut(|d| d.insert_temp(id, text));
        }
        return;
    }
    // A bit taller than it looks: the slider below gives up its empty top edge.
    let target = egui::Rect::from_min_max(rect.min, rect.max + Vec2::new(0.0, 10.0));
    let r = ui.interact(target, id.with("tap"), Sense::click());
    let p = ui.painter();
    let galley = p.layout_no_wrap(
        fmt(*v),
        egui::FontId::monospace(13.0),
        if sliding { theme::TEXT } else { theme::TEXT_2 },
    );
    let pill = egui::Rect::from_min_max(
        egui::pos2(rect.right() - galley.size().x - 16.0, rect.top() + 2.0),
        rect.max - Vec2::new(0.0, 2.0),
    );
    p.rect_filled(
        pill,
        6.0,
        if sliding {
            theme::ACTIVE
        } else {
            theme::CONTROL
        },
    );
    p.galley(pill.center() - galley.size() / 2.0, galley, theme::TEXT);
    if r.clicked() {
        ui.data_mut(|d| d.insert_temp(id, fmt(*v)));
        ui.memory_mut(|m| m.request_focus(id.with("edit")));
    }
}

/// Hand a widget's drag to the panel around it, as if the finger were on the background.
fn pass_scroll(ui: &Ui, r: &Response) {
    ui.scroll_with_delta_animation(r.drag_delta(), egui::style::ScrollAnimation::none());
}

/// Let the panel run on after [`pass_scroll`], by the speed the finger had.
fn fling(ui: &Ui) {
    let speed = ui.input(|i| i.pointer.velocity());
    if speed.length() > 80.0 {
        ui.scroll_with_delta_animation(speed * 0.22, egui::style::ScrollAnimation::duration(0.45));
    }
}

/// Whether a drag that picks `r` up starts now. With a mouse, at once; with a finger,
/// after a short hold (anything quicker scrolls the panel).
pub fn picked_up(ui: &Ui, r: &Response) -> bool {
    if !theme::touch() {
        return r.drag_started();
    }
    let id = r.id.with("picked-up");
    if r.drag_started() {
        let held = ui.input(|i| {
            i.pointer
                .press_start_time()
                .is_some_and(|start| i.time - start > 0.3)
        });
        ui.data_mut(|d| d.insert_temp(id, held));
        return held;
    }
    let scrolling = !ui.data(|d| d.get_temp(id)).unwrap_or(false);
    if r.dragged() && scrolling {
        pass_scroll(ui, r);
    } else if r.drag_stopped() && scrolling {
        fling(ui);
    }
    false
}

/// Mouse wheel over a parameter row changes the value; Shift = fine steps, Ctrl = big
/// steps. The wheel is consumed so the panel doesn't scroll at the same time.
fn wheel_adjust(ui: &mut Ui, row: egui::Rect, v: &mut f64, lo: f64, hi: f64, integer: bool) {
    if !ui.rect_contains_pointer(row) || !ui.is_enabled() {
        return;
    }
    let (d, shift, ctrl) = ui.input(|i| {
        let d: f32 = i
            .raw
            .events
            .iter()
            .map(|e| match e {
                egui::Event::MouseWheel { delta, .. } => delta.y + delta.x,
                _ => 0.0,
            })
            .sum();
        (d, i.modifiers.shift, i.modifiers.command)
    });
    if d == 0.0 {
        return;
    }
    let span = (hi - lo).max(f64::EPSILON);
    let base = if integer { 1.0 } else { span / 100.0 };
    let step = match (shift, ctrl) {
        (true, false) => {
            if integer {
                1.0
            } else {
                base / 10.0
            }
        }
        (false, true) => base * if integer { 5.0 } else { 10.0 },
        _ => base,
    };
    *v = (*v + d.signum() as f64 * step).clamp(lo, hi);
    ui.input_mut(|i| {
        i.smooth_scroll_delta = Vec2::ZERO;
    });
}

/// The first number in `s` ("75 %", "+0,25", "3×"), with a comma read as a point.
fn first_number(s: &str) -> Option<f64> {
    let b = s.as_bytes();
    let start = b.iter().position(|c| c.is_ascii_digit())?;
    let mut st = start;
    if st > 0 && matches!(b[st - 1], b'-' | b'+') {
        st -= 1;
    }
    let end = b[start..]
        .iter()
        .position(|c| !(c.is_ascii_digit() || *c == b'.' || *c == b','))
        .map_or(b.len(), |e| start + e);
    s[st..end].replace(',', ".").parse().ok()
}

/// Reads back a number typed in the units the row shows. The formats are linear
/// (percent, degrees, ×, px), so the shown values at both ends of the range give the
/// mapping back to the stored value.
fn parse_shown(s: &str, lo: f64, hi: f64, fmt: &dyn Fn(f64) -> String) -> Option<f64> {
    let n = first_number(s)?;
    match (first_number(&fmt(lo)), first_number(&fmt(hi))) {
        (Some(a), Some(b)) if (b - a).abs() > 1e-9 => Some(lo + (n - a) / (b - a) * (hi - lo)),
        _ => Some(n),
    }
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
    r.on_hover_text(t("Doppio clic per ripristinare", "Double-click to reset"))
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
    section_ex(ui, id, title, summary, false, default_open, body);
}

/// Like [`section`]; with `modified` the summary is in the accent colour and a ↺ in
/// the header resets the section. Returns true when ↺ was pressed.
pub fn section_ex(
    ui: &mut Ui,
    id: &str,
    title: &str,
    summary: &str,
    modified: bool,
    default_open: bool,
    body: impl FnOnce(&mut Ui),
) -> bool {
    let focused = ui
        .ctx()
        .data(|d| d.get_temp::<String>(focus_key()))
        .is_some_and(|f| f == id);
    let flat = ui
        .ctx()
        .data(|d| d.get_temp::<&'static str>(flat_key()))
        .is_some_and(|f| f == id);
    let id = ui.make_persistent_id(id);
    let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(
        ui.ctx(),
        id,
        default_open,
    );
    if focused {
        state.set_open(true);
        ui.ctx().data_mut(|d| d.remove::<String>(focus_key()));
    }
    let open = flat || state.is_open();
    let w = ui.available_width();
    let hrect = egui::Rect::from_min_size(
        ui.cursor().min,
        Vec2::new(w, if flat { 40.0 } else { theme::hit(40.0) }),
    );
    // The header itself first, so the ↺ added after it gets its own clicks.
    let resp = ui.interact(hrect, id.with("hdr"), Sense::click());
    let mut reset = false;
    let mut hui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(hrect.shrink2(Vec2::new(16.0, 0.0)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    if !flat {
        let chev = if open { "▼" } else { "▶" };
        hui.label(RichText::new(chev).size(9.0).color(theme::TEXT_FAINT));
    }
    hui.label(
        RichText::new(title)
            .family(theme::strong())
            .color(theme::TEXT),
    );
    hui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if modified {
            let r = ui
                .add(
                    egui::Button::new(RichText::new("↺").size(14.0).color(theme::TEXT_MUTED))
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::NONE)
                        .min_size(Vec2::splat(theme::hit(22.0))),
                )
                .on_hover_text(t(
                    "Riporta la sezione ai valori predefiniti",
                    "Put the section back to its defaults",
                ));
            reset = r.clicked();
        }
        let col = if modified {
            ui.visuals().selection.stroke.color
        } else {
            theme::TEXT_MUTED
        };
        ui.add(egui::Label::new(RichText::new(summary).size(12.0).color(col)).truncate());
    });
    ui.advance_cursor_after_rect(hrect);
    if focused {
        ui.scroll_to_rect(hrect, Some(egui::Align::TOP));
    }
    if resp.clicked() && !flat {
        state.toggle(ui);
    }
    state.store(ui.ctx());
    if resp.hovered() && !flat {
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
    reset
}

fn focus_key() -> egui::Id {
    egui::Id::unique("focus-section")
}

/// Open the inspector section with this id and scroll it into view when next drawn.
pub fn focus_section(ctx: &egui::Context, id: &str) {
    ctx.data_mut(|d| d.insert_temp(focus_key(), id.to_string()));
}

/// The section waiting to be opened by `focus_section`.
pub fn focus_pending(ctx: &egui::Context) -> Option<String> {
    ctx.data(|d| d.get_temp::<String>(focus_key()))
}

pub fn clear_focus(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<String>(focus_key()));
}

fn flat_key() -> egui::Id {
    egui::Id::unique("flat-section")
}

/// Draw the section with this id always open, without the fold arrow: on phones it has
/// a panel of its own.
pub fn flat_section(ctx: &egui::Context, id: Option<&'static str>) {
    ctx.data_mut(|d| match id {
        Some(id) => {
            d.insert_temp(flat_key(), id);
        }
        None => d.remove::<&'static str>(flat_key()),
    });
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
    let side = ui
        .available_width()
        .min(if theme::touch() { 300.0 } else { 220.0 });
    // Fingers are less precise than the pointer.
    let reach = if theme::touch() { 24.0 } else { 10.0 };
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
        curve.iter().position(|&v| to_screen(v).distance(q) < reach)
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
    resp.on_hover_text(t(
        "Clic per aggiungere un punto, trascina per spostarlo, clic \
                destro per toglierlo, doppio clic per ripristinare",
        "Click to add a point, drag to move it, right-click to remove \
                it, double-click to reset",
    ));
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
    fn typed_values_use_the_shown_units() {
        let pct = |v: f64| format!("{:.0}%", v * 100.0);
        assert_eq!(parse_shown("75 %", 0.0, 1.0, &pct), Some(0.75));
        assert_eq!(parse_shown("40", 0.0, 1.0, &pct), Some(0.4));
        let signed = |v: f64| format!("{v:+.2}");
        assert_eq!(parse_shown("-0,5", -1.0, 1.0, &signed), Some(-0.5));
        let times = |v: f64| format!("{v}×");
        assert_eq!(parse_shown("4x", 1.0, 32.0, &times), Some(4.0));
        assert_eq!(parse_shown("abc", 0.0, 1.0, &pct), None);
    }

    /// Runs `path` as one finger over a touch slider (0..=10, default 3) at the top of a
    /// 400-point screen, and returns the value.
    fn finger(ctx: &egui::Context, clock: &mut f64, value: &mut f64, path: &[egui::Pos2]) {
        let mut step = |events: Vec<egui::Event>, value: &mut f64| {
            *clock += 0.02;
            let input = egui::RawInput {
                time: Some(*clock),
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(400.0, 300.0),
                )),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                touch_param_row(ui, "x", value, 0.0, 10.0, 3.0, false, &|v| v.to_string());
            });
            out.textures_delta.clear();
        };
        step(vec![egui::Event::PointerMoved(path[0])], value);
        step(vec![press(path[0], true)], value);
        for p in path {
            step(vec![egui::Event::PointerMoved(*p)], value);
        }
        let end = *path.last().unwrap();
        step(vec![press(end, false)], value);
        step(vec![egui::Event::PointerGone], value);
    }

    #[test]
    fn touch_slider_follows_the_finger_but_not_scrolling() {
        let ctx = egui::Context::default();
        let (mut t, mut v) = (0.0, 5.0);
        let line = |dx: f32, dy: f32| -> Vec<egui::Pos2> {
            (0..=10)
                .map(|i| egui::pos2(100.0 + dx * i as f32, 46.0 + dy * i as f32))
                .collect()
        };
        finger(&ctx, &mut t, &mut v, &line(0.5, -8.0));
        assert_eq!(v, 5.0, "an upward swipe scrolls, it doesn't set the value");
        t += 1.0;
        finger(&ctx, &mut t, &mut v, &line(10.0, 0.0));
        assert!(
            v > 6.0 && v < 8.0,
            "100 points right from a touch far from the handle add about a quarter: {v}"
        );
    }

    #[test]
    fn touch_slider_taps() {
        let ctx = egui::Context::default();
        let (mut t, mut v) = (0.0, 5.0);
        finger(&ctx, &mut t, &mut v, &[egui::pos2(380.0, 46.0)]);
        assert!((v - 5.1).abs() < 1e-6, "one step towards the tap: {v}");
        t += 1.0;
        let handle = egui::pos2(202.0, 46.0);
        finger(&ctx, &mut t, &mut v, &[handle]);
        assert!((v - 5.1).abs() < 1e-6, "a tap on the handle does nothing");
        finger(&ctx, &mut t, &mut v, &[handle]);
        assert_eq!(v, 3.0, "a double tap on the handle resets");
    }

    #[test]
    fn double_click_resets_slider() {
        let ctx = egui::Context::default();
        let mut v = 8.0;
        frame(&ctx, 0.0, vec![], &mut v);
        // The slider sits between the name (120 px) and the number, on the first row.
        let pos = egui::pos2(200.0, 14.0);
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
