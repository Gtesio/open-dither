//! Palette editor: library on the left, swatches, harmonies,
//! gradient and live preview in the middle, colour picker on the right.
//! Edits apply to the image live; "Annulla" restores the palette it was opened with.

use crate::files;
use crate::i18n::t;
use crate::theme;
use crate::widgets;
use crate::App;
use dither_core::color::Oklch;
use dither_core::palette_edit::{self, Harmony};
use dither_core::{Palette, Rgb};
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};

pub struct PaletteEditor {
    pub working: Palette,
    original: Palette,
    selected: usize,
    harmony: Harmony,
    oklch: bool,
    search: String,
    hex: String,
    eyedropper: bool,
    seed: u64,
    gradient: Option<(Vec<Rgb>, egui::TextureHandle)>,
}

impl PaletteEditor {
    pub fn new(palette: &Palette) -> Self {
        let mut working = palette.clone();
        if working.colors.is_empty() {
            working.colors.push(Rgb(0, 0, 0));
        }
        Self {
            hex: working.colors[0].to_hex(),
            working,
            original: palette.clone(),
            selected: 0,
            harmony: Harmony::Complementary,
            oklch: true,
            search: String::new(),
            eyedropper: false,
            seed: 1,
            gradient: None,
        }
    }

    fn sel(&self) -> Rgb {
        self.working.colors[self.selected.min(self.working.colors.len() - 1)]
    }

    fn set_sel(&mut self, c: Rgb) {
        let i = self.selected.min(self.working.colors.len() - 1);
        self.working.colors[i] = c;
        self.working.shares = None;
        self.hex = c.to_hex();
    }

    fn select(&mut self, i: usize) {
        self.selected = i.min(self.working.colors.len() - 1);
        self.hex = self.sel().to_hex();
    }

    fn load(&mut self, p: Palette) {
        if p.colors.is_empty() {
            return;
        }
        self.working = p;
        self.select(0);
    }
}

fn c32(c: Rgb) -> Color32 {
    Color32::from_rgb(c.0, c.1, c.2)
}

fn harmony_label(h: Harmony) -> &'static str {
    match h {
        Harmony::Monochromatic => t("Monocromatica", "Monochromatic"),
        Harmony::Complementary => t("Complementare", "Complementary"),
        Harmony::Analogous => t("Analoga", "Analogous"),
        Harmony::Triadic => t("Triadica", "Triadic"),
        Harmony::SplitComplementary => t("Complementare divisa", "Split complementary"),
    }
}

