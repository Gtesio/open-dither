//! Algorithm browser: every algorithm as a thumbnail of the open image, with search,
//! favourites, recent picks and families. Hovering a thumbnail previews it on the
//! canvas; a click applies it.

use crate::catalog::{self, Entry, Fam};
use crate::i18n::t;
use crate::{theme, widgets, App};
use dither_core::{Algorithm, Image, Settings};
use eframe::egui::{self, Color32, RichText, Sense, Stroke, Vec2};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

/// Thumbnail size in pixels (3:2, like most photos).
pub const THUMB_W: u32 = 168;
pub const THUMB_H: u32 = 112;
/// Card width in the browser grid.
const CARD_W: f32 = 168.0;
const BROWSER_W: f32 = 3.0 * CARD_W + 2.0 * 8.0 + 2.0 * 14.0;
/// How many recent picks are remembered.
const RECENT_MAX: usize = 9;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Filter {
    All,
    Favorites,
    Recent,
    Fam(Fam),
}

#[derive(Default)]
struct Thumbs {
    key: u64,
    tex: HashMap<String, egui::TextureHandle>,
    rx: Option<Receiver<(u64, String, Image)>>,
    /// The key the running thread works for; it stops when this changes.
    current: Arc<AtomicU64>,
    pending: usize,
}

pub struct Browser {
    pub open: bool,
    query: String,
    filter: Filter,
    focus_search: bool,
    /// While a thumbnail is hovered: the algorithm to go back to.
    pub hover_restore: Option<Algorithm>,
    /// Where the browser opens (top right corner), set by the inspector field.
    anchor: egui::Pos2,
    /// Where the window was dragged to; reset when it opens.
    pos: Option<egui::Pos2>,
    thumbs: Thumbs,
    /// Phone strip: the chosen chip (none: the current algorithm's family) and the
    /// algorithm it last scrolled to.
    strip: Option<Filter>,
    strip_seen: String,
}

impl Default for Browser {
    fn default() -> Self {
        Self {
            open: false,
            query: String::new(),
            filter: Filter::All,
            focus_search: false,
            hover_restore: None,
            anchor: egui::Pos2::ZERO,
            pos: None,
            thumbs: Thumbs::default(),
            strip: None,
            strip_seen: String::new(),
        }
    }
}

/// Stable name of a catalogue entry (does not depend on the interface language).
pub fn entry_key(e: &Entry) -> String {
    format!("{:?}", e.algorithm)
}

/// The catalogue entry the current algorithm belongs to.
fn current_entry<'a>(entries: &'a [Entry], a: &Algorithm) -> Option<&'a Entry> {
    let (fam, label) = catalog::identify(a);
    entries.iter().find(|e| e.fam == fam && e.label == label)
}

/// True if every word of `query` appears in the entry's name or family.
fn matches(e: &Entry, query: &str) -> bool {
    let hay = crate::i18n::fold(&format!("{} {}", e.label, e.fam.label()));
    crate::i18n::fold(query)
        .split_whitespace()
        .all(|w| hay.contains(w))
}

/// Centre crop of `src` to 3:2, resampled to the thumbnail size (box filter).
pub fn thumb_source(src: &Image) -> Image {
    let (sw, sh) = (src.width() as f32, src.height() as f32);
    let target = THUMB_W as f32 / THUMB_H as f32;
    let (cw, ch) = if sw / sh > target {
        (sh * target, sh)
    } else {
        (sw, sw / target)
    };
    let (ox, oy) = ((sw - cw) / 2.0, (sh - ch) / 2.0);
    let mut out = Image::new(THUMB_W, THUMB_H, [0, 0, 0, 255]);
    let step_x = cw / THUMB_W as f32;
    let step_y = ch / THUMB_H as f32;
    for y in 0..THUMB_H {
        for x in 0..THUMB_W {
            let x0 = (ox + x as f32 * step_x) as u32;
            let y0 = (oy + y as f32 * step_y) as u32;
            let x1 = ((ox + (x + 1) as f32 * step_x) as u32).max(x0 + 1);
            let y1 = ((oy + (y + 1) as f32 * step_y) as u32).max(y0 + 1);
            let mut acc = [0u32; 4];
            let mut n = 0;
            for yy in y0..y1.min(src.height()) {
                for xx in x0..x1.min(src.width()) {
                    let p = src.get(xx, yy);
                    for c in 0..4 {
                        acc[c] += p[c] as u32;
                    }
                    n += 1;
                }
            }
            let n = n.max(1);
            out.set(x, y, acc.map(|v| (v / n) as u8));
        }
    }
    out
}

