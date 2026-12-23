//! Left panel. «Catena»: the processing steps in pipeline order, each with an on/off
//! switch; click one to open it in the inspector, drag effects to reorder them (across
//! the render step to move them before or after the dither). «Look»: thumbnails of the
//! open image with starting styles, saved looks and favourite algorithms.

use crate::i18n::t;
use crate::theme::{self, Accent};
use crate::{catalog, ui_effects, widgets, App, DialogTab, Tool};
use dither_core::{Mode, Settings, Stage};
use eframe::egui::{self, Color32, RichText, Sense, Stroke, Vec2};

const WIDTH: f32 = 264.0;
const PAD: f32 = 12.0;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum LeftTab {
    #[default]
    Chain,
    Looks,
}

pub fn panel(app: &mut App, ui: &mut egui::Ui) {
    let frame = egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(Stroke::new(1.0, theme::BORDER));
    egui::Panel::left("chain")
        .exact_size(WIDTH)
        .resizable(false)
        .frame(frame)
        .show(ui, |ui| {
            let full = ui.max_rect();
            let head = egui::Rect::from_min_size(full.min, Vec2::new(full.width(), 48.0));
            let foot =
                egui::Rect::from_min_max(egui::pos2(full.left(), full.bottom() - 48.0), full.max);
            let body = egui::Rect::from_min_max(head.left_bottom(), foot.right_top());

            let mut hui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(head.shrink2(Vec2::new(PAD, 0.0)))
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            widgets::segmented(
                &mut hui,
                &mut app.left_tab,
                &[
                    (LeftTab::Chain, t("Catena", "Chain")),
                    (LeftTab::Looks, "Look"),
                ],
            );
            ui.painter().hline(
                full.x_range(),
                head.bottom(),
                Stroke::new(1.0, theme::BORDER),
            );

            let mut bui = ui.new_child(egui::UiBuilder::new().max_rect(body));
            let tab = app.left_tab;
            contents(app, &mut bui, tab);

            ui.painter()
                .hline(full.x_range(), foot.top(), Stroke::new(1.0, theme::BORDER));
            let mut fui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(foot.shrink2(Vec2::new(PAD, 0.0)))
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            utilities(app, &mut fui);
        });
}

/// The chain or the looks, scrolling; also shown in the phone layout's sheet.
pub fn contents(app: &mut App, ui: &mut egui::Ui, tab: LeftTab) {
    egui::ScrollArea::vertical()
        .id_salt(tab as u8)
        .auto_shrink(false)
        .show(ui, |ui| {
            egui::Frame::new()
                .inner_margin(egui::Margin::same(PAD as i8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    match tab {
                        LeftTab::Chain => chain(app, ui),
                        LeftTab::Looks => looks(app, ui),
                    }
                });
        });
}

/// Palette editor, batch and settings: they open windows, so they live at the bottom.
fn utilities(app: &mut App, ui: &mut egui::Ui) {
    ui.spacing_mut().item_spacing.x = 4.0;
    let small = |ui: &mut egui::Ui, text: &str| {
        ui.add(
            egui::Button::new(RichText::new(text).size(12.0).color(theme::TEXT_2))
                .fill(Color32::TRANSPARENT)
                .min_size(Vec2::new(0.0, 30.0))
                .corner_radius(7),
        )
    };
    if small(ui, "▦ Palette")
        .on_hover_text(t("Editor e libreria palette", "Palette editor and library"))
        .clicked()
    {
        app.palette_editor = Some(crate::palette_editor::PaletteEditor::new(
            &app.settings.palette,
        ));
    }
    if small(ui, "⧉ Batch")
        .on_hover_text(t("Elabora una cartella", "Process a folder"))
        .clicked()
    {
        app.show_dialog = true;
        app.dialog_tab = DialogTab::Batch;
    }
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if small(ui, "⚙")
            .on_hover_text(t("Impostazioni", "Settings"))
            .clicked()
        {
            app.show_settings = true;
        }
    });
}

// ---------------------------------------------------------------------------------------
// Chain

/// One step card. `on` is None for steps that can't be switched off.
struct Step<'a> {
    glyph: &'a str,
    title: &'a str,
    summary: String,
    on: Option<&'a mut bool>,
    selected: bool,
    draggable: bool,
    /// Width kept free at the right (for the palette swatches).
    trailing: f32,
}