// HSV, for the RGB wheel.
fn hsv_to_rgb(h: f32, s: f32, v: f32) -> Rgb {
    let h = h.rem_euclid(360.0) / 60.0;
    let c = v * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    let q = |t: f32| ((t + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    Rgb(q(r), q(g), q(b))
}

fn rgb_to_hsv(c: Rgb) -> (f32, f32, f32) {
    let (r, g, b) = (c.0 as f32 / 255.0, c.1 as f32 / 255.0, c.2 as f32 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    (h, if max == 0.0 { 0.0 } else { d / max }, max)
}

const MAX_CHROMA: f32 = 0.32;

/// Colour at angle (degrees) and radius 0..=1 of the wheel, for the selected colour's
/// lightness (OKLCH) or value (RGB/HSV).
fn wheel_color(oklch: bool, sel: Rgb, angle: f32, r: f32) -> Rgb {
    if oklch {
        Oklch {
            l: Oklch::from_rgb(sel).l,
            c: r * MAX_CHROMA,
            h: angle,
        }
        .to_rgb()
    } else {
        let (_, _, v) = rgb_to_hsv(sel);
        hsv_to_rgb(angle, r, v.max(0.05))
    }
}

/// Where the selected colour sits on the wheel (angle in degrees, radius 0..=1).
fn wheel_pos(oklch: bool, sel: Rgb) -> (f32, f32) {
    if oklch {
        let o = Oklch::from_rgb(sel);
        (o.h, (o.c / MAX_CHROMA).min(1.0))
    } else {
        let (h, s, _) = rgb_to_hsv(sel);
        (h, s)
    }
}

fn wheel(ui: &mut egui::Ui, ed: &mut PaletteEditor) {
    let size = 200.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click_and_drag());
    let center = rect.center();
    let radius = size * 0.5;
    let sel = ed.sel();
    // Mesh: rings × segments with per-vertex colours.
    let (rings, segs) = (10usize, 72usize);
    let mut mesh = egui::Mesh::default();
    for ri in 0..=rings {
        let r = ri as f32 / rings as f32;
        for si in 0..=segs {
            let a = si as f32 / segs as f32 * 360.0;
            let (s, c) = a.to_radians().sin_cos();
            let pos = center + Vec2::new(c, -s) * r * radius;
            mesh.colored_vertex(pos, c32(wheel_color(ed.oklch, sel, a, r)));
        }
    }
    let row = (segs + 1) as u32;
    for ri in 0..rings as u32 {
        for si in 0..segs as u32 {
            let a = ri * row + si;
            let b = a + 1;
            let c = a + row;
            let d = c + 1;
            mesh.add_triangle(a, b, d);
            mesh.add_triangle(a, d, c);
        }
    }
    ui.painter().add(egui::Shape::mesh(mesh));
    let (a, r) = wheel_pos(ed.oklch, sel);
    let (s, c) = a.to_radians().sin_cos();
    let knob = center + Vec2::new(c, -s) * r * radius;
    ui.painter()
        .circle(knob, 8.0, c32(sel), Stroke::new(3.0, Color32::WHITE));
    ui.painter()
        .circle_stroke(knob, 9.5, Stroke::new(1.0, Color32::BLACK));
    if let Some(p) = resp.interact_pointer_pos() {
        if resp.dragged() || resp.clicked() {
            let d = p - center;
            let r = (d.length() / radius).min(1.0);
            let a = (-d.y).atan2(d.x).to_degrees().rem_euclid(360.0);
            let new = if ed.oklch {
                let mut o = Oklch::from_rgb(sel);
                o.h = a;
                o.c = r * MAX_CHROMA;
                o.to_rgb()
            } else {
                let (_, _, v) = rgb_to_hsv(sel);
                hsv_to_rgb(a, r, v)
            };
            ed.set_sel(new);
        }
    }
}

fn channels(ui: &mut egui::Ui, ed: &mut PaletteEditor) {
    let sel = ed.sel();
    egui::Grid::new("chans")
        .num_columns(2)
        .spacing([10.0, 8.0])
        .show(ui, |ui| {
            if ed.oklch {
                let mut o = Oklch::from_rgb(sel);
                let mut ch = false;
                for (k, v, range) in [
                    ("L", &mut o.l, 0.0..=1.0),
                    ("C", &mut o.c, 0.0..=0.37),
                    ("H", &mut o.h, 0.0..=360.0),
                ] {
                    ui.label(RichText::new(k).monospace().color(theme::TEXT_MUTED));
                    ch |= ui
                        .add(egui::Slider::new(v, range).max_decimals(2))
                        .changed();
                    ui.end_row();
                }
                if ch {
                    ed.set_sel(o.to_rgb());
                }
            } else {
                let (mut r, mut g, mut b) = (sel.0, sel.1, sel.2);
                let mut ch = false;
                for (k, v) in [("R", &mut r), ("G", &mut g), ("B", &mut b)] {
                    ui.label(RichText::new(k).monospace().color(theme::TEXT_MUTED));
                    ch |= ui.add(egui::Slider::new(v, 0..=255)).changed();
                    ui.end_row();
                }
                if ch {
                    ed.set_sel(Rgb(r, g, b));
                }
            }
        });
    ui.horizontal(|ui| {
        ui.label(RichText::new("Hex").color(theme::TEXT_MUTED));
        let r = ui.add(
            egui::TextEdit::singleline(&mut ed.hex)
                .font(egui::TextStyle::Monospace)
                .desired_width(f32::INFINITY),
        );
        if r.changed() {
            if let Some(c) = Rgb::from_hex(&ed.hex) {
                let i = ed.selected.min(ed.working.colors.len() - 1);
                ed.working.colors[i] = c;
                ed.working.shares = None;
            }
        }
        if r.lost_focus() {
            ed.hex = ed.sel().to_hex();
        }
    });
}

fn library_list(app: &mut App, ui: &mut egui::Ui) {
    let Some(ed) = app.palette_editor.as_mut() else {
        return;
    };
    ui.add(
        egui::TextEdit::singleline(&mut ed.search)
            .hint_text(t("Cerca palette", "Search palettes"))
            .desired_width(f32::INFINITY),
    );
    ui.add_space(4.0);
    let q = ed.search.to_lowercase();
    let mut picked = None;
    egui::ScrollArea::vertical()
        .id_salt("pal-lib")
        .auto_shrink(false)
        .show(ui, |ui| {
            for cat in app.library.categories() {
                let items: Vec<&Palette> = app
                    .library
                    .palettes
                    .iter()
                    .filter(|p| p.category.as_deref().unwrap_or("Other") == cat)
                    .filter(|p| q.is_empty() || p.name.to_lowercase().contains(&q))
                    .collect();
                if items.is_empty() {
                    continue;
                }
                widgets::overline(ui, &cat);
                for p in items {
                    let on = p.name == ed.working.name && p.category == ed.working.category;
                    let (rect, r) = ui
                        .allocate_exact_size(Vec2::new(ui.available_width(), 38.0), Sense::click());
                    let painter = ui.painter();
                    if on {
                        painter.rect_filled(rect, 7.0, theme::BORDER);
                    } else if r.hovered() {
                        painter.rect_filled(rect, 7.0, theme::CONTROL);
                    }
                    painter.text(
                        rect.left_top() + Vec2::new(8.0, 5.0),
                        egui::Align2::LEFT_TOP,
                        &p.name,
                        egui::FontId::proportional(12.0),
                        theme::TEXT,
                    );
                    let strip = Rect::from_min_max(
                        rect.left_bottom() + Vec2::new(8.0, -13.0),
                        rect.right_bottom() + Vec2::new(-8.0, -5.0),
                    );
                    let n = p.colors.len().clamp(1, 32);
                    let w = strip.width() / n as f32;
                    for (i, c) in p.colors.iter().take(n).enumerate() {
                        let x = strip.left() + i as f32 * w;
                        painter.rect_filled(
                            Rect::from_min_max(
                                Pos2::new(x, strip.top()),
                                Pos2::new(x + w, strip.bottom()),
                            ),
                            0.0,
                            c32(*c),
                        );
                    }
                    if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        picked = Some(p.clone());
                    }
                }
            }
        });
    if let Some(p) = picked {
        ed.load(p);
    }
}

fn swatches(ui: &mut egui::Ui, ed: &mut PaletteEditor) {
    let n = ed.working.colors.len();
    let h = 110.0;
    let gap = 6.0;
    let add_w = 44.0;
    let total = ui.available_width() - add_w - gap;
    let weights: Vec<f32> = (0..n)
        .map(|i| if i == ed.selected { 1.6 } else { 1.0 })
        .collect();
    let sum: f32 = weights.iter().sum();
    let usable = total - gap * (n as f32 - 1.0).max(0.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        let mut click = None;
        for (i, w) in weights.iter().enumerate() {
            let c = ed.working.colors[i];
            let (rect, r) = ui.allocate_exact_size(Vec2::new(usable * w / sum, h), Sense::click());
            let p = ui.painter();
            p.rect_filled(rect, 10.0, c32(c));
            if i == ed.selected {
                p.rect_stroke(
                    rect.expand(3.0),
                    12.0,
                    Stroke::new(2.0, theme::TEXT),
                    egui::StrokeKind::Outside,
                );
            }
            if rect.width() > 52.0 {
                let txt = if c.luma() > 140.0 {
                    Color32::from_rgb(0x16, 0x10, 0x1E)
                } else {
                    Color32::from_rgb(0xF4, 0xF2, 0xF8)
                };
                p.text(
                    rect.left_bottom() + Vec2::new(8.0, -8.0),
                    egui::Align2::LEFT_BOTTOM,
                    c.to_hex(),
                    egui::FontId::monospace(11.0),
                    txt,
                );
            }
            if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                click = Some(i);
            }
        }
        let (rect, r) = ui.allocate_exact_size(Vec2::new(add_w, h), Sense::click());
        let col = if r.hovered() {
            theme::TEXT
        } else {
            theme::TEXT_MUTED
        };
        ui.painter().rect_stroke(
            rect,
            10.0,
            Stroke::new(1.0, Color32::from_rgb(0x3A, 0x3A, 0x44)),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "+",
            egui::FontId::proportional(18.0),
            col,
        );
        if r.on_hover_text(t("Aggiungi colore", "Add colour"))
            .clicked()
            && n < 256
        {
            let c = ed.sel();
            ed.working.colors.insert(ed.selected + 1, c);
            ed.working.shares = None;
            ed.select(ed.selected + 1);
        }
        if let Some(i) = click {
            ed.select(i);
        }
    });
}

