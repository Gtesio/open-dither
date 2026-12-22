//! Phone layout. A bar of tools at the bottom, under the thumb (on the right when the
//! phone is on its side); each opens one panel over the lower part of the screen, which
//! can be dragged taller or away. Above it the photo, with a slim top bar: menu, undo,
//! redo, compare, export. Tapping the photo hides everything (see `ui_canvas`).

use crate::i18n::t;
use crate::theme;
use crate::ui_chain::LeftTab;
use crate::ui_inspector::Part;
use crate::{commands, widgets, App, Compare, DialogTab, Tool};
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum SheetTab {
    #[default]
    Looks,
    /// The render tool: algorithm, ASCII, shapes, woodcut or light.
    Tool,
    Palette,
    Adjust,
    Effects,
    Chain,
    Timeline,
}

const NAV: f32 = 60.0;
const GRIP: f32 = 24.0;
const TOP_BAR: f32 = 52.0;
const MIN_SHEET: f32 = 170.0;

/// The phone is on its side: tools and panel go to the right of the photo.
fn sideways(ctx: &egui::Context) -> bool {
    let r = ctx.viewport_rect();
    r.width() > r.height()
}

pub fn panels(app: &mut App, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    follow_focus(app, &ctx);
    if app.sheet_tab == SheetTab::Timeline && !app.view_is_video() {
        app.sheet_tab = SheetTab::default();
    }
    // With no photo there is nothing to edit: only the start buttons.
    if app.immersive || app.source.is_none() {
        if app.source.is_none() {
            app.immersive = false;
            top_bar(app, ui);
        }
        return;
    }
    if !app.sheet_open
        || app.sheet_tab != SheetTab::Palette
        || app.menu_open
        || app.show_dialog
        || app.show_settings
        || app.palette_editor.is_some()
    {
        // The palette list belongs to its panel.
        app.pal_pick.0 = false;
    }
    let frame = egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(Stroke::new(1.0, theme::BORDER));
    // While typing the tools give their room to the field being edited.
    let typing = crate::keyboard::is_up(&ctx);
    if sideways(&ctx) {
        if typing {
            ui.skip_ahead_auto_ids(1);
        } else {
            egui::Panel::right("phone-nav")
                .exact_size(72.0)
                .resizable(false)
                .frame(frame)
                .show(ui, |ui| nav(app, ui, true));
        }
        if app.sheet_open {
            let w = (ctx.content_rect().width() * 0.42).clamp(280.0, 380.0);
            egui::Panel::right("phone-sheet")
                .exact_size(w)
                .resizable(false)
                .frame(frame)
                .show(ui, |ui| body(app, ui));
        }
        // Last, so the tools and the panel get the full height of the screen.
        top_bar(app, ui);
        return;
    }
    top_bar(app, ui);
    if typing {
        ui.skip_ahead_auto_ids(1);
    } else {
        egui::Panel::bottom("phone-nav")
            .exact_size(NAV)
            .frame(frame)
            .show(ui, |ui| nav(app, ui, false));
    }
    if app.sheet_open {
        bottom_sheet(app, ui, frame);
    }
}

/// A chain step was tapped, or a command asked for a section: open its panel.
fn follow_focus(app: &mut App, ctx: &egui::Context) {
    let Some(section) = widgets::focus_pending(ctx) else {
        return;
    };
    let tab = match section.as_str() {
        "sec-pal" => SheetTab::Palette,
        "sec-adj" => SheetTab::Adjust,
        "sec-fx" => SheetTab::Effects,
        _ => SheetTab::Tool,
    };
    if app.sheet_open && app.sheet_tab == tab {
        // The panel had a frame to scroll to the section: done, or it isn't there.
        widgets::clear_focus(ctx);
    }
    app.sheet_tab = tab;
    app.sheet_open = true;
}