struct StepResponse {
    resp: egui::Response,
    toggled: bool,
}

fn step(ui: &mut egui::Ui, accent: Accent, s: Step) -> StepResponse {
    let sense = if s.draggable {
        Sense::click_and_drag()
    } else {
        Sense::click()
    };
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(
            ui.available_width(),
            if theme::touch() { 52.0 } else { 44.0 },
        ),
        sense,
    );
    let active = s.on.as_deref().is_none_or(|v| *v);
    let p = ui.painter();
    let (bg, bd) = if s.selected {
        (accent.soft, accent.base)
    } else if resp.hovered() {
        (theme::HOVER, theme::BORDER_STRONG)
    } else {
        (theme::CONTROL, theme::BORDER)
    };
    p.rect(
        rect,
        8.0,
        bg,
        Stroke::new(1.0, bd),
        egui::StrokeKind::Inside,
    );
    let fg = if active {
        theme::TEXT
    } else {
        theme::TEXT_FAINT
    };
    p.text(
        egui::pos2(rect.left() + 18.0, rect.center().y),
        egui::Align2::CENTER_CENTER,
        s.glyph,
        egui::FontId::proportional(14.0),
        if active && s.selected {
            accent.text
        } else if active {
            theme::TEXT_2
        } else {
            theme::TEXT_FAINT
        },
    );
    let text_w = rect.width() - 36.0 - if s.on.is_some() { 52.0 } else { 8.0 } - s.trailing;
    let clip = egui::Rect::from_min_size(
        egui::pos2(rect.left() + 36.0, rect.top()),
        Vec2::new(text_w, rect.height()),
    );
    let pc = p.with_clip_rect(clip);
    pc.text(
        egui::pos2(clip.left(), rect.center().y - 8.0),
        egui::Align2::LEFT_CENTER,
        s.title,
        egui::FontId::new(13.0, theme::strong()),
        fg,
    );
    pc.text(
        egui::pos2(clip.left(), rect.center().y + 9.0),
        egui::Align2::LEFT_CENTER,
        if active {
            s.summary
        } else {
            t("spento", "off").to_string()
        },
        egui::FontId::proportional(11.5),
        theme::TEXT_MUTED,
    );
    let mut toggled = false;
    if let Some(on) = s.on {
        let tr = egui::Rect::from_center_size(
            egui::pos2(rect.right() - 26.0, rect.center().y),
            if theme::touch() {
                Vec2::new(48.0, 44.0)
            } else {
                Vec2::new(32.0, 18.0)
            },
        );
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(tr));
        toggled = widgets::toggle(&mut c, accent, on)
            .on_hover_text(t(
                "Accendi o spegni questo passo (le impostazioni restano)",
                "Turn this step on or off (its settings are kept)",
            ))
            .changed();
    }
    let resp = resp.on_hover_cursor(if s.draggable {
        egui::CursorIcon::Grab
    } else {
        egui::CursorIcon::PointingHand
    });
    StepResponse { resp, toggled }
}

/// The thin line that links two steps.
fn link(ui: &mut egui::Ui) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 8.0), Sense::hover());
    ui.painter().vline(
        r.left() + 18.0,
        r.y_range(),
        Stroke::new(1.5, theme::BORDER_STRONG),
    );
}

fn caption(ui: &mut egui::Ui, text: &str) {
    ui.label(
        RichText::new(text.to_uppercase())
            .size(10.5)
            .color(theme::TEXT_FAINT)
            .extra_letter_spacing(0.6),
    );
    ui.add_space(2.0);
}

/// Open `section` in the inspector, switching tool first if needed.
fn open(app: &mut App, ctx: &egui::Context, tool: Option<Tool>, section: &str) {
    if let Some(tool) = tool {
        if app.tool() != tool {
            app.set_tool(tool);
        }
    } else if app.light_focus {
        // Sections shared by every tool: leave the Light tool only if it hides them.
        app.light_focus = false;
    }
    app.selected_effect = None;
    widgets::focus_section(ctx, section);
}