fn gradient(ui: &mut egui::Ui, ed: &mut PaletteEditor, status: &mut String) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(t("Sfumatura della palette", "Palette gradient")).family(theme::strong()),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::secondary(ui, t("Esporta PNG 4K", "Export 4K PNG")).clicked() {
                files::Dialog::new()
                    .filter("PNG", &["png"])
                    .file_name(format!("{}-sfumatura.png", ed.working.name))
                    .save("palette-gradient");
            }
            if let Some(path) = files::take("palette-gradient") {
                let img = palette_edit::gradient_image(&ed.working.colors, 3840, 2160);
                *status = match dither_core::io::save(&img, &path) {
                    Ok(()) => crate::trf!(
                        "Sfumatura salvata in {}",
                        "Gradient saved to {}",
                        path.display()
                    ),
                    Err(e) => crate::trf!("Salvataggio non riuscito: {e}", "Save failed: {e}"),
                };
            }
        });
    });
    let stale = ed
        .gradient
        .as_ref()
        .is_none_or(|(cols, _)| *cols != ed.working.colors);
    if stale {
        let img = palette_edit::gradient_image(&ed.working.colors, 512, 1);
        let size = [512, 1];
        let ci = egui::ColorImage::from_rgba_unmultiplied(size, img.as_rgba8());
        let tex = ui
            .ctx()
            .load_texture("pal-gradient", ci, egui::TextureOptions::LINEAR);
        ed.gradient = Some((ed.working.colors.clone(), tex));
    }
    if let Some((_, tex)) = &ed.gradient {
        let w = ui.available_width();
        ui.add(egui::Image::new((tex.id(), Vec2::new(w, 36.0))).corner_radius(8));
    }
}