fn bottom_sheet(app: &mut App, ui: &mut egui::Ui, frame: egui::Frame) {
    // Leave some of the photo visible whatever the height.
    let max = (ui.available_height() - 120.0).max(MIN_SHEET);
    let height = app
        .sheet_height
        .unwrap_or(ui.available_height() * 0.46)
        .clamp(80.0, max);
    egui::Panel::bottom("phone-sheet")
        .exact_size(height)
        .frame(frame)
        .show(ui, |ui| {
            let full = ui.max_rect();
            let grip = Rect::from_min_size(full.min, Vec2::new(full.width(), GRIP));
            let g = ui.interact(grip, ui.scope_id().with("grip"), Sense::click_and_drag());
            if g.dragged() {
                app.sheet_height = Some((height - g.drag_delta().y).clamp(80.0, max));
            } else if g.drag_stopped() {
                // Flick or drag down to close, flick up for the tallest.
                let speed = ui.input(|i| i.pointer.velocity().y);
                if speed > 900.0 || height < MIN_SHEET * 0.75 {
                    app.sheet_open = false;
                    app.sheet_height = None;
                } else if speed < -900.0 {
                    app.sheet_height = Some(max);
                } else {
                    app.sheet_height = Some(height.max(MIN_SHEET));
                }
            } else if g.clicked() {
                app.sheet_open = false;
            }
            ui.painter().line_segment(
                [
                    grip.center() - Vec2::new(18.0, 0.0),
                    grip.center() + Vec2::new(18.0, 0.0),
                ],
                Stroke::new(
                    4.0,
                    if g.dragged() {
                        theme::TEXT_2
                    } else {
                        Color32::from_rgb(0x4A, 0x4A, 0x57)
                    },
                ),
            );
            let rest = Rect::from_min_max(grip.left_bottom(), full.max);
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(rest));
            ui.shrink_clip_rect(rest);
            body(app, &mut ui);
        });
}

fn body(app: &mut App, ui: &mut egui::Ui) {
    match app.sheet_tab {
        SheetTab::Looks => crate::ui_chain::contents(app, ui, LeftTab::Looks),
        SheetTab::Chain => crate::ui_chain::contents(app, ui, LeftTab::Chain),
        SheetTab::Tool => crate::ui_inspector::part(app, ui, Part::Tool),
        SheetTab::Palette => crate::ui_inspector::part(app, ui, Part::Palette),
        SheetTab::Adjust => crate::ui_inspector::part(app, ui, Part::Adjust),
        SheetTab::Effects => crate::ui_inspector::part(app, ui, Part::Effects),
        SheetTab::Timeline => {
            egui::ScrollArea::horizontal()
                .auto_shrink(false)
                .show(ui, |ui| {
                    ui.set_min_width(640.0);
                    crate::ui_timeline::contents(app, ui);
                });
        }
    }
}

// ---------------------------------------------------------------------------------------
// Tool bar

fn nav(app: &mut App, ui: &mut egui::Ui, vertical: bool) {
    let tool = match app.tool() {
        Tool::Dither => "Dither",
        Tool::Ascii => "ASCII",
        Tool::Shapes => t("Forme", "Shapes"),
        Tool::Woodcut => t("Incisione", "Woodcut"),
        Tool::Light => t("Luce", "Light"),
    };
    let mut tabs = vec![
        (SheetTab::Looks, "Look"),
        (SheetTab::Tool, tool),
        (SheetTab::Palette, "Palette"),
        (SheetTab::Adjust, t("Regola", "Adjust")),
        (SheetTab::Effects, t("Effetti", "Effects")),
        (SheetTab::Chain, t("Catena", "Chain")),
    ];
    if app.view_is_video() {
        tabs.push((SheetTab::Timeline, t("Tempo", "Time")));
    }
    let full = ui.max_rect();
    let n = tabs.len() as f32;
    for (i, (tab, label)) in tabs.into_iter().enumerate() {
        let i = i as f32;
        let r = if vertical {
            let h = full.height() / n;
            Rect::from_min_size(full.min + Vec2::new(0.0, h * i), Vec2::new(full.width(), h))
        } else {
            let w = full.width() / n;
            Rect::from_min_size(
                full.min + Vec2::new(w * i, 0.0),
                Vec2::new(w, full.height()),
            )
        };
        let resp = ui.interact(r, ui.scope_id().with(label), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, false, label));
        let on = app.sheet_open && app.sheet_tab == tab;
        let col = if on {
            app.accent.text
        } else {
            theme::TEXT_MUTED
        };
        let c = r.center();
        let p = ui.painter();
        if on || resp.is_pointer_button_down_on() {
            let pill = Rect::from_center_size(c - Vec2::new(0.0, 8.0), Vec2::new(46.0, 26.0));
            p.rect_filled(pill, 13.0, if on { app.accent.soft } else { theme::HOVER });
        }
        icon(p, c - Vec2::new(0.0, 8.0), tab, col);
        p.text(
            c + Vec2::new(0.0, 15.0),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(11.5),
            if on { theme::TEXT } else { theme::TEXT_MUTED },
        );
        if resp.clicked() {
            app.sheet_open = !on;
            app.sheet_tab = tab;
        }
    }
}

