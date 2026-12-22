//! Every action of the app as one list: the menus in the top bar and the command
//! palette (Ctrl+K) both run from it.

use crate::catalog;
use crate::i18n::t;
use crate::{theme, App, Compare, DialogTab, PreviewQuality, Tool};
use dither_core::effects::{Effect, Layer};
use eframe::egui::{self, Color32, Key, KeyboardShortcut, Modifiers, RichText, Stroke, Vec2};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cmd {
    New,
    OpenImage,
    OpenVideo,
    OpenProject,
    SaveProject,
    SaveProjectAs,
    ImportExternal,
    LoadPreset,
    SavePreset,
    Export,
    ExportLut,
    Batch,
    PaletteEditor,
    Settings,
    Undo,
    Redo,
    ResetAll,
    Tool(Tool),
    Compare(Compare),
    ZoomFit,
    Zoom100,
    Quality(PreviewQuality),
    ChooseAlgorithm,
    /// Index in `Effect::all()`.
    AddEffect(usize),
    /// Index in `catalog::entries()`.
    Algorithm(usize),
}

pub struct Item {
    pub cmd: Cmd,
    pub label: String,
    pub group: &'static str,
    pub shortcut: &'static str,
}

fn item(cmd: Cmd, group: &'static str, label: impl Into<String>) -> Item {
    Item {
        cmd,
        label: label.into(),
        group,
        shortcut: KEYS.iter().find(|k| k.0 == cmd).map_or("", |k| k.2),
    }
}

const CTRL: Modifiers = Modifiers::COMMAND;
const CTRL_SHIFT: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

/// Keyboard shortcuts, the ones with more modifiers first (Ctrl+Z also matches
/// Ctrl+Shift+Z). The first one of a command is shown in the menus.
const KEYS: [(Cmd, KeyboardShortcut, &str); 7] = [
    (
        Cmd::SaveProjectAs,
        KeyboardShortcut::new(CTRL_SHIFT, Key::S),
        "Ctrl+Shift+S",
    ),
    (
        Cmd::Redo,
        KeyboardShortcut::new(CTRL_SHIFT, Key::Z),
        "Ctrl+Shift+Z",
    ),
    (Cmd::Redo, KeyboardShortcut::new(CTRL, Key::Y), "Ctrl+Y"),
    (
        Cmd::SaveProject,
        KeyboardShortcut::new(CTRL, Key::S),
        "Ctrl+S",
    ),
    (Cmd::Undo, KeyboardShortcut::new(CTRL, Key::Z), "Ctrl+Z"),
    (
        Cmd::OpenImage,
        KeyboardShortcut::new(CTRL, Key::O),
        "Ctrl+O",
    ),
    (Cmd::Export, KeyboardShortcut::new(CTRL, Key::E), "Ctrl+E"),
];

/// Run the commands whose shortcut was pressed; Ctrl+K toggles the command palette.
pub fn shortcuts(app: &mut App, ctx: &egui::Context) {
    if ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(CTRL, Key::K))) {
        app.palette.toggle();
    }
    for (cmd, key, _) in KEYS {
        if ctx.input_mut(|i| i.consume_shortcut(&key)) && enabled(app, cmd) {
            run(app, cmd);
        }
    }
}