/// Size of the editor window on large screens.
const FULL: Vec2 = Vec2::new(1120.0, 700.0);

pub fn window(app: &mut App, ctx: &egui::Context) {
    if app.palette_editor.is_none() {
        return;
    }
    poll_files(app);
    let mut close: Option<bool> = None; // Some(keep)
    let size = crate::ui_layout::dialog_size(ctx, FULL);
    egui::Window::new("palette-editor")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .fixed_size(size)
        .frame(egui::Frame::window(&ctx.global_style()).inner_margin(0))
        .show(ctx, |ui| {
            // Header.
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(16, 10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(t("Editor palette", "Palette editor"))
                                .family(theme::display())
                                .size(16.0),
                        );
                        let ed = app.palette_editor.as_mut().unwrap();
                        ui.add(
                            egui::TextEdit::singleline(&mut ed.working.name)
                                .desired_width((ui.available_width() - 200.0).clamp(90.0, 220.0))
                                .hint_text(t("Nome della palette", "Palette name")),
                        );
                        ui.label(
                            RichText::new(crate::trf!(
                                "{} colori",
                                "{} colours",
                                ed.working.colors.len()
                            ))
                            .color(theme::TEXT_MUTED),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("✕").size(14.0))
                                        .fill(Color32::TRANSPARENT)
                                        .stroke(Stroke::NONE),
                                )
                                .on_hover_text(t(
                                    "Chiudi e tieni la palette applicata",
                                    "Close and keep the palette applied",
                                ))
                                .clicked()
                            {
                                close = Some(true);
                            }
                        });
                    });
                });
            widgets::separator(ui);
            if size.x >= FULL.x {
                let body_h = 700.0 - 52.0 - 60.0;
                ui.horizontal_top(|ui| {
                    let top = ui.cursor().top();
                    let gap = ui.spacing().item_spacing.x;
                    ui.spacing_mut().item_spacing.x = 0.0;
                    // Library.
                    egui::Frame::new().inner_margin(12).show(ui, |ui| {
                        ui.set_width(232.0 - 24.0);
                        ui.set_height(body_h - 24.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            library_list(app, ui)
                        });
                    });
                    vline(ui, top, body_h);
                    // Main column.
                    egui::Frame::new()
                        .inner_margin(egui::Margin::symmetric(24, 16))
                        .show(ui, |ui| {
                            ui.set_width(1120.0 - 232.0 - 300.0 - 48.0 - 2.0);
                            ui.set_height(body_h - 32.0);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.x = gap;
                                main_column(app, ui)
                            });
                        });
                    vline(ui, top, body_h);
                    // Colour picker.
                    egui::Frame::new().inner_margin(16).show(ui, |ui| {
                        ui.set_width(300.0 - 32.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            picker(app, ui);
                        });
                    });
                });
            } else {
                // Small screens: one column, scrolling.
                egui::ScrollArea::vertical()
                    // The footer: two rows of buttons.
                    .max_height(ui.available_height() - 2.0 * theme::hit(34.0) - 38.0)
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        egui::Frame::new().inner_margin(14).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            main_column(app, ui);
                            widgets::separator(ui);
                            ui.add_space(8.0);
                            picker(app, ui);
                            widgets::separator(ui);
                            ui.add_space(8.0);
                            library_list(app, ui);
                        });
                        crate::keyboard::reveal(ui);
                    });
            }
            widgets::separator(ui);
            // Footer.
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        if widgets::secondary(
                            ui,
                            t("Importa JSON, GPL o hex…", "Import JSON, GPL or hex…"),
                        )
                        .clicked()
                        {
                            files::Dialog::new()
                                .filter("Palette", crate::PALETTE_IMPORT_EXTS)
                                .open(IMPORT);
                        }
                        if widgets::secondary(ui, t("Esporta…", "Export…")).clicked() {
                            if let Some(ed) = &app.palette_editor {
                                crate::palette_save_dialog(&ed.working.name, EXPORT);
                            }
                        }
                        if size.x >= FULL.x {
                            footer_actions(app, ui, &mut close);
                        }
                    });
                    // Small screens: the actions get their own row.
                    if size.x < FULL.x {
                        ui.horizontal(|ui| footer_actions(app, ui, &mut close));
                    }
                });
        });
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        close = Some(true);
    }
    // Live preview: the image follows the working palette.
    if let Some(ed) = &app.palette_editor {
        if app.settings.palette != ed.working {
            app.settings.palette = ed.working.clone();
        }
    }
    if let Some(keep) = close {
        let ed = app.palette_editor.take().unwrap();
        app.settings.palette = if keep { ed.working } else { ed.original };
        app.selected_swatch = 0;
    }
}