fn render_info(s: &Settings) -> (&'static str, &'static str, String) {
    match s.mode {
        Mode::Dither => {
            let (_, label) = catalog::identify(&s.algorithm);
            let woodcut = matches!(s.algorithm, dither_core::Algorithm::Woodcut { .. });
            let scale = if s.scale > 1 {
                format!(" · {}×", s.scale)
            } else {
                String::new()
            };
            if woodcut {
                ("≋", t("Incisione", "Woodcut"), format!("{label}{scale}"))
            } else {
                ("▚", t("Algoritmo", "Algorithm"), format!("{label}{scale}"))
            }
        }
        Mode::Ascii => ("A#", "ASCII", t("caratteri", "characters").into()),
        Mode::Shapes => (
            "◆",
            t("Forme", "Shapes"),
            crate::trf!("{} fasce", "{} bands", s.shapes.bands.len()),
        ),
        Mode::Clean => (
            "○",
            t("Nessun dithering", "No dithering"),
            t("resa pulita", "clean render").into(),
        ),
    }
}

fn render_section(mode: Mode) -> &'static str {
    match mode {
        Mode::Dither => "sec-alg",
        Mode::Ascii => "sec-ascii",
        Mode::Shapes => "sec-shapes",
        Mode::Clean => "sec-light",
    }
}

fn chain(app: &mut App, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let accent = app.accent;
    ui.spacing_mut().item_spacing.y = 0.0;

    caption(ui, t("Dall'immagine…", "From the image…"));
    // Rows of effects (index, stage, rect), for dragging.
    let mut rows: Vec<(usize, Stage, egui::Rect)> = Vec::new();
    let mut render_rect = egui::Rect::NOTHING;

    // 1. Adjustments.
    let adj = &app.settings.adjustments;
    let changed = adj != &dither_core::Adjustments::default();
    let mut on = !app.settings.bypass.adjustments;
    let r = step(
        ui,
        accent,
        Step {
            glyph: "◐",
            title: t("Regolazioni", "Adjustments"),
            summary: if changed {
                t("modificate", "changed").into()
            } else {
                t("nessuna modifica", "no changes").into()
            },
            on: Some(&mut on),
            selected: false,
            draggable: false,
            trailing: 0.0,
        },
    );
    app.settings.bypass.adjustments = !on;
    if r.resp.clicked() && !r.toggled {
        open(app, &ctx, None, "sec-adj");
    }

    let light_step = |app: &mut App, ui: &mut egui::Ui| {
        let n = app.settings.light.layers.len();
        let mut on = !app.settings.bypass.light;
        link(ui);
        let r = step(
            ui,
            accent,
            Step {
                glyph: "✷",
                title: t("Luce", "Light"),
                summary: crate::trf!("{n} livelli", "{n} layers"),
                on: Some(&mut on),
                selected: app.tool() == Tool::Light,
                draggable: false,
                trailing: 0.0,
            },
        );
        app.settings.bypass.light = !on;
        if r.resp.clicked() && !r.toggled {
            open(app, &ctx, Some(Tool::Light), "sec-light");
        }
    };
    let has_light = !app.settings.light.layers.is_empty();
    if has_light && app.settings.light.stage == Stage::Before {
        light_step(app, ui);
    }

    effect_rows(app, ui, Stage::Before, &mut rows);

    // 2. Render: algorithm / ASCII / shapes, with its palette.
    link(ui);
    let (glyph, title, summary) = render_info(&app.settings);
    let clean = app.settings.mode == Mode::Clean;
    let mut on = !app.settings.bypass.render;
    let r = step(
        ui,
        accent,
        Step {
            glyph,
            title,
            summary,
            on: (!clean).then_some(&mut on),
            selected: false,
            draggable: false,
            trailing: 0.0,
        },
    );
    render_rect = render_rect.union(r.resp.rect);
    app.settings.bypass.render = !on;
    if r.resp.clicked() && !r.toggled {
        let tool = app.mode_tool();
        open(app, &ctx, Some(tool), render_section(app.settings.mode));
    }
    if !clean {
        link(ui);
        let n = app.settings.palette.colors.len();
        let unused = app.settings.mode == Mode::Dither && !app.settings.algorithm.uses_palette();
        let r = step(
            ui,
            accent,
            Step {
                glyph: "▦",
                title: "Palette",
                summary: if unused {
                    t("non usata dall'algoritmo", "not used by the algorithm").into()
                } else {
                    crate::trf!(
                        "{} · {n} colori",
                        "{} · {n} colours",
                        app.settings.palette.name
                    )
                },
                on: None,
                selected: false,
                draggable: false,
                trailing: app.settings.palette.colors.len().min(8) as f32 * 11.0,
            },
        );
        swatch_strip(ui, r.resp.rect, &app.settings.palette);
        if r.resp.clicked() {
            open(app, &ctx, None, "sec-pal");
        }
        render_rect = render_rect.union(r.resp.rect);
    }
    if !app.settings.remap.is_identity() {
        link(ui);
        let remap = &app.settings.remap;
        let n = remap.entries.iter().flatten().count()
            + remap.ranges.len()
            + remap.opacity.iter().filter(|&&o| o < 1.0).count();
        let mut on = !app.settings.bypass.remap;
        let r = step(
            ui,
            accent,
            Step {
                glyph: "⇄",
                title: t("Cosa sostituisce", "Replacements"),
                summary: crate::trf!("{n} regole", "{n} rules"),
                on: Some(&mut on),
                selected: false,
                draggable: false,
                trailing: 0.0,
            },
        );
        app.settings.bypass.remap = !on;
        if r.resp.clicked() && !r.toggled {
            open(app, &ctx, None, "sec-pal");
        }
    }

    if has_light && app.settings.light.stage == Stage::After {
        light_step(app, ui);
    }
    effect_rows(app, ui, Stage::After, &mut rows);

    ui.add_space(10.0);
    let add = widgets::dashed(ui, t("+ Aggiungi effetto", "+ Add effect"));
    if ui_effects::add_menu(&add, &mut app.settings.effects, &mut app.selected_effect) {
        widgets::focus_section(&ctx, "sec-fx");
    }
    ui.add_space(12.0);
    ui.label(
        RichText::new(if theme::touch() {
            t(
                "Tocca un passo per aprirlo. Tieni premuto un effetto e trascinalo per \
             cambiarne l'ordine, anche prima o dopo il dither.",
                "Tap a step to open it. Hold an effect and drag it to change its order, also \
             before or after the dither.",
            )
        } else {
            t(
                "Clic su un passo: lo apre a destra. Trascina un effetto per cambiarne \
             l'ordine, anche prima o dopo il dither.",
                "Click a step to open it on the right. Drag an effect to change its order, \
             also before or after the dither.",
            )
        })
        .size(11.0)
        .color(theme::TEXT_FAINT),
    );

    drag_effects(app, ui, &rows, render_rect);
}