/// Settings for one thumbnail: the user's palette and adjustments, this algorithm,
/// sizes reduced like the preview does, no effects or light layers.
fn thumb_settings(base: &Settings, alg: &Algorithm, factor: f32) -> Settings {
    let s = Settings {
        adjustments: base.adjustments.clone(),
        palette: base.palette.clone(),
        metric: base.metric,
        algorithm: catalog::switch(&base.algorithm, alg),
        scale: base.scale,
        ..Settings::default()
    };
    crate::app::scaled_settings(&s, factor)
}

impl Thumbs {
    /// Starts rendering the thumbnails again when the image, palette or adjustments
    /// changed. Cheap when nothing changed.
    /// `algorithm` is the one the thumbnails start from (the one before a hover preview).
    fn ensure(
        &mut self,
        ctx: &egui::Context,
        app_settings: &Settings,
        algorithm: &Algorithm,
        src: &Arc<Image>,
    ) {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (Arc::as_ptr(src) as usize).hash(&mut h);
        format!(
            "{:?}{:?}{:?}{}",
            app_settings.palette.colors,
            app_settings.adjustments,
            app_settings.metric,
            app_settings.scale
        )
        .hash(&mut h);
        let key = h.finish().max(1);
        if key == self.key {
            return;
        }
        // Don't restart on every frame of a slider drag.
        if ctx.input(|i| i.pointer.any_down()) && self.key != 0 {
            return;
        }
        self.key = key;
        self.current.store(key, Ordering::Relaxed);
        let (tx, rx) = channel();
        self.rx = Some(rx);
        let entries = catalog::entries();
        self.pending = entries.len();
        let base = Settings {
            algorithm: algorithm.clone(),
            ..app_settings.clone()
        };
        let src = src.clone();
        let current = self.current.clone();
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("thumbnails".into())
            .spawn(move || {
                let small = thumb_source(&src);
                let factor = (src.width() as f32 / THUMB_W as f32).max(1.0);
                for e in entries {
                    if current.load(Ordering::Relaxed) != key {
                        return;
                    }
                    let s = thumb_settings(&base, &e.algorithm, factor);
                    let img = std::panic::catch_unwind(|| dither_core::process(&small, &s));
                    if let Ok(img) = img {
                        if tx.send((key, entry_key(&e), img)).is_err() {
                            return;
                        }
                        ctx.request_repaint();
                    }
                }
            });
        if let Err(e) = spawned {
            log::warn!("could not start the thumbnail thread: {e}");
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.rx else { return };
        while let Ok((key, name, img)) = rx.try_recv() {
            if key == self.key {
                let tex = crate::to_texture(ctx, "algo-thumb", &img);
                self.tex.insert(name, tex);
                self.pending = self.pending.saturating_sub(1);
            }
        }
    }

    fn get(&self, key: &str) -> Option<&egui::TextureHandle> {
        self.tex.get(key)
    }
}

/// Keeps the thumbnails up to date. Call once per frame.
pub fn tick(app: &mut App, ctx: &egui::Context) {
    if let Some(src) = &app.source {
        let algorithm = app
            .algo
            .hover_restore
            .as_ref()
            .unwrap_or(&app.settings.algorithm);
        app.algo
            .thumbs
            .ensure(ctx, &app.settings, algorithm, &src.preview);
    }
    app.algo.thumbs.poll(ctx);
}

/// The inspector field: thumbnail, name and family of the current algorithm. Click it
/// to open the browser.
pub fn field(app: &mut App, ui: &mut egui::Ui) {
    let entries = catalog::entries();
    let algorithm = app
        .algo
        .hover_restore
        .clone()
        .unwrap_or_else(|| app.settings.algorithm.clone());
    let cur = current_entry(&entries, &algorithm);
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), Sense::click());
    let accent = app.accent;
    let p = ui.painter();
    let hovered = resp.hovered() || app.algo.open;
    p.rect(
        rect,
        8.0,
        if hovered {
            theme::HOVER
        } else {
            theme::CONTROL
        },
        Stroke::new(
            1.0,
            if app.algo.open {
                accent.base
            } else {
                theme::BORDER_STRONG
            },
        ),
        egui::StrokeKind::Inside,
    );
    let img = egui::Rect::from_min_size(rect.min + Vec2::new(6.0, 6.0), Vec2::new(60.0, 40.0));
    match cur.and_then(|e| app.algo.thumbs.get(&entry_key(e))) {
        Some(t) => {
            p.image(
                t.id(),
                img,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        None => {
            p.rect_filled(img, 4.0, theme::APP_BG);
        }
    }
    let (name, fam) = cur.map_or_else(
        || {
            let (f, l) = catalog::identify(&algorithm);
            (l, f.label())
        },
        |e| (e.label, e.fam.label()),
    );
    let tx = img.right() + 10.0;
    p.text(
        egui::pos2(tx, rect.center().y - 8.0),
        egui::Align2::LEFT_CENTER,
        name,
        egui::FontId::new(13.0, theme::strong()),
        theme::TEXT,
    );
    p.text(
        egui::pos2(tx, rect.center().y + 9.0),
        egui::Align2::LEFT_CENTER,
        fam,
        egui::FontId::proportional(12.0),
        theme::TEXT_MUTED,
    );
    p.text(
        rect.right_center() - Vec2::new(14.0, 0.0),
        egui::Align2::CENTER_CENTER,
        "▾",
        egui::FontId::proportional(13.0),
        theme::TEXT_MUTED,
    );
    let resp = resp
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(t(
            "Scegli tra tutti gli algoritmi, con anteprime sulla tua immagine",
            "Pick from every algorithm, previewed on your image",
        ));
    if resp.clicked() {
        if app.algo.open {
            close(app);
        } else {
            open(app, rect.left_top());
        }
    }
    ui.add_space(4.0);
}

/// Phone version of [`field`]: every algorithm one swipe away, previewed on the photo,
/// without covering it. Chips choose the family; ⌕ opens the full browser.
pub fn strip(app: &mut App, ui: &mut egui::Ui) {
    const W: f32 = 96.0;
    const H: f32 = W * THUMB_H as f32 / THUMB_W as f32;
    let entries = catalog::entries();
    let current = current_entry(&entries, &app.settings.algorithm);
    let accent = app.accent;
    // Woodcut has its own tool: its strip shows only its styles.
    let woodcut = app.tool() == crate::Tool::Woodcut;
    let cur_fam = current.map_or(Fam::ALL[0], |e| e.fam);
    let shown = if woodcut {
        Filter::Fam(Fam::Woodcut)
    } else {
        app.algo.strip.unwrap_or(Filter::Fam(cur_fam))
    };
    let mut search = false;
    if !woodcut {
        widgets::strip(ui, "algo-chips", |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            search = widgets::chip(ui, accent, false, "⌕").clicked();
            let mut chips = vec![];
            if !app.prefs.favorite_algorithms.is_empty() {
                chips.push((Filter::Favorites, "★"));
            }
            if !app.prefs.recent_algorithms.is_empty() {
                chips.push((Filter::Recent, t("Recenti", "Recent")));
            }
            chips.extend(
                Fam::ALL
                    .into_iter()
                    .filter(|f| *f != Fam::Woodcut)
                    .map(|f| (Filter::Fam(f), f.label())),
            );
            for (f, label) in chips {
                if widgets::chip(ui, accent, f == shown, label).clicked() {
                    app.algo.strip = Some(f);
                }
            }
        });
    }
    let by_key = |keys: &[String]| -> Vec<&Entry> {
        keys.iter()
            .filter_map(|k| entries.iter().find(|e| entry_key(e) == *k))
            .collect()
    };
    let cards: Vec<&Entry> = match shown {
        Filter::Favorites => by_key(&app.prefs.favorite_algorithms),
        Filter::Recent => by_key(&app.prefs.recent_algorithms),
        Filter::Fam(f) => entries.iter().filter(|e| e.fam == f).collect(),
        Filter::All => entries.iter().collect(),
    };
    let cur_key = current.map(entry_key);
    let mut picked = None;
    widgets::strip(ui, "algo-cards", |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        for e in cards {
            let key = entry_key(e);
            let on = cur_key.as_ref() == Some(&key);
            let (rect, r) = ui.allocate_exact_size(Vec2::new(W, H + 24.0), Sense::click());
            let img = egui::Rect::from_min_size(rect.min, Vec2::new(W, H));
            thumb(ui, app, &key, img);
            if on {
                ui.painter().rect_stroke(
                    img,
                    4.0,
                    Stroke::new(2.5, accent.base),
                    egui::StrokeKind::Inside,
                );
                if app.algo.strip_seen != key {
                    app.algo.strip_seen.clone_from(&key);
                    r.scroll_to_me(Some(egui::Align::Center));
                }
            }
            let name = egui::Rect::from_min_max(img.left_bottom(), rect.max);
            ui.painter()
                .with_clip_rect(name.intersect(ui.clip_rect()))
                .text(
                    name.left_center() + Vec2::new(1.0, 1.0),
                    egui::Align2::LEFT_CENTER,
                    e.label,
                    egui::FontId::proportional(12.0),
                    if on { accent.text } else { theme::TEXT_2 },
                );
            if r.clicked() {
                picked = Some(e);
            }
        }
    });
    if let Some(e) = picked {
        app.algo.strip_seen = entry_key(e);
        apply(app, e);
        // Picking from the recent ones reorders them: stay where we are.
        app.algo.strip = Some(shown);
    }
    if search {
        open(app, egui::Pos2::ZERO);
    }
    ui.add_space(4.0);
}

