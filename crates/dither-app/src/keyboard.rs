//! The on-screen keyboard. It covers the bottom of the window, so opening it shrinks the
//! layout, which can push the field being edited out of sight. egui then stops asking for
//! the keyboard, it closes, the field comes back, it opens again, and so on: here it
//! stays for as long as the field has the focus, and the field is scrolled into view.

use crate::theme;
use eframe::egui::{self, Id};

#[derive(Clone, Copy, Default)]
struct State {
    /// What the field asked for when it was last visible.
    ime: Option<egui::output::IMEOutput>,
    /// The field, and when it last had the focus.
    field: Option<Id>,
    seen: f64,
    bottom: f32,
    /// When the keyboard last changed size.
    moved: f64,
}

/// How long after that the field is kept in view (then the user can scroll away).
const FOLLOW: f64 = 0.6;
/// Between a field and the next one there is a moment without focus: stay open.
const GAP: f64 = 0.15;

fn id() -> Id {
    Id::unique("soft-keyboard")
}

/// The keyboard is showing (system bars alone are lower than this).
pub fn is_up(ctx: &egui::Context) -> bool {
    theme::touch() && ctx.input(|i| i.safe_area_insets()).0.bottom > 120.0
}

/// Called at the end of every frame.
pub fn end_frame(ctx: &egui::Context) {
    if !theme::touch() {
        return;
    }
    let mut s: State = ctx.data(|d| d.get_temp(id())).unwrap_or_default();
    let shown = ctx.output(|o| o.ime);
    let (bottom, now) = ctx.input(|i| (i.safe_area_insets().0.bottom, i.time));
    let field = ctx
        .memory(|m| m.focused())
        .filter(|_| ctx.text_edit_focused());
    // Back hides the keyboard without leaving the field: a tap brings it back.
    #[cfg(target_os = "android")]
    if field.is_some() && (field != s.field || ctx.input(|i| i.pointer.any_click())) {
        crate::android::show_keyboard();
    }
    if field.is_some() {
        s.seen = now;
    }
    s.field = field;
    s.ime = shown.or(s.ime).filter(|_| now - s.seen < GAP);
    if shown.is_none() {
        ctx.output_mut(|o| o.ime = s.ime);
    }
    if bottom != s.bottom {
        s.bottom = bottom;
        s.moved = now;
    }
    if s.ime.is_some() && (field.is_none() || now - s.moved < FOLLOW) {
        ctx.request_repaint();
    }
    ctx.data_mut(|d| d.insert_temp(id(), s));
}

/// At the end of a scroll area's contents: bring the field being edited into view when
/// the keyboard has just opened.
pub fn reveal(ui: &egui::Ui) {
    let ctx = ui.ctx();
    let Some(s) = ctx.data(|d| d.get_temp::<State>(id())) else {
        return;
    };
    if s.ime.is_none() || ctx.input(|i| i.time) - s.moved > FOLLOW {
        return;
    }
    let Some(r) = ctx
        .memory(|m| m.focused())
        .and_then(|f| ctx.read_response(f))
    else {
        return;
    };
    if r.layer_id == ui.layer_id()
        && ui.min_rect().contains(r.rect.center())
        && !ui.clip_rect().contains_rect(r.rect)
    {
        ui.scroll_to_rect(r.rect.expand(12.0), None);
    }
}

/// Desktop with `DITHER_FORGE_TOUCH`: room taken by a pretend keyboard.
#[cfg(not(target_os = "android"))]
pub fn pretend(ctx: &egui::Context, raw: &mut egui::RawInput) {
    let up = ctx
        .data(|d| d.get_temp::<State>(id()))
        .is_some_and(|s| s.ime.is_some());
    raw.safe_area_insets = Some(egui::SafeAreaInsets(egui::epaint::MarginF32 {
        bottom: if up { 300.0 } else { 0.0 },
        ..Default::default()
    }));
}