/// Mini swatches at the right of the palette step.
fn swatch_strip(ui: &egui::Ui, rect: egui::Rect, pal: &dither_core::Palette) {
    let n = pal.colors.len().min(8);
    let size = 9.0;
    let mut x = rect.right() - 12.0 - n as f32 * (size + 2.0);
    for c in pal.colors.iter().take(n) {
        let r = egui::Rect::from_min_size(
            egui::pos2(x, rect.center().y - size / 2.0),
            Vec2::splat(size),
        );
        ui.painter()
            .rect_filled(r, 2.0, Color32::from_rgb(c.0, c.1, c.2));
        x += size + 2.0;
    }
}

fn effect_rows(
    app: &mut App,
    ui: &mut egui::Ui,
    stage: Stage,
    rows: &mut Vec<(usize, Stage, egui::Rect)>,
) {
    let ctx = ui.ctx().clone();
    let accent = app.accent;
    let mut remove = None;
    for i in 0..app.settings.effects.len() {
        if app.settings.effects[i].stage != stage {
            continue;
        }
        link(ui);
        let selected = app.selected_effect == Some(i);
        let dragged = app.chain_drag == Some(i);
        let l = &mut app.settings.effects[i];
        let name = ui_effects::effect_label(&l.effect);
        let summary = if stage == Stage::Before {
            t("effetto · prima del dither", "effect · before the dither")
        } else {
            t("effetto · dopo il dither", "effect · after the dither")
        };
        let r = step(
            ui,
            accent,
            Step {
                glyph: "⋮⋮",
                title: name,
                summary: summary.into(),
                on: Some(&mut l.enabled),
                selected,
                draggable: true,
                trailing: 0.0,
            },
        );
        if dragged {
            ui.painter().rect_filled(
                r.resp.rect,
                8.0,
                Color32::from_rgba_unmultiplied(15, 15, 18, 170),
            );
        }
        rows.push((i, stage, r.resp.rect));
        if widgets::picked_up(ui, &r.resp) {
            app.chain_drag = Some(i);
        }
        if r.resp.clicked() && !r.toggled {
            open(app, &ctx, None, "sec-fx");
            app.selected_effect = Some(i);
        }
        r.resp.context_menu(|ui| {
            if ui.button(t("Rimuovi effetto", "Remove effect")).clicked() {
                remove = Some(i);
            }
        });
    }
    if let Some(i) = remove {
        app.settings.effects.remove(i);
        app.selected_effect = None;
    }
}