/// All commands, in menu order.
pub fn all() -> Vec<Item> {
    let file = t("File", "File");
    let edit = t("Modifica", "Edit");
    let view = t("Vista", "View");
    let tool = t("Strumento", "Tool");
    let fx = t("Aggiungi effetto", "Add effect");
    let alg = t("Algoritmo", "Algorithm");
    let mut v = vec![
        item(Cmd::New, file, t("Nuovo progetto", "New project")),
        item(Cmd::OpenImage, file, t("Apri immagine…", "Open image…")),
        item(Cmd::OpenVideo, file, t("Apri video…", "Open video…")),
        item(Cmd::OpenProject, file, t("Apri progetto…", "Open project…")),
        item(Cmd::SaveProject, file, t("Salva progetto", "Save project")),
        item(
            Cmd::SaveProjectAs,
            file,
            t("Salva progetto con nome…", "Save project as…"),
        ),
        item(
            Cmd::ImportExternal,
            file,
            t("Importa preset esterno…", "Import external preset…"),
        ),
        item(Cmd::Export, file, t("Esporta…", "Export…")),
        item(
            Cmd::ExportLut,
            file,
            t(
                "Esporta mappatura colori come LUT…",
                "Export colour mapping as LUT…",
            ),
        ),
        item(
            Cmd::Batch,
            file,
            t("Elabora una cartella…", "Process a folder…"),
        ),
        item(Cmd::Undo, edit, t("Annulla", "Undo")),
        item(Cmd::Redo, edit, t("Ripeti", "Redo")),
        item(Cmd::LoadPreset, edit, t("Carica preset…", "Load preset…")),
        item(Cmd::SavePreset, edit, t("Salva preset…", "Save preset…")),
        item(Cmd::ResetAll, edit, t("Ripristina tutto", "Reset all")),
        item(
            Cmd::PaletteEditor,
            edit,
            t("Editor palette…", "Palette editor…"),
        ),
        item(Cmd::Settings, edit, t("Impostazioni…", "Settings…")),
        item(Cmd::Compare(Compare::Split), view, t("Diviso", "Split")),
        item(
            Cmd::Compare(Compare::Original),
            view,
            t("Originale", "Original"),
        ),
        item(
            Cmd::Compare(Compare::Result),
            view,
            t("Risultato", "Result"),
        ),
        item(
            Cmd::ZoomFit,
            view,
            t("Adatta alla finestra", "Fit to window"),
        ),
        item(Cmd::Zoom100, view, t("Zoom 100%", "Zoom 100%")),
        item(
            Cmd::Quality(PreviewQuality::Low),
            view,
            t("Qualità anteprima: bassa", "Preview quality: low"),
        ),
        item(
            Cmd::Quality(PreviewQuality::Medium),
            view,
            t("Qualità anteprima: media", "Preview quality: medium"),
        ),
        item(
            Cmd::Quality(PreviewQuality::Full),
            view,
            t("Qualità anteprima: piena", "Preview quality: full"),
        ),
        item(Cmd::Tool(Tool::Dither), tool, "Dither"),
        item(Cmd::Tool(Tool::Ascii), tool, "ASCII"),
        item(Cmd::Tool(Tool::Shapes), tool, t("Forme", "Shapes")),
        item(Cmd::Tool(Tool::Woodcut), tool, t("Incisione", "Woodcut")),
        item(Cmd::Tool(Tool::Light), tool, t("Luce", "Light")),
        item(
            Cmd::ChooseAlgorithm,
            alg,
            t("Scegli algoritmo…", "Choose algorithm…"),
        ),
    ];
    for (i, e) in Effect::all().iter().enumerate() {
        v.push(item(
            Cmd::AddEffect(i),
            fx,
            crate::ui_effects::effect_label(e),
        ));
    }
    for (i, e) in catalog::entries().iter().enumerate() {
        v.push(item(Cmd::Algorithm(i), alg, e.label));
    }
    v
}

/// Whether the command can run now.
pub fn enabled(app: &App, cmd: Cmd) -> bool {
    match cmd {
        Cmd::Undo => app.history.can_undo(),
        Cmd::Redo => app.history.can_redo(),
        Cmd::Export => app.source.is_some(),
        _ => true,
    }
}