fn thumb(ui: &egui::Ui, app: &App, key: &str, img: egui::Rect) {
    let p = ui.painter();
    match app.algo.thumbs.get(key) {
        Some(t) => {
            p.image(
                t.id(),
                img,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        None => {
            p.rect_filled(img, 4.0, theme::APP_BG);
            if app.source.is_some() {
                p.text(
                    img.center(),
                    egui::Align2::CENTER_CENTER,
                    "…",
                    egui::FontId::proportional(14.0),
                    theme::TEXT_FAINT,
                );
            }
        }
    }
}

/// Opens the browser with its right edge next to `anchor` (top left of the field).
pub fn open(app: &mut App, anchor: egui::Pos2) {
    app.algo.open = true;
    app.algo.anchor = anchor;
    app.algo.pos = None;
    // On a phone the keyboard would hide the thumbnails: only when asked for.
    app.algo.focus_search = !theme::touch();
    app.algo.query.clear();
    app.algo.filter = if app.tool() == crate::Tool::Woodcut {
        Filter::Fam(Fam::Woodcut)
    } else {
        Filter::All
    };
}

pub fn close(app: &mut App) {
    app.algo.open = false;
    if let Some(a) = app.algo.hover_restore.take() {
        app.settings.algorithm = a;
    }
}

fn apply(app: &mut App, e: &Entry) {
    let base = app
        .algo
        .hover_restore
        .take()
        .unwrap_or_else(|| app.settings.algorithm.clone());
    app.settings.algorithm = catalog::switch(&base, &e.algorithm);
    let key = entry_key(e);
    let recent = &mut app.prefs.recent_algorithms;
    recent.retain(|k| *k != key);
    recent.insert(0, key);
    recent.truncate(RECENT_MAX);
    app.prefs.save();
}

fn toggle_favorite(app: &mut App, key: &str) {
    let fav = &mut app.prefs.favorite_algorithms;
    if let Some(i) = fav.iter().position(|k| k == key) {
        fav.remove(i);
    } else {
        fav.push(key.to_string());
    }
    app.prefs.save();
}

/// The browser window, drawn over the canvas when open.
pub fn window(app: &mut App, ctx: &egui::Context) {
    if !app.algo.open {
        return;
    }
    let entries = catalog::entries();
    let accent = app.accent;
    let current = current_entry(
        &entries,
        app.algo
            .hover_restore
            .as_ref()
            .unwrap_or(&app.settings.algorithm),
    )
    .map(entry_key);
    let mut picked: Option<usize> = None;
    let mut hovered: Option<usize> = None;
    let mut star: Option<String> = None;
    let mut close_now = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let enter = ctx.input(|i| i.key_pressed(egui::Key::Enter));

    // On small screens: as wide as the window, fewer cards per row.
    let screen = ctx.content_rect();
    let browser_w = BROWSER_W.min(screen.width() - 16.0);
    let narrow = browser_w < BROWSER_W;
    let cols = (((browser_w - 28.0 + 8.0) / (CARD_W + 8.0)) as usize).clamp(2, 3);
    let card_w = if narrow {
        ((browser_w - 30.0 + 8.0) / cols as f32 - 8.0).floor()
    } else {
        CARD_W
    };
    let list_h = 430.0f32.min(screen.height() - 260.0).max(160.0);
    let pos = if narrow || screen.height() < 480.0 {
        screen.min + Vec2::splat(8.0)
    } else {
        app.algo.pos.unwrap_or_else(|| {
            egui::pos2(app.algo.anchor.x - BROWSER_W - 12.0, app.algo.anchor.y)
                .max(egui::pos2(76.0, 60.0))
        })
    };
    let area = egui::Area::new(egui::Id::NULL.with("algo-browser"))
        .order(egui::Order::Foreground)
        .movable(true)
        .constrain_to(screen)
        .default_size(screen.size())
        .current_pos(pos)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(theme::PANEL)
                .stroke(Stroke::new(1.0, theme::BORDER_STRONG))
                .corner_radius(12)
                .shadow(egui::epaint::Shadow {
                    offset: [0, 16],
                    blur: 48,
                    spread: 0,
                    color: Color32::from_black_alpha(140),
                })
                .inner_margin(egui::Margin::same(14))
                .show(ui, |ui| {
                    ui.set_width(browser_w - 30.0);
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 8.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(t("⠿ Scegli algoritmo", "⠿ Choose algorithm"))
                                .family(theme::display())
                                .size(15.0)
                                .color(theme::TEXT),
                        );
                        let sub = if app.source.is_some() {
                            crate::trf!(
                                "{} · anteprime sulla tua immagine",
                                "{} · previewed on your image",
                                entries.len()
                            )
                        } else {
                            crate::trf!(
                                "{} · apri un'immagine per le anteprime",
                                "{} · open an image for previews",
                                entries.len()
                            )
                        };
                        if !narrow {
                            ui.label(RichText::new(sub).size(12.0).color(theme::TEXT_MUTED));
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("✕").color(theme::TEXT_MUTED))
                                        .min_size(Vec2::splat(theme::hit(0.0)))
                                        .fill(Color32::TRANSPARENT)
                                        .stroke(Stroke::NONE),
                                )
                                .on_hover_text(t("Chiudi (Esc)", "Close (Esc)"))
                                .clicked()
                            {
                                close_now = true;
                            }
                        });
                    });
                    let search = ui.add(
                        egui::TextEdit::singleline(&mut app.algo.query)
                            .hint_text(t(
                                "Cerca per nome o famiglia (es. «linee», «bayer»)",
                                "Search by name or family (e.g. \"lines\", \"bayer\")",
                            ))
                            .desired_width(f32::INFINITY)
                            .align(egui::Align2::LEFT_CENTER)
                            .margin(egui::Margin::symmetric(10, 7)),
                    );
                    // Not in the frame of the click that opened the browser: egui drops
                    // focus from widgets that weren't clicked.
                    if app.algo.focus_search && !ui.input(|i| i.pointer.any_click()) {
                        search.request_focus();
                        app.algo.focus_search = false;
                    }
                    // Filter chips.
                    let chips_row = |ui: &mut egui::Ui, add: &mut dyn FnMut(&mut egui::Ui)| {
                        if theme::touch() {
                            widgets::strip(ui, "browser-chips", add);
                        } else {
                            ui.horizontal_wrapped(add);
                        }
                    };
                    chips_row(ui, &mut |ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                        let mut chips: Vec<(Filter, String)> = vec![
                            (Filter::All, t("Tutti", "All").into()),
                            (
                                Filter::Favorites,
                                crate::trf!(
                                    "★ Preferiti {}",
                                    "★ Favourites {}",
                                    app.prefs.favorite_algorithms.len()
                                ),
                            ),
                            (Filter::Recent, t("Recenti", "Recent").into()),
                        ];
                        for f in Fam::ALL {
                            let n = entries.iter().filter(|e| e.fam == f).count();
                            chips.push((Filter::Fam(f), format!("{} {n}", f.label())));
                        }
                        for (f, label) in chips {
                            let on = app.algo.filter == f;
                            if widgets::chip(ui, accent, on, &label).clicked() {
                                app.algo.filter = f;
                            }
                        }
                    });

                    // Which entries, in which groups.
                    let q = app.algo.query.trim().to_string();
                    let favs = app.prefs.favorite_algorithms.clone();
                    let recent = app.prefs.recent_algorithms.clone();
                    let visible: Vec<usize> = match app.algo.filter {
                        Filter::Recent => recent
                            .iter()
                            .filter_map(|k| entries.iter().position(|e| entry_key(e) == *k))
                            .collect::<Vec<usize>>(),
                        _ => (0..entries.len())
                            .filter(|&i| match app.algo.filter {
                                Filter::Favorites => favs.contains(&entry_key(&entries[i])),
                                Filter::Fam(f) => entries[i].fam == f,
                                _ => true,
                            })
                            .collect::<Vec<usize>>(),
                    }
                    .into_iter()
                    .filter(|&i| q.is_empty() || matches(&entries[i], &q))
                    .collect();
                    let grouped = app.algo.filter == Filter::All && q.is_empty();
                    if enter {
                        picked = visible.first().copied();
                    }

                    let list_h = if theme::touch() {
                        (screen.bottom() - ui.cursor().top() - 30.0).max(120.0)
                    } else {
                        list_h
                    };
                    egui::ScrollArea::vertical()
                        .max_height(list_h)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            if visible.is_empty() {
                                ui.add_space(12.0);
                                ui.label(
                                    RichText::new(match app.algo.filter {
                                        Filter::Favorites if q.is_empty() => t(
                                            "Nessun preferito: premi ☆ su una miniatura.",
                                            "No favourites yet: press ☆ on a thumbnail.",
                                        ),
                                        Filter::Recent if q.is_empty() => t(
                                            "Gli algoritmi che scegli compaiono qui.",
                                            "Algorithms you pick show up here.",
                                        ),
                                        _ => t("Nessun risultato.", "No results."),
                                    })
                                    .color(theme::TEXT_MUTED),
                                );
                                ui.add_space(12.0);
                                return;
                            }
                            let groups: Vec<(Option<Fam>, Vec<usize>)> = if grouped {
                                Fam::ALL
                                    .iter()
                                    .map(|f| {
                                        (
                                            Some(*f),
                                            visible
                                                .iter()
                                                .copied()
                                                .filter(|&i| entries[i].fam == *f)
                                                .collect(),
                                        )
                                    })
                                    .collect()
                            } else {
                                vec![(None, visible.clone())]
                            };
                            for (fam, idxs) in groups {
                                if let Some(f) = fam {
                                    widgets::overline(ui, f.label());
                                }
                                for row in idxs.chunks(cols) {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 8.0;
                                        for &i in row {
                                            let e = &entries[i];
                                            let key = entry_key(e);
                                            let r = card(
                                                ui,
                                                app,
                                                e,
                                                current.as_deref() == Some(key.as_str()),
                                                favs.contains(&key),
                                                &mut star,
                                                card_w,
                                            );
                                            if ui.rect_contains_pointer(r.rect) {
                                                hovered = Some(i);
                                            }
                                            if r.clicked() {
                                                picked = Some(i);
                                            }
                                        }
                                    });
                                }
                            }
                        });
                    if theme::touch() {
                        return;
                    }
                    ui.label(
                        RichText::new(t(
                            "Passa sopra una miniatura per vederla sulla tela · clic o \
                                    Invio per applicare · ☆ per i preferiti",
                            "Hover a thumbnail to see it on the canvas · click or Enter \
                                    to apply · ☆ for favourites",
                        ))
                        .size(11.0)
                        .color(theme::TEXT_MUTED),
                    );
                });
        });

    if let Some(k) = star {
        toggle_favorite(app, &k);
        picked = None;
    }
    if let Some(i) = picked {
        apply(app, &entries[i]);
        app.algo.open = false;
        return;
    }
    // Live preview of the hovered thumbnail (not in Video mode, where changes key frames).
    let preview = hovered.filter(|_| !app.view_is_video() && !theme::touch());
    match preview {
        Some(i) => {
            let restore = app
                .algo
                .hover_restore
                .get_or_insert_with(|| app.settings.algorithm.clone())
                .clone();
            let want = catalog::switch(&restore, &entries[i].algorithm);
            if app.settings.algorithm != want {
                app.settings.algorithm = want;
            }
        }
        None => {
            if let Some(a) = app.algo.hover_restore.take() {
                app.settings.algorithm = a;
            }
        }
    }
    app.algo.pos = Some(area.response.rect.min);
    if close_now {
        close(app);
    }
}