/// While an effect is dragged: show where it would land; on release, move it.
fn drag_effects(
    app: &mut App,
    ui: &egui::Ui,
    rows: &[(usize, Stage, egui::Rect)],
    render: egui::Rect,
) {
    let Some(from) = app.chain_drag else { return };
    if from >= app.settings.effects.len() {
        app.chain_drag = None;
        return;
    }
    let Some(pos) = ui.ctx().pointer_interact_pos() else {
        return;
    };
    let stage = if pos.y < render.center().y {
        Stage::Before
    } else {
        Stage::After
    };
    let others: Vec<&(usize, Stage, egui::Rect)> = rows
        .iter()
        .filter(|(i, s, _)| *i != from && *s == stage)
        .collect();
    let k = others
        .iter()
        .filter(|(_, _, r)| r.center().y < pos.y)
        .count();
    let y = match (others.get(k), others.last()) {
        (Some((_, _, r)), _) => r.top() - 4.0,
        (None, Some((_, _, r))) => r.bottom() + 4.0,
        (None, None) if stage == Stage::Before => render.top() - 4.0,
        (None, None) => render.bottom() + 4.0,
    };
    let x = ui.max_rect().x_range();
    let accent = app.accent;
    let fg = ui.ctx().layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        egui::Id::unique("chain-drag"),
    ));
    fg.hline(x, y, Stroke::new(2.0, accent.base));
    let name = ui_effects::effect_label(&app.settings.effects[from].effect);
    let g = fg.layout_no_wrap(name.into(), egui::FontId::proportional(12.0), theme::TEXT);
    let box_ = egui::Rect::from_min_size(
        pos + Vec2::new(12.0, -12.0),
        g.size() + Vec2::new(16.0, 8.0),
    );
    fg.rect(
        box_,
        6.0,
        theme::ACTIVE,
        Stroke::new(1.0, accent.base),
        egui::StrokeKind::Inside,
    );
    fg.galley(box_.min + Vec2::new(8.0, 4.0), g, theme::TEXT);
    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);

    if ui.input(|i| i.pointer.any_released()) {
        app.chain_drag = None;
        let target = others.get(k).map(|(i, _, _)| *i);
        let effects = &mut app.settings.effects;
        let mut l = effects.remove(from);
        l.stage = stage;
        let to = match target {
            Some(t) if t > from => t - 1,
            Some(t) => t,
            None => match others.last() {
                Some((last, _, _)) => {
                    if *last > from {
                        *last
                    } else {
                        last + 1
                    }
                }
                None if stage == Stage::Before => 0,
                None => effects.len(),
            },
        };
        let to = to.min(effects.len());
        effects.insert(to, l);
        app.selected_effect = Some(to);
    }
}

// ---------------------------------------------------------------------------------------
// Looks

const CARD_GAP: f32 = 8.0;

enum Pick {
    Look(Box<Settings>, String),
    Algorithm(dither_core::Algorithm),
    Delete(usize),
}