/// Icons are drawn, not typed: system fonts on Android differ in the symbols they have.
fn icon(p: &egui::Painter, c: Pos2, tab: SheetTab, col: Color32) {
    let s = Stroke::new(1.7, col);
    let at = |x: f32, y: f32| c + Vec2::new(x, y);
    match tab {
        // Three overlapping filters.
        SheetTab::Looks => {
            for (x, y) in [(0.0, -3.5), (-4.0, 3.0), (4.0, 3.0)] {
                p.circle_stroke(at(x, y), 5.2, s);
            }
        }
        // A dither pattern, from dense to sparse.
        SheetTab::Tool => {
            for (x, y) in [
                (0, 0),
                (0, 1),
                (0, 2),
                (0, 3),
                (1, 0),
                (1, 2),
                (1, 3),
                (2, 1),
                (2, 3),
                (3, 2),
            ] {
                let o = at(-9.0 + x as f32 * 4.6, -9.0 + y as f32 * 4.6);
                p.rect_filled(Rect::from_min_size(o, Vec2::splat(4.0)), 0.5, col);
            }
        }
        // Four swatches.
        SheetTab::Palette => {
            for (x, y, a) in [
                (-8.5, -8.5, 1.0),
                (1.0, -8.5, 0.6),
                (-8.5, 1.0, 0.35),
                (1.0, 1.0, 0.8),
            ] {
                p.rect_filled(
                    Rect::from_min_size(at(x, y), Vec2::splat(7.5)),
                    2.0,
                    col.gamma_multiply(a),
                );
            }
        }
        // Sliders.
        SheetTab::Adjust => {
            for (y, k) in [(-6.0, 3.0), (0.0, -4.0), (6.0, 1.0)] {
                p.line_segment([at(-9.0, y), at(9.0, y)], s);
                p.circle_filled(at(k, y), 3.0, col);
            }
        }
        // Two sparkles.
        SheetTab::Effects => {
            for (x, y, r) in [(-2.0, 1.0, 8.0), (6.5, -6.0, 4.0)] {
                let k = r * 0.24;
                let o = at(x, y);
                for (a, b) in [((0.0, r), (k, 0.0)), ((r, 0.0), (0.0, k))] {
                    let pts = [a, b, (-a.0, -a.1), (-b.0, -b.1)];
                    let pts = pts.iter().map(|&(x, y)| o + Vec2::new(x, y)).collect();
                    p.add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
                }
            }
        }
        // Linked steps.
        SheetTab::Chain => {
            p.line_segment([at(-6.0, -7.0), at(-6.0, 7.0)], s);
            for y in [-7.0, 0.0, 7.0] {
                p.circle_filled(at(-6.0, y), 2.6, col);
                p.line_segment([at(0.0, y), at(9.0, y)], s);
            }
        }
        // A playhead on a track.
        SheetTab::Timeline => {
            p.rect_stroke(
                Rect::from_center_size(c, Vec2::new(19.0, 13.0)),
                3.0,
                s,
                egui::StrokeKind::Middle,
            );
            let tri = vec![at(-2.5, -3.5), at(3.5, 0.0), at(-2.5, 3.5)];
            p.add(egui::Shape::convex_polygon(tri, col, Stroke::NONE));
        }
    }
}

// ---------------------------------------------------------------------------------------
// Top bar and menu

fn top_bar(app: &mut App, ui: &mut egui::Ui) {
    let frame = egui::Frame::new()
        .fill(theme::PANEL)
        .inner_margin(egui::Margin::symmetric(6, 0))
        .stroke(Stroke::new(1.0, theme::BORDER));
    egui::Panel::top("phone-top")
        .exact_size(TOP_BAR)
        .frame(frame)
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if bar_button(ui, "☰", true).clicked() {
                    app.menu_open = true;
                }
                if bar_button(ui, "↶", app.history.can_undo()).clicked() {
                    app.undo();
                }
                if bar_button(ui, "↷", app.history.can_redo()).clicked() {
                    app.redo();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if app.source.is_none() {
                        return;
                    }
                    ui.spacing_mut().interact_size.y = 38.0;
                    if widgets::primary(ui, app.accent, t("Esporta", "Export")).clicked() {
                        app.show_dialog = true;
                        app.dialog_tab = DialogTab::Export;
                    }
                    ui.add_space(4.0);
                    split_button(app, ui);
                });
            });
        });
}

fn bar_button(ui: &mut egui::Ui, glyph: &str, enabled: bool) -> egui::Response {
    ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(glyph).size(19.0).color(theme::TEXT_2))
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::NONE)
            .min_size(Vec2::splat(46.0)),
    )
}