pub fn run(app: &mut App, cmd: Cmd) {
    log::debug!("command: {cmd:?}");
    match cmd {
        Cmd::New => app.new_project(),
        Cmd::OpenImage => app.open_image(),
        Cmd::OpenVideo => app.open_video_dialog(),
        Cmd::OpenProject => app.open_project_dialog(),
        Cmd::SaveProject => app.save_project(false),
        Cmd::SaveProjectAs => app.save_project(true),
        Cmd::ImportExternal => app.import_external_dialog(),
        Cmd::LoadPreset => app.load_preset(),
        Cmd::SavePreset => app.save_preset(),
        Cmd::Export => {
            app.show_dialog = true;
            app.dialog_tab = DialogTab::Export;
        }
        Cmd::ExportLut => app.export_mapping_lut(),
        Cmd::Batch => {
            app.show_dialog = true;
            app.dialog_tab = DialogTab::Batch;
        }
        Cmd::PaletteEditor => {
            app.palette_editor = Some(crate::palette_editor::PaletteEditor::new(
                &app.settings.palette,
            ));
        }
        Cmd::Settings => app.show_settings = true,
        Cmd::Undo => app.undo(),
        Cmd::Redo => app.redo(),
        Cmd::ResetAll => {
            app.settings = dither_core::Settings::default();
            app.preset_name = None;
        }
        Cmd::Tool(t) => app.set_tool(t),
        Cmd::Compare(c) => app.compare = c,
        Cmd::ZoomFit => app.zoom = None,
        Cmd::Zoom100 => app.zoom = Some(1.0),
        Cmd::Quality(q) => {
            if app.quality != q {
                app.quality = q;
                app.rebuild_preview_source();
                app.request();
            }
        }
        Cmd::ChooseAlgorithm => {
            if !matches!(app.tool(), Tool::Dither | Tool::Woodcut) {
                app.set_tool(Tool::Dither);
            }
            let anchor = app.inspector_left_top;
            crate::ui_algo::open(app, anchor);
        }
        Cmd::AddEffect(i) => {
            if let Some(e) = Effect::all().into_iter().nth(i) {
                app.settings.effects.push(Layer::new(e));
                app.selected_effect = Some(app.settings.effects.len() - 1);
            }
        }
        Cmd::Algorithm(i) => {
            if let Some(e) = catalog::entries().into_iter().nth(i) {
                if e.fam == catalog::Fam::Woodcut {
                    app.set_tool(Tool::Woodcut);
                } else {
                    app.set_tool(Tool::Dither);
                }
                app.settings.algorithm = catalog::switch(&app.settings.algorithm, &e.algorithm);
            }
        }
    }
}

/// A dropdown menu in the top bar with the commands of one group.
pub fn menu(app: &mut App, ui: &mut egui::Ui, title: &str, items: &[Item]) {
    let r = ui.add(
        egui::Button::new(RichText::new(title).color(theme::TEXT_2))
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::NONE)
            .min_size(Vec2::new(0.0, 30.0)),
    );
    let mut picked = None;
    egui::Popup::menu(&r).width(300.0).show(|ui| {
        picked = menu_items(app, ui, title, items);
    });
    if let Some(c) = picked {
        run(app, c);
    }
}

/// Every menu in one list with finger-sized rows (phone layout). Returns the pick.
pub fn phone_menu(app: &mut App, ui: &mut egui::Ui) -> Option<Cmd> {
    let items = all();
    let mut picked = None;
    for title in [t("File", "File"), t("Modifica", "Edit"), t("Vista", "View")] {
        crate::widgets::overline(ui, title);
        for it in items.iter().filter(|it| it.group == title) {
            // On the top bar already.
            if matches!(it.cmd, Cmd::Undo | Cmd::Redo | Cmd::Compare(_)) {
                continue;
            }
            let on = matches!(it.cmd, Cmd::Quality(q) if app.quality == q);
            let enabled = enabled(app, it.cmd);
            let (rect, r) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), egui::Sense::click());
            if on || (enabled && r.is_pointer_button_down_on()) {
                ui.painter().rect_filled(rect, 8.0, theme::ACTIVE);
            }
            ui.painter().text(
                rect.left_center() + Vec2::new(8.0, 0.0),
                egui::Align2::LEFT_CENTER,
                &it.label,
                egui::FontId::proportional(14.0),
                if enabled {
                    theme::TEXT
                } else {
                    theme::TEXT_FAINT.gamma_multiply(0.6)
                },
            );
            if enabled && r.clicked() {
                picked = Some(it.cmd);
            }
        }
        ui.add_space(6.0);
    }
    crate::widgets::overline(ui, t("Altro", "More"));
    if ui
        .add(
            egui::Button::new(t("⌕  Cerca un comando…", "⌕  Search commands…"))
                .min_size(Vec2::new(ui.available_width(), 44.0)),
        )
        .clicked()
    {
        app.menu_open = false;
        app.palette.toggle();
    }
    picked
}