fn looks(app: &mut App, ui: &mut egui::Ui) {
    let Some(src) = app.source.as_ref().map(|s| (s.preview.clone(), s.factor)) else {
        ui.label(
            RichText::new(t(
                "Apri un'immagine: qui vedrai la tua foto con ogni look.",
                "Open an image to see your photo with every look.",
            ))
            .color(theme::TEXT_MUTED),
        );
        return;
    };
    let ctx = ui.ctx().clone();
    // Phones: the looks first, saving at the end.
    if !theme::touch() {
        save_button(app, ui);
        ui.add_space(10.0);
    }

    // Favourite algorithms on the current settings (no effects, like the algorithm browser).
    let entries = catalog::entries();
    let favs: Vec<(String, Settings)> = app
        .prefs
        .favorite_algorithms
        .iter()
        .filter_map(|k| entries.iter().find(|e| crate::ui_algo::entry_key(e) == *k))
        .map(|e| {
            let mut s = Settings {
                adjustments: app.settings.adjustments.clone(),
                palette: app.settings.palette.clone(),
                metric: app.settings.metric,
                scale: app.settings.scale,
                ..Settings::default()
            };
            s.algorithm = catalog::switch(&app.settings.algorithm, &e.algorithm);
            (e.label.to_string(), s)
        })
        .collect();
    let fav_hashes: Vec<u64> = favs
        .iter()
        .map(|(_, s)| crate::looks::settings_hash(s))
        .collect();

    let mut wanted: Vec<(u64, &Settings)> = Vec::new();
    wanted.extend(app.looks.user.iter().map(|l| (l.hash, &l.settings)));
    wanted.extend(fav_hashes.iter().copied().zip(favs.iter().map(|f| &f.1)));
    wanted.extend(app.looks.builtin.iter().map(|l| (l.hash, &l.settings)));
    let wanted: Vec<(u64, Settings)> = wanted.into_iter().map(|(h, s)| (h, s.clone())).collect();
    let refs: Vec<(u64, &Settings)> = wanted.iter().map(|(h, s)| (*h, s)).collect();
    app.looks.render(&ctx, &src.0, src.1, &refs);

    let accent = app.accent;
    let current = |s: &Settings| *s == app.settings;
    let mut pick = None;
    if !app.looks.user.is_empty() {
        caption(ui, t("I miei look", "My looks"));
        let items: Vec<Card> = app
            .looks
            .user
            .iter()
            .map(|l| Card {
                name: &l.name,
                hash: l.hash,
                on: current(&l.settings),
            })
            .collect();
        if let Some((i, delete)) = grid(ui, accent, &app.looks, &items, true) {
            let l = &app.looks.user[i];
            pick = Some(if delete {
                Pick::Delete(i)
            } else {
                Pick::Look(Box::new(l.settings.clone()), l.name.clone())
            });
        }
        ui.add_space(10.0);
    }
    if !favs.is_empty() {
        caption(ui, t("Algoritmi preferiti", "Favourite algorithms"));
        let items: Vec<Card> = favs
            .iter()
            .zip(&fav_hashes)
            .map(|((name, s), h)| Card {
                name,
                hash: *h,
                on: app.settings.mode == Mode::Dither && s.algorithm == app.settings.algorithm,
            })
            .collect();
        if let Some((i, _)) = grid(ui, accent, &app.looks, &items, false) {
            pick = Some(Pick::Algorithm(favs[i].1.algorithm.clone()));
        }
        ui.add_space(10.0);
    }
    caption(ui, t("Stili di partenza", "Starting styles"));
    let items: Vec<Card> = app
        .looks
        .builtin
        .iter()
        .map(|l| Card {
            name: &l.name,
            hash: l.hash,
            on: current(&l.settings),
        })
        .collect();
    if let Some((i, _)) = grid(ui, accent, &app.looks, &items, false) {
        let l = &app.looks.builtin[i];
        pick = Some(Pick::Look(Box::new(l.settings.clone()), l.name.clone()));
    }
    ui.add_space(8.0);
    ui.label(
        RichText::new(if theme::touch() {
            t(
                "Tocca un look per applicarlo; tieni premuto uno dei tuoi per eliminarlo.",
                "Tap a look to apply it; hold one of yours to delete it.",
            )
        } else {
            t(
                "Clic: applica il look (Ctrl+Z per tornare indietro). Le stelle nel browser \
             degli algoritmi aggiungono i preferiti.",
                "Click to apply a look (Ctrl+Z to go back). Stars in the algorithm browser add \
             favourites.",
            )
        })
        .size(11.0)
        .color(theme::TEXT_FAINT),
    );

    if theme::touch() {
        ui.add_space(8.0);
        save_button(app, ui);
    }

    match pick {
        Some(Pick::Look(s, name)) => {
            app.settings = *s;
            app.preset_name = Some(name);
            app.selected_effect = None;
            app.light_focus = false;
        }
        Some(Pick::Algorithm(a)) => {
            app.settings.mode = Mode::Dither;
            app.settings.bypass.render = false;
            app.settings.algorithm = a;
            app.light_focus = false;
        }
        Some(Pick::Delete(i)) => {
            let name = app.looks.user[i].name.clone();
            app.looks.delete(i);
            app.status = crate::trf!("Look «{name}» eliminato", "Look «{name}» deleted");
        }
        None => {}
    }
}

