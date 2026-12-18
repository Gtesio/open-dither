//! Layout by window width. Wide (desktop, tablet landscape): chain on the left,
//! inspector on the right. Medium (tablet portrait): the chain becomes a drawer opened
//! from the top bar. Narrow (phone): canvas on top and one bottom sheet with tabs
//! (Adjust, Chain, Look, Timeline) that can be folded down to its tab bar.

use crate::i18n::t;
use crate::theme;
use crate::ui_chain::LeftTab;
use crate::App;
use eframe::egui::{self, Color32, RichText, Sense, Stroke, Vec2};

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Form {
    #[default]
    Wide,
    Medium,
    Narrow,
}

impl Form {
    pub fn of(ctx: &egui::Context) -> Self {
        let w = ctx.content_rect().width();
        if w >= 1060.0 {
            Form::Wide
        } else if w >= 700.0 {
            Form::Medium
        } else {
            Form::Narrow
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum SheetTab {
    #[default]
    Adjust,
    Chain,
    Looks,
    Timeline,
}

const SHEET_BAR: f32 = 46.0;
/// Height of the drag handle above the sheet's tabs.
const GRIP: f32 = 16.0;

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
        Form::Narrow => {
            crate::ui_shell::footer(app, ui);
            sheet(app, ui);
        }
    }
}

fn sheet(app: &mut App, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    // A chain step was tapped: show its section.
    if crate::widgets::focus_pending(&ctx) {
        app.sheet_tab = SheetTab::Adjust;
        app.sheet_open = true;
    }
    if app.sheet_tab == SheetTab::Timeline && !app.view_is_video() {
        app.sheet_tab = SheetTab::Adjust;
    }
    let frame = egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(Stroke::new(1.0, theme::BORDER));
    let h = ctx.content_rect().height();
    let range = 180.0..=(h * 0.8).max(200.0);
    let height = if app.sheet_open {
        app.sheet_height
            .unwrap_or(h * 0.45)
            .clamp(*range.start(), *range.end())
    } else {
        SHEET_BAR + GRIP
    };
    egui::Panel::bottom("sheet")
        .exact_size(height)
        .frame(frame)
        .show(ui, |ui| {
            let full = ui.max_rect();
            // Grip: drag to resize, tap to fold or unfold.
            let grip = egui::Rect::from_min_size(full.min, Vec2::new(full.width(), GRIP));
            let g = ui.interact(grip, ui.scope_id().with("grip"), Sense::click_and_drag());
            if g.dragged() {
                app.sheet_open = true;
                app.sheet_height =
                    Some((height - g.drag_delta().y).clamp(*range.start(), *range.end()));
            } else if g.clicked() {
                app.sheet_open = !app.sheet_open;
            }
            let gc = if g.hovered() || g.dragged() {
                theme::TEXT_2
            } else {
                theme::TEXT_FAINT
            };
            ui.painter().line_segment(
                [
                    grip.center() - Vec2::new(18.0, 0.0),
                    grip.center() + Vec2::new(18.0, 0.0),
                ],
                Stroke::new(4.0, gc),
            );
            let bar = egui::Rect::from_min_size(
                full.min + Vec2::new(0.0, GRIP),
                Vec2::new(full.width(), SHEET_BAR),
            );
            let mut bui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(bar.shrink2(Vec2::new(8.0, 4.0)))
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            tab_bar(app, &mut bui);
            if !app.sheet_open {
                return;
            }
            ui.painter().hline(
                full.x_range(),
                bar.bottom(),
                Stroke::new(1.0, theme::BORDER),
            );
            let body = egui::Rect::from_min_max(bar.left_bottom(), full.max);
            let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(body));
            match app.sheet_tab {
                SheetTab::Adjust => crate::ui_inspector::contents(app, &mut cui),
                SheetTab::Chain => crate::ui_chain::contents(app, &mut cui, LeftTab::Chain),
                SheetTab::Looks => crate::ui_chain::contents(app, &mut cui, LeftTab::Looks),
                SheetTab::Timeline => {
                    egui::ScrollArea::both()
                        .auto_shrink(false)
                        .show(&mut cui, |ui| {
                            ui.set_min_width(560.0);
                            crate::ui_timeline::contents(app, ui);
                        });
                }
            }
        });
}

fn tab_bar(app: &mut App, ui: &mut egui::Ui) {
    let mut tabs = vec![
        (SheetTab::Adjust, t("Regola", "Adjust")),
        (SheetTab::Chain, t("Catena", "Chain")),
        (SheetTab::Looks, "Look"),
    ];
    if app.view_is_video() {
        tabs.push((SheetTab::Timeline, "Timeline"));
    }
    ui.spacing_mut().item_spacing.x = 4.0;
    let fold_w = 40.0;
    let w = ((ui.available_width() - fold_w) / tabs.len() as f32 - 4.0).max(40.0);
    for (tab, label) in tabs {
        let on = app.sheet_open && app.sheet_tab == tab;
        let b = egui::Button::new(RichText::new(label).size(13.0).color(if on {
            theme::TEXT
        } else {
            theme::TEXT_MUTED
        }))
        .fill(if on {
            theme::ACTIVE
        } else {
            Color32::TRANSPARENT
        })
        .stroke(Stroke::NONE)
        .corner_radius(8)
        .min_size(Vec2::new(w, 36.0));
        if ui.add(b).clicked() {
            if on {
                app.sheet_open = false;
            } else {
                app.sheet_tab = tab;
                app.sheet_open = true;
            }
        }
    }
    let glyph = if app.sheet_open { "▾" } else { "▴" };
    let fold = egui::Button::new(RichText::new(glyph).size(16.0).color(theme::TEXT_2))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .min_size(Vec2::new(fold_w - 4.0, 36.0));
    if ui
        .add(fold)
        .on_hover_text(t("Chiudi o apri il pannello", "Fold or unfold the panel"))
        .clicked()
    {
        app.sheet_open = !app.sheet_open;
    }
}

/// `want`, shrunk to fit the window with a small margin (dialogs on phones).
pub fn dialog_size(ctx: &egui::Context, want: Vec2) -> Vec2 {
    let r = ctx.content_rect();
    Vec2::new(want.x.min(r.width() - 16.0), want.y.min(r.height() - 16.0))
}

/// Empty bands where the system bars and cutout are (Android draws under them).
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn safe_area(ui: &mut egui::Ui, [l, t, r, b]: [f32; 4]) {
    let frame = egui::Frame::new().fill(theme::APP_BG);
    if t >= 1.0 {
        egui::Panel::top("safe-top")
            .exact_size(t)
            .frame(frame)
            .show(ui, |_| {});
    }
    if b >= 1.0 {
        egui::Panel::bottom("safe-bottom")
            .exact_size(b)
            .frame(frame)
            .show(ui, |_| {});
    }
    if l >= 1.0 {
        egui::Panel::left("safe-left")
            .exact_size(l)
            .frame(frame)
            .show(ui, |_| {});
    }
    if r >= 1.0 {
        egui::Panel::right("safe-right")
            .exact_size(r)
            .frame(frame)
            .show(ui, |_| {});
    }
}