/// Cancel and Save, right-aligned.
fn footer_actions(app: &mut App, ui: &mut egui::Ui, close: &mut Option<bool>) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if widgets::primary(ui, app.accent, t("Salva in libreria", "Save to library")).clicked() {
            save(app);
            *close = Some(true);
        }
        if ui
            .add(egui::Button::new(t("Annulla", "Cancel")).fill(Color32::TRANSPARENT))
            .clicked()
        {
            *close = Some(false);
        }
    });
}

fn picker(app: &mut App, ui: &mut egui::Ui) {
    let ed = app.palette_editor.as_mut().unwrap();
    widgets::segmented(ui, &mut ed.oklch, &[(true, "OKLCH"), (false, "RGB")]);
    ui.add_space(8.0);
    ui.vertical_centered(|ui| wheel(ui, ed));
    ui.add_space(8.0);
    channels(ui, ed);
    ui.add_space(8.0);
    if ed.working.colors.len() > 1
        && widgets::secondary(ui, t("Rimuovi colore", "Remove colour")).clicked()
    {
        ed.working.colors.remove(ed.selected);
        ed.working.shares = None;
        ed.select(ed.selected.saturating_sub(1));
    }
}

fn vline(ui: &mut egui::Ui, top: f32, height: f32) {
    let x = ui.cursor().left();
    ui.painter()
        .vline(x, top..=top + height, Stroke::new(1.0, theme::BORDER));
    ui.add_space(1.0);
}