fn menu_items(app: &App, ui: &mut egui::Ui, title: &str, items: &[Item]) -> Option<Cmd> {
    let mut picked = None;
    let mut first = true;
    for it in items.iter().filter(|it| it.group == title) {
        if !first && starts_block(it.cmd) {
            ui.separator();
        }
        first = false;
        let b = egui::Button::new(it.label.as_str())
            .shortcut_text(it.shortcut)
            .selected(match it.cmd {
                Cmd::Compare(c) => app.compare == c,
                Cmd::Quality(q) => app.quality == q,
                _ => false,
            })
            .min_size(Vec2::new(ui.available_width(), 26.0));
        if ui.add_enabled(enabled(app, it.cmd), b).clicked() {
            picked = Some(it.cmd);
        }
    }
    picked
}

/// Commands that begin a new block in their menu (a rule is drawn above them).
fn starts_block(cmd: Cmd) -> bool {
    matches!(
        cmd,
        Cmd::SaveProject
            | Cmd::ImportExternal
            | Cmd::LoadPreset
            | Cmd::ResetAll
            | Cmd::ZoomFit
            | Cmd::Quality(PreviewQuality::Low)
    )
}

/// State of the command palette.
#[derive(Default)]
pub struct Palette {
    pub open: bool,
    query: String,
    selected: usize,
    focus: bool,
}

impl Palette {
    pub fn toggle(&mut self) {
        self.open = !self.open;
        self.query.clear();
        self.selected = 0;
        self.focus = true;
    }
}

/// Score of `query` against a command, or None if it doesn't match: every word must
/// be found in the label or the group; matches at the start of the label rank first.
pub fn score(query: &str, it: &Item) -> Option<u32> {
    let label = crate::i18n::fold(&it.label);
    let hay = format!("{label} {}", crate::i18n::fold(it.group));
    let mut s = 0;
    for w in crate::i18n::fold(query).split_whitespace() {
        let pos = hay.find(w)?;
        s += if pos == 0 {
            0
        } else if label.contains(&format!(" {w}")) || pos < label.len() {
            1
        } else {
            3
        };
    }
    Some(s)
}