/// One thumbnail card. Sets `star` when its ☆ was pressed.
fn card(
    ui: &mut egui::Ui,
    app: &App,
    e: &Entry,
    current: bool,
    fav: bool,
    star: &mut Option<String>,
    width: f32,
) -> egui::Response {
    let accent = app.accent;
    let img_h = (width - 10.0) * THUMB_H as f32 / THUMB_W as f32;
    let size = Vec2::new(width, img_h + 41.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let key = entry_key(e);
    let p = ui.painter();
    let border = if current {
        accent.base
    } else if resp.hovered() {
        theme::TEXT_FAINT
    } else {
        theme::BORDER
    };
    p.rect(
        rect,
        8.0,
        if resp.hovered() {
            theme::HOVER
        } else {
            theme::CONTROL
        },
        Stroke::new(if current { 1.5 } else { 1.0 }, border),
        egui::StrokeKind::Inside,
    );
    let img = egui::Rect::from_min_size(
        rect.min + Vec2::new(5.0, 5.0),
        Vec2::new(width - 10.0, img_h),
    );
    thumb(ui, app, &key, img);
    let name_y = img.bottom() + 14.0;
    let name = egui::Rect::from_min_max(
        egui::pos2(rect.left() + 8.0, name_y - 9.0),
        egui::pos2(rect.right() - 26.0, name_y + 9.0),
    );
    let galley = ui.painter().layout(
        e.label.to_string(),
        egui::FontId::proportional(12.0),
        if current { theme::TEXT } else { theme::TEXT_2 },
        f32::INFINITY,
    );
    ui.painter().with_clip_rect(name).galley(
        egui::pos2(name.left(), name_y - galley.size().y / 2.0),
        galley,
        theme::TEXT,
    );
    // Favourite star, on top of the card.
    let srect = egui::Rect::from_center_size(
        egui::pos2(rect.right() - 14.0, name_y),
        Vec2::splat(if theme::touch() { 40.0 } else { 20.0 }),
    );
    let sr = ui.interact(srect, ui.scope_id().with(("star", &key)), Sense::click());
    let show = fav || theme::touch() || ui.rect_contains_pointer(rect);
    if show {
        ui.painter().text(
            srect.center(),
            egui::Align2::CENTER_CENTER,
            if fav { "★" } else { "☆" },
            egui::FontId::proportional(14.0),
            if fav || sr.hovered() {
                accent.base
            } else {
                theme::TEXT_MUTED
            },
        );
    }
    if sr
        .on_hover_text(if fav {
            t("Togli dai preferiti", "Remove from favourites")
        } else {
            t("Aggiungi ai preferiti", "Add to favourites")
        })
        .clicked()
    {
        *star = Some(key);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_ignores_case_and_accents() {
        let entries = catalog::entries();
        let fs = entries
            .iter()
            .find(|e| e.label.contains("Floyd"))
            .expect("Floyd–Steinberg is in the catalogue");
        assert!(matches(fs, "floyd"));
        assert!(matches(fs, "FLOYD steinberg"));
        assert!(!matches(fs, "bayer"));
    }

    #[test]
    fn keys_are_unique() {
        let entries = catalog::entries();
        let mut keys: Vec<String> = entries.iter().map(entry_key).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), entries.len());
    }

    #[test]
    fn thumbnails_render_every_entry() {
        let src = Image::new(300, 200, [120, 80, 200, 255]);
        let small = thumb_source(&src);
        assert_eq!((small.width(), small.height()), (THUMB_W, THUMB_H));
        let base = Settings::default();
        for e in catalog::entries() {
            let s = thumb_settings(&base, &e.algorithm, 2.0);
            let out = dither_core::process(&small, &s);
            assert_eq!(out.width(), THUMB_W);
        }
    }
}