fn main_column(app: &mut App, ui: &mut egui::Ui) {
    let ed = app.palette_editor.as_mut().unwrap();
    ui.spacing_mut().item_spacing.y = 8.0;
    swatches(ui, ed);
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        if widgets::secondary(ui, t("Ordina per luminosità", "Sort by lightness")).clicked() {
            let c = ed.sel();
            palette_edit::sort_by_lightness(&mut ed.working);
            ed.working.shares = None;
            let i = ed.working.colors.iter().position(|&x| x == c).unwrap_or(0);
            ed.select(i);
        }
        if widgets::secondary(ui, t("Mescola", "Shuffle")).clicked() {
            ed.seed = ed.seed.wrapping_add(1);
            palette_edit::shuffle(&mut ed.working, ed.seed);
            ed.working.shares = None;
            ed.select(ed.selected);
        }
        let label = if ed.eyedropper {
            RichText::new(t("Contagocce attivo", "Eyedropper on")).color(app.accent.text)
        } else {
            RichText::new(t("Contagocce", "Eyedropper"))
        };
        if widgets::secondary(ui, label)
            .on_hover_text(t(
                "Clicca sull'anteprima per prendere un colore dall'immagine originale",
                "Click the preview to pick a colour from the original image",
            ))
            .clicked()
        {
            ed.eyedropper = !ed.eyedropper;
        }
        if widgets::secondary(ui, t("Estrai dall'immagine", "Extract from image"))
            .on_hover_text(t(
                "Sostituisce i colori con quelli dominanti dell'immagine (stesso numero)",
                "Replaces the colours with the image's dominant ones (same number)",
            ))
            .clicked()
        {
            if let Some(src) = &app.source {
                let n = ed.working.colors.len().max(2);
                let ex = Palette::extract(&src.full, n);
                ed.working.colors = ex.colors;
                ed.working.shares = ex.shares;
                ed.select(0);
            }
        }
    });
    ui.add_space(6.0);
    ui.label(
        RichText::new(t(
            "Armonie a partire dal colore scelto",
            "Harmonies from the chosen colour",
        ))
        .family(theme::strong()),
    );
    ui.horizontal_wrapped(|ui| {
        for h in Harmony::ALL {
            let on = ed.harmony == h;
            let mut text = RichText::new(harmony_label(h)).size(12.0);
            if on {
                text = text.color(app.accent.text);
            }
            let b = egui::Button::new(text)
                .fill(if on { app.accent.soft } else { theme::CONTROL })
                .stroke(Stroke::new(
                    1.0,
                    if on { app.accent.base } else { theme::BORDER },
                ))
                .corner_radius(7)
                .min_size(Vec2::new(0.0, 28.0));
            if ui.add(b).clicked() {
                ed.harmony = h;
            }
        }
    });
    let cols = palette_edit::harmony(ed.sel(), ed.harmony);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let use_w = 130.0;
        let w = (ui.available_width() - use_w - 6.0 * cols.len() as f32) / cols.len() as f32;
        for c in &cols {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 40.0), Sense::hover());
            ui.painter().rect_filled(rect, 8.0, c32(*c));
        }
        if ui
            .add_sized(
                [use_w, 40.0],
                egui::Button::new(t("Usa queste", "Use these")),
            )
            .on_hover_text(t(
                "Sostituisce i colori della palette con l'armonia",
                "Replaces the palette colours with the harmony",
            ))
            .clicked()
        {
            ed.working.colors = cols.clone();
            ed.working.shares = None;
            ed.select(0);
        }
    });
    ui.add_space(6.0);
    let mut status = String::new();
    gradient(ui, ed, &mut status);
    if !status.is_empty() {
        app.status = status;
    }
    ui.add_space(6.0);
    let ed = app.palette_editor.as_mut().unwrap();
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(t("Anteprima sull'immagine", "Preview on the image"))
                .family(theme::strong()),
        );
        if ui.available_width() < 200.0 && !ed.eyedropper {
            return;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(if ed.eyedropper {
                    t("clicca per prendere un colore", "click to pick a colour")
                } else {
                    t("si aggiorna mentre modifichi", "updates as you edit")
                })
                .size(12.0)
                .color(theme::TEXT_MUTED),
            );
        });
    });
    let avail = ui.available_size();
    let tex = app.tex_result.as_ref().or(app.tex_original.as_ref());
    match (tex, &app.source) {
        (Some(t), Some(src)) => {
            let s = t.resolution_vec2();
            let k = (avail.x / s.x).min(avail.y.max(60.0) / s.y);
            let r = ui.add(
                egui::Image::new((t.id(), s * k))
                    .corner_radius(8)
                    .sense(Sense::click()),
            );
            if ed.eyedropper {
                let r = r.on_hover_cursor(egui::CursorIcon::Crosshair);
                if let Some(p) = r.interact_pointer_pos().filter(|_| r.clicked()) {
                    let uv = (p - r.rect.min) / r.rect.size();
                    let img = &src.preview;
                    let x = ((uv.x * img.width() as f32) as u32).min(img.width() - 1);
                    let y = ((uv.y * img.height() as f32) as u32).min(img.height() - 1);
                    let px = img.get(x, y);
                    ed.set_sel(Rgb(px[0], px[1], px[2]));
                    ed.eyedropper = false;
                }
            }
        }
        _ => {
            ui.label(
                RichText::new(t(
                    "Apri un'immagine per vedere l'anteprima.",
                    "Open an image to see the preview.",
                ))
                .color(theme::TEXT_MUTED),
            );
        }
    }
}