/// Ctrl+K: search every command and run it from the keyboard.
pub fn palette_window(app: &mut App, ctx: &egui::Context) {
    if !app.palette.open {
        return;
    }
    let items = all();
    let q = app.palette.query.trim().to_string();
    let mut hits: Vec<(u32, usize)> = items
        .iter()
        .enumerate()
        .filter(|(_, it)| enabled(app, it.cmd))
        .filter_map(|(i, it)| {
            if q.is_empty() {
                // Without a query, only the main commands (not every effect and algorithm).
                (!matches!(it.cmd, Cmd::AddEffect(_) | Cmd::Algorithm(_))).then_some((0, i))
            } else {
                score(&q, it).map(|s| (s, i))
            }
        })
        .collect();
    hits.sort_by_key(|h| h.0);
    let n = hits.len();
    let (up, down, enter, esc) = ctx.input(|i| {
        (
            i.key_pressed(egui::Key::ArrowUp),
            i.key_pressed(egui::Key::ArrowDown),
            i.key_pressed(egui::Key::Enter),
            i.key_pressed(egui::Key::Escape),
        )
    });
    if down && n > 0 {
        app.palette.selected = (app.palette.selected + 1) % n;
    }
    if up && n > 0 {
        app.palette.selected = (app.palette.selected + n - 1) % n;
    }
    app.palette.selected = app.palette.selected.min(n.saturating_sub(1));
    let mut run_cmd = None;
    if enter {
        run_cmd = hits.get(app.palette.selected).map(|h| items[h.1].cmd);
    }
    let screen = ctx.content_rect();
    let w = 560.0f32.min(screen.width() - 16.0);
    let area = egui::Area::new(egui::Id::unique("command-palette"))
        .order(egui::Order::Foreground)
        .fixed_pos(egui::pos2(screen.center().x - w / 2.0, screen.top() + 72.0))
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(theme::PANEL)
                .stroke(Stroke::new(1.0, theme::BORDER_STRONG))
                .corner_radius(12)
                .shadow(egui::epaint::Shadow {
                    offset: [0, 16],
                    blur: 48,
                    spread: 0,
                    color: Color32::from_black_alpha(150),
                })
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.set_width(w - 20.0);
                    let before = app.palette.query.clone();
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut app.palette.query)
                            .hint_text(t(
                                "Cerca comandi, effetti, algoritmi…",
                                "Search commands, effects, algorithms…",
                            ))
                            .desired_width(f32::INFINITY)
                            .align(egui::Align2::LEFT_CENTER)
                            .margin(egui::Margin::symmetric(10, 8)),
                    );
                    if app.palette.query != before {
                        app.palette.selected = 0;
                    }
                    if app.palette.focus {
                        r.request_focus();
                        app.palette.focus = false;
                    }
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .max_height(360.0)
                        .show(ui, |ui| {
                            if hits.is_empty() {
                                ui.label(
                                    RichText::new(t(
                                        "Nessun comando trovato.",
                                        "No command found.",
                                    ))
                                    .color(theme::TEXT_MUTED),
                                );
                            }
                            for (row, (_, i)) in hits.iter().enumerate() {
                                let it = &items[*i];
                                let sel = row == app.palette.selected;
                                let (rect, resp) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width(), theme::hit(30.0)),
                                    egui::Sense::click(),
                                );
                                if sel || resp.hovered() {
                                    ui.painter().rect_filled(
                                        rect,
                                        6.0,
                                        if sel { theme::ACTIVE } else { theme::HOVER },
                                    );
                                }
                                if sel && (up || down) {
                                    ui.scroll_to_rect(rect, None);
                                }
                                let p = ui.painter();
                                p.text(
                                    rect.left_center() + Vec2::new(10.0, 0.0),
                                    egui::Align2::LEFT_CENTER,
                                    &it.label,
                                    egui::FontId::proportional(13.0),
                                    theme::TEXT,
                                );
                                let right = if it.shortcut.is_empty() {
                                    it.group
                                } else {
                                    it.shortcut
                                };
                                p.text(
                                    rect.right_center() - Vec2::new(10.0, 0.0),
                                    egui::Align2::RIGHT_CENTER,
                                    right,
                                    egui::FontId::proportional(11.0),
                                    theme::TEXT_MUTED,
                                );
                                if resp.clicked() {
                                    run_cmd = Some(it.cmd);
                                }
                            }
                        });
                    if theme::touch() {
                        return;
                    }
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(t(
                            "↑↓ per scegliere · Invio per eseguire · Esc per chiudere",
                            "↑↓ to choose · Enter to run · Esc to close",
                        ))
                        .size(11.0)
                        .color(theme::TEXT_MUTED),
                    );
                });
        });
    let clicked_out = ctx.input(|i| i.pointer.any_pressed())
        && ctx
            .pointer_interact_pos()
            .is_some_and(|p| !area.response.rect.contains(p));
    if let Some(c) = run_cmd {
        app.palette.open = false;
        run(app, c);
    } else if esc || clicked_out {
        app.palette.open = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_finds_commands_by_words() {
        let items = all();
        let find = |q: &str| {
            let mut hits: Vec<(u32, &Item)> = items
                .iter()
                .filter_map(|it| score(q, it).map(|s| (s, it)))
                .collect();
            hits.sort_by_key(|h| h.0);
            hits.first().map(|h| h.1.cmd)
        };
        assert!(find("zzzz").is_none());
        assert!(find("bayer").is_some_and(|c| matches!(c, Cmd::Algorithm(_))));
        assert!(items.iter().any(|it| matches!(it.cmd, Cmd::AddEffect(_))));
    }
}