struct Card<'a> {
    name: &'a str,
    hash: u64,
    on: bool,
}

/// Grid of look cards. Returns the clicked card, and whether "delete" was
/// picked from its menu (only with `deletable`).
fn grid(
    ui: &mut egui::Ui,
    accent: Accent,
    looks: &crate::looks::Looks,
    items: &[Card],
    deletable: bool,
) -> Option<(usize, bool)> {
    // Two per row in the side panel, more on phones, where the photo is right above.
    let cols = if theme::touch() {
        ((ui.available_width() / 104.0) as usize).max(2)
    } else {
        2
    };
    let w = ((ui.available_width() + CARD_GAP) / cols as f32 - CARD_GAP).floor();
    let th = (w * crate::ui_algo::THUMB_H as f32 / crate::ui_algo::THUMB_W as f32).round();
    let mut out = None;
    for (row, pair) in items.chunks(cols).enumerate() {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = CARD_GAP;
            for (j, c) in pair.iter().enumerate() {
                let i = row * cols + j;
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, th + 24.0), Sense::click());
                let img = egui::Rect::from_min_size(rect.min, Vec2::new(w, th));
                let p = ui.painter();
                match looks.thumb(c.hash) {
                    Some(tex) => {
                        p.image(
                            tex.id(),
                            img,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    }
                    None => {
                        p.rect_filled(img, 6.0, theme::APP_BG);
                        p.text(
                            img.center(),
                            egui::Align2::CENTER_CENTER,
                            "…",
                            egui::FontId::proportional(14.0),
                            theme::TEXT_FAINT,
                        );
                    }
                }
                let border = if c.on {
                    Stroke::new(2.0, accent.base)
                } else if resp.hovered() {
                    Stroke::new(1.0, theme::TEXT_MUTED)
                } else {
                    Stroke::new(1.0, theme::BORDER)
                };
                p.rect_stroke(img, 6.0, border, egui::StrokeKind::Inside);
                let label =
                    egui::Rect::from_min_max(egui::pos2(rect.left(), img.bottom()), rect.max);
                p.with_clip_rect(label).text(
                    egui::pos2(label.left() + 2.0, label.center().y),
                    egui::Align2::LEFT_CENTER,
                    c.name,
                    egui::FontId::proportional(11.5),
                    if c.on { accent.text } else { theme::TEXT_2 },
                );
                let resp = resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(c.name);
                if resp.clicked() {
                    out = Some((i, false));
                }
                if deletable {
                    resp.context_menu(|ui| {
                        if ui.button(t("Elimina look", "Delete look")).clicked() {
                            out = Some((i, true));
                        }
                    });
                }
            }
        });
        ui.add_space(CARD_GAP);
    }
    out
}

/// "Save current look" with a name field in a pop-up.
fn save_button(app: &mut App, ui: &mut egui::Ui) {
    let add = widgets::dashed(ui, t("+ Salva il look attuale", "+ Save the current look"));
    let id = ui.make_persistent_id("look-name");
    egui::Popup::menu(&add)
        .width(220.0)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            let mut name: String = ui
                .data_mut(|d| d.get_temp(id))
                .unwrap_or_else(|| app.preset_name.clone().unwrap_or_default());
            ui.label(RichText::new(t("Nome del look", "Look name")).color(theme::TEXT_MUTED));
            let r = ui.add(egui::TextEdit::singleline(&mut name).desired_width(f32::INFINITY));
            if !r.has_focus() && name.is_empty() {
                r.request_focus();
            }
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let ok = ui
                .add_enabled(
                    !name.trim().is_empty(),
                    egui::Button::new(t("Salva", "Save")),
                )
                .clicked();
            if (ok || enter) && !name.trim().is_empty() {
                let n = name.trim().to_string();
                app.status = match app.looks.save(&n, &app.settings) {
                    Ok(()) => {
                        app.preset_name = Some(n.clone());
                        crate::trf!("Look «{n}» salvato", "Look «{n}» saved")
                    }
                    Err(e) => crate::trf!(
                        "Impossibile salvare il look: {e}",
                        "Can't save the look: {e}"
                    ),
                };
                name.clear();
                ui.close();
            }
            ui.data_mut(|d| d.insert_temp(id, name));
        });
}