const IMPORT: &str = "palette-editor-import";
const EXPORT: &str = "palette-editor-export";

/// Answers of this editor's file pickers.
fn poll_files(app: &mut App) {
    if let Some(p) = files::take(IMPORT) {
        import(app, p);
    }
    if let Some(p) = files::take(EXPORT) {
        export(app, p);
    }
}

fn import(app: &mut App, path: std::path::PathBuf) {
    let parsed = crate::read_palette(&path).ok();
    match (parsed, app.palette_editor.as_mut()) {
        (Some(p), Some(ed)) => {
            app.status = crate::trf!(
                "Importata «{}» ({} colori)",
                "Imported «{}» ({} colours)",
                p.name,
                p.colors.len()
            );
            ed.load(p);
        }
        _ => {
            app.status = crate::trf!(
                "Nessun colore trovato in {}",
                "No colours found in {}",
                path.display()
            )
        }
    }
}

fn export(app: &mut App, path: std::path::PathBuf) {
    let Some(ed) = app.palette_editor.as_ref() else {
        return;
    };
    app.status = match crate::write_palette(&ed.working, &path) {
        Ok(()) => crate::trf!(
            "Palette esportata in {}",
            "Palette exported to {}",
            path.display()
        ),
        Err(e) => crate::trf!("Esportazione non riuscita: {e}", "Export failed: {e}"),
    };
}

fn save(app: &mut App) {
    let Some(ed) = app.palette_editor.as_mut() else {
        return;
    };
    if ed.working.name.trim().is_empty() {
        ed.working.name = t("Senza nome", "Untitled").into();
    }
    if ed.working.category.is_none() || ed.working.category.as_deref() == Some("Built-in") {
        ed.working.category = Some(t("Personali", "Custom").into());
    }
    let p = ed.working.clone();
    app.save_to_library(p);
}
