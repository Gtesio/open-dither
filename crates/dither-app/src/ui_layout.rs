//! Layout by window width. Wide (desktop, tablet landscape): chain on the left,
//! inspector on the right. Medium (tablet portrait): the chain becomes a drawer opened
//! from the top bar. Narrow (phone, either way up): see `ui_phone`.

use crate::theme;
use crate::App;
use eframe::egui::{self, Vec2};

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Form {
    #[default]
    Wide,
    Medium,
    Narrow,
}

impl Form {
    pub fn of(ctx: &egui::Context) -> Self {
        // The whole window: the keyboard must not change the layout while typing.
        let size = ctx.viewport_rect().size();
        let w = size.x;
        if size.y < 480.0 {
            // A phone on its side: wide, but with no height for the desktop panels.
            Form::Narrow
        } else if w >= 1060.0 {
            Form::Wide
        } else if w >= 700.0 {
            Form::Medium
        } else {
            Form::Narrow
        }
    }
}

/// Every panel around the canvas except the top bar.
pub fn panels(app: &mut App, ui: &mut egui::Ui) {
    match app.form {
        Form::Wide => {
            crate::ui_chain::panel(app, ui);
            crate::ui_shell::footer(app, ui);
            crate::ui_timeline::timeline(app, ui);
            crate::ui_inspector::inspector(app, ui);
        }
        Form::Medium => {
            if app.show_chain {
                crate::ui_chain::panel(app, ui);
            }
            crate::ui_shell::footer(app, ui);
            crate::ui_timeline::timeline(app, ui);
            crate::ui_inspector::inspector(app, ui);
        }
        Form::Narrow => crate::ui_phone::panels(app, ui),
    }
}

/// `want`, shrunk to fit the window with a small margin; the whole screen on phones.
pub fn dialog_size(ctx: &egui::Context, want: Vec2) -> Vec2 {
    let r = ctx.content_rect();
    if Form::of(ctx) == Form::Narrow {
        return r.size() - Vec2::splat(2.0);
    }
    Vec2::new(want.x.min(r.width() - 16.0), want.y.min(r.height() - 16.0))
}

/// Bands in the panel colour where the system bars, the cutout and the keyboard are
/// (Android draws the app under them), so the bars around the canvas reach the edges.
pub fn safe_area(ui: &mut egui::Ui) {
    let m = ui.ctx().input(|i| i.safe_area_insets()).0;
    let (l, t, r, b) = (m.left, m.top, m.right, m.bottom);
    let frame = egui::Frame::new().fill(theme::PANEL);
    // Each has its own id scope, so that one coming or going (the keyboard) leaves the ids
    // of everything after it alone: a field would lose the focus.
    let mut band = |size: f32, panel: egui::Panel| {
        if size >= 1.0 {
            panel.exact_size(size).frame(frame).show(ui, |_| {});
        } else {
            ui.skip_ahead_auto_ids(1);
        }
    };
    band(t, egui::Panel::top("safe-top"));
    band(b, egui::Panel::bottom("safe-bottom"));
    band(l, egui::Panel::left("safe-left"));
    band(r, egui::Panel::right("safe-right"));
}