/// Turns the split original / result view on or off (a hold on the photo shows the
/// original for a moment).
fn split_button(app: &mut App, ui: &mut egui::Ui) {
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(46.0), Sense::click());
    let on = app.compare == Compare::Split;
    let col = if on { app.accent.text } else { theme::TEXT_2 };
    let p = ui.painter();
    if on || resp.is_pointer_button_down_on() {
        let bg = if on { app.accent.soft } else { theme::HOVER };
        p.rect_filled(r.shrink(3.0), 8.0, bg);
    }
    let b = Rect::from_center_size(r.center(), Vec2::new(20.0, 16.0));
    p.rect_stroke(b, 2.5, Stroke::new(1.7, col), egui::StrokeKind::Inside);
    p.rect_filled(Rect::from_min_max(b.center_top(), b.max), 2.0, col);
    p.vline(b.center().x, b.y_range().expand(3.0), Stroke::new(1.7, col));
    if resp.clicked() {
        app.compare = if on { Compare::Result } else { Compare::Split };
    }
}

/// The menu: a drawer from the left with every command in one scrolling list.
pub fn menu(app: &mut App, ctx: &egui::Context) {
    if !app.menu_open {
        return;
    }
    let screen = ctx.content_rect();
    let w = (screen.width() - 56.0).min(320.0);
    let mut close = dim(ctx, "phone-menu-dim");
    let mut picked = None;
    egui::Area::new(egui::Id::unique("phone-menu"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .constrain(false)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(theme::PANEL)
                .inner_margin(egui::Margin::symmetric(12, 0))
                .show(ui, |ui| {
                    ui.set_width(w - 24.0);
                    ui.set_height(screen.height());
                    egui::ScrollArea::vertical()
                        .auto_shrink(false)
                        .show(ui, |ui| {
                            ui.add_space(14.0);
                            ui.horizontal(|ui| {
                                widgets::logo(ui, app.accent.base);
                                ui.label(
                                    RichText::new("Dither Forge")
                                        .family(theme::display())
                                        .size(17.0)
                                        .color(theme::TEXT),
                                );
                            });
                            if let Some((name, dims)) = app.file_label() {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!("{name} · {dims}"))
                                            .size(12.0)
                                            .color(theme::TEXT_MUTED),
                                    )
                                    .truncate(),
                                );
                                ui.add_space(6.0);
                                let was = app.view_is_video();
                                crate::ui_shell::mode_switch(app, ui, 110.0);
                                close |= was != app.view_is_video();
                            }
                            ui.add_space(4.0);
                            picked = commands::phone_menu(app, ui);
                            ui.add_space(20.0);
                        });
                });
        });
    if let Some(c) = picked {
        commands::run(app, c);
        close = true;
    }
    if close {
        app.menu_open = false;
    }
}

/// Darkens the app under a drawer; true when tapped.
fn dim(ctx: &egui::Context, id: &'static str) -> bool {
    let all = ctx.viewport_rect();
    egui::Area::new(egui::Id::unique(id))
        .order(egui::Order::Middle)
        .fixed_pos(all.min)
        .constrain(false)
        .show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(all.size(), Sense::click_and_drag());
            ui.painter()
                .rect_filled(r, 0.0, Color32::from_black_alpha(150));
            resp.clicked()
        })
        .inner
}

// ---------------------------------------------------------------------------------------
// Back

/// The system Back key or gesture closes whatever is on top. Returns false when there
/// is nothing left to close, and the app should go to the background.
pub fn go_back(app: &mut App, ctx: &egui::Context) -> bool {
    if egui::Popup::is_any_open(ctx) {
        egui::Popup::close_all(ctx);
    } else if app.menu_open {
        app.menu_open = false;
    } else if app.palette.open {
        app.palette.open = false;
    } else if app.algo.open {
        crate::ui_algo::close(app);
    } else if app.pal_pick.0 {
        app.pal_pick.0 = false;
    } else if app.palette_editor.is_some() {
        app.palette_editor = None;
        app.selected_swatch = 0;
    } else if app.show_dialog {
        app.show_dialog = false;
    } else if app.show_settings {
        app.show_settings = false;
    } else if app.import_report.is_some() {
        app.import_report = None;
    } else if app.crash_notice.is_some() {
        app.crash_notice = None;
    } else if app.immersive {
        app.immersive = false;
    } else if app.form == crate::ui_layout::Form::Narrow && app.sheet_open {
        app.sheet_open = false;
    } else if app.form == crate::ui_layout::Form::Medium && app.show_chain {
        app.show_chain = false;
    } else {
        return false;
    }
    true
}
