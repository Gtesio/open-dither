//! Bottom timeline in video mode: transport, clip thumbnails and keyframe tracks.

use crate::i18n::t;
use crate::theme;
use crate::video::fmt_time;
use crate::widgets;
use crate::App;
use dither_core::timeline::{self, Interp, Template};
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};

const RULER_H: f32 = 24.0;
const CLIP_H: f32 = 54.0;

/// Height of a track.
fn row_h() -> f32 {
    theme::hit(34.0)
}

/// Width of the track names.
fn label_w() -> f32 {
    if theme::touch() {
        200.0
    } else {
        230.0
    }
}

fn interp_label(i: Interp) -> &'static str {
    match i {
        Interp::Linear => t("Lineare", "Linear"),
        Interp::Smooth => t("Morbida", "Smooth"),
        Interp::Step => t("A gradini", "Stepped"),
    }
}

pub fn timeline(app: &mut App, ui: &mut egui::Ui) {
    if !app.view_is_video() {
        return;
    }
    let frame = egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(Stroke::new(1.0, theme::BORDER));
    egui::Panel::bottom("timeline")
        .exact_size(250.0)
        .resizable(false)
        .frame(frame)
        .show(ui, |ui| contents(app, ui));
}

/// Transport and tracks; also shown in the phone layout's sheet.
pub fn contents(app: &mut App, ui: &mut egui::Ui) {
    transport(app, ui);
    widgets::separator(ui);
    tracks(app, ui);
}

fn transport(app: &mut App, ui: &mut egui::Ui) {
    let accent = app.accent;
    let playing = app.video.as_ref().is_some_and(|v| v.playing);
    let mut toggle = false;
    let mut applied = false;
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(14, 7))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let v = app.video.as_mut().unwrap();
            ui.horizontal(|ui| {
                if ui
                    .add(egui::Button::new("⏮").fill(Color32::TRANSPARENT))
                    .on_hover_text(t("Vai all'inizio", "Go to start"))
                    .clicked()
                {
                    v.seek_to = Some(0);
                }
                let play = egui::Button::new(
                    RichText::new(if playing { "⏸" } else { "▶" }).color(accent.on),
                )
                .fill(accent.base)
                .corner_radius(7)
                .min_size(Vec2::new(38.0, 28.0));
                if ui
                    .add(play)
                    .on_hover_text(if playing {
                        t("Pausa", "Pause")
                    } else {
                        t("Riproduci", "Play")
                    })
                    .clicked()
                {
                    toggle = true;
                }
                let lp = egui::Button::new(RichText::new("↻").color(if v.looping {
                    accent.text
                } else {
                    theme::TEXT_MUTED
                }))
                .fill(if v.looping {
                    theme::HOVER
                } else {
                    Color32::TRANSPARENT
                });
                if ui
                    .add(lp)
                    .on_hover_text(t("Ripeti in loop", "Loop"))
                    .clicked()
                {
                    v.looping = !v.looping;
                }
                let on = app.prefs.preview_cache;
                let status = v.cache.as_ref().map(|c| c.status());
                let cb = egui::Button::new(RichText::new("⚡").color(if on {
                    accent.text
                } else {
                    theme::TEXT_MUTED
                }))
                .fill(if on {
                    theme::HOVER
                } else {
                    Color32::TRANSPARENT
                });
                let hint = match (on, status) {
                    (false, _) => t(
                        "Anteprima in memoria spenta: ogni fotogramma viene elaborato \
                            mentre lo riproduci",
                        "Memory preview off: each frame is processed while it plays",
                    )
                    .to_string(),
                    (true, None) => t(
                        "Anteprima in memoria: i fotogrammi vengono elaborati in \
                            anticipo quando smetti di modificare",
                        "Memory preview: frames are processed ahead once you stop editing",
                    )
                    .to_string(),
                    (true, Some((ready, total, full, _))) => {
                        let mut s = crate::trf!(
                            "Anteprima in memoria: {} / {} fotogrammi pronti (barra sotto \
                                il righello). Quelli pronti si riproducono a velocità \
                                piena.",
                            "Memory preview: {} / {} frames ready (bar under the ruler). \
                                Ready frames play at full speed.",
                            ready,
                            total
                        );
                        if full {
                            s += t(
                                "\nMemoria esaurita: alza il limite nelle Impostazioni o \
                                    abbassa la qualità dell'anteprima.",
                                "\nOut of memory budget: raise the limit in Settings or \
                                    lower the preview quality.",
                            );
                        }
                        s
                    }
                };
                if ui.add(cb).on_hover_text(hint).clicked() {
                    app.prefs.preview_cache = !on;
                    app.prefs.save();
                }
                ui.label(RichText::new(fmt_time(v.time())).monospace().size(13.0));
                ui.label(
                    RichText::new(format!("/ {}", fmt_time(v.info.duration)))
                        .monospace()
                        .size(13.0)
                        .color(theme::TEXT_MUTED),
                );
                ui.label(
                    RichText::new(crate::trf!(
                        "fotogramma {} / {}",
                        "frame {} / {}",
                        v.frame + 1,
                        v.info.frames
                    ))
                    .size(12.0)
                    .color(theme::TEXT_FAINT),
                );
                if v.still.is_some() {
                    ui.separator();
                    let (mut dur, mut fps) = (v.info.duration, v.info.fps);
                    ui.label(RichText::new(t("Durata", "Duration")).color(theme::TEXT_MUTED))
                        .on_hover_text(t(
                            "Lunghezza dell'animazione dell'immagine",
                            "Length of the image animation",
                        ));
                    let a = ui.add(
                        egui::DragValue::new(&mut dur)
                            .range(0.1..=600.0)
                            .speed(0.05)
                            .max_decimals(1)
                            .suffix(" s"),
                    );
                    let b = ui.add(
                        egui::DragValue::new(&mut fps)
                            .range(1.0..=120.0)
                            .speed(0.2)
                            .max_decimals(0)
                            .suffix(" fps"),
                    );
                    if (a.changed() || b.changed()) && (dur != v.info.duration || fps != v.info.fps)
                    {
                        v.set_still_timing(dur, fps);
                    }
                }
                ui.separator();
                ui.menu_button(t("✨ Modelli", "✨ Templates"), |ui| {
                    ui.label(
                        RichText::new(t(
                            "Animazioni pronte: sostituiscono solo i valori che animano",
                            "Ready-made animations: they only replace the values they animate",
                        ))
                        .small()
                        .color(theme::TEXT_MUTED),
                    );
                    for t in Template::ALL {
                        let (name, hint) = template_label(t);
                        if ui.button(name).on_hover_text(hint).clicked() {
                            t.apply(&mut app.settings, &mut v.timeline, v.info.frames);
                            applied = true;
                            ui.close();
                        }
                    }
                })
                .response
                .on_hover_text(t(
                    "Animazioni pronte (rivelazione, glitch, flare…)",
                    "Ready-made animations (reveal, glitch, flare…)",
                ));
                ui.label(
                    RichText::new(t("Interpolazione", "Interpolation")).color(theme::TEXT_MUTED),
                );
                egui::ComboBox::from_id_salt("interp")
                    .selected_text(interp_label(v.timeline.interp))
                    .width(100.0)
                    .show_ui(ui, |ui| {
                        for i in Interp::ALL {
                            ui.selectable_value(&mut v.timeline.interp, i, interp_label(i));
                        }
                    });
                ui.separator();
                ui.label(
                    RichText::new(t("Pattern ogni", "Pattern every")).color(theme::TEXT_MUTED),
                )
                .on_hover_text(t(
                    "Sposta il pattern del dither nel tempo (0 = fermo)",
                    "Moves the dither pattern over time (0 = still)",
                ));
                ui.add(
                    egui::DragValue::new(&mut v.timeline.pattern_every)
                        .range(0..=120)
                        .suffix(t(" fot.", " fr.")),
                );
                ui.label(RichText::new(t("Seed ogni", "Seed every")).color(theme::TEXT_MUTED))
                    .on_hover_text(t(
                        "Cambia il seme degli effetti glitch nel tempo (0 = fisso)",
                        "Changes the seed of glitch effects over time (0 = fixed)",
                    ));
                ui.add(
                    egui::DragValue::new(&mut v.timeline.reseed_every)
                        .range(0..=120)
                        .suffix(t(" fot.", " fr.")),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().slider_width = 90.0;
                    let r = crate::widgets::reset_hint(
                        ui.add(egui::Slider::new(&mut v.zoom, 1.0..=8.0).show_value(false)),
                    );
                    crate::widgets::reset_on_double_click(&r, &mut v.zoom, 1.0);
                    ui.label(RichText::new("Zoom").color(theme::TEXT_MUTED));
                });
            });
        });
    if toggle {
        app.toggle_play();
    }
    if applied {
        app.status = t(
            "Modello di animazione applicato",
            "Animation template applied",
        )
        .into();
        app.request();
    }
}

fn template_label(tpl: Template) -> (&'static str, &'static str) {
    match tpl {
        Template::Reveal => (
            t("Rivelazione", "Reveal"),
            t("L'immagine emerge dal nero", "The image emerges from black"),
        ),
        Template::AsciiReveal => (
            t("Rivelazione ASCII", "ASCII reveal"),
            t(
                "Passa ad ASCII e accende i caratteri dal nero",
                "Switches to ASCII and lights the characters up from black",
            ),
        ),
        Template::FadeOut => (
            t("Dissolvenza in chiusura", "Fade out at the end"),
            t(
                "Sfuma al nero nell'ultimo tratto",
                "Fades to black in the last part",
            ),
        ),
        Template::PixelFocus => (
            t("Messa a fuoco a pixel", "Pixel focus"),
            t(
                "Pixel enormi che si risolvono nel dither a piena risoluzione",
                "Huge pixels that resolve into the full-resolution dither",
            ),
        ),
        Template::GlitchPulse => (
            t("Impulso glitch", "Glitch pulse"),
            t(
                "Un'esplosione di glitch JPEG a metà, con semi che cambiano",
                "A burst of JPEG glitches in the middle, with changing seeds",
            ),
        ),
        Template::ScrollingText => (
            t("Testo che scorre", "Scrolling text"),
            t(
                "Passa ad ASCII e fa scorrere i caratteri",
                "Switches to ASCII and scrolls the characters",
            ),
        ),
        Template::FlareSweep => (
            t("Passaggio di flare", "Flare sweep"),
            t(
                "Un lens flare attraversa l'inquadratura",
                "A lens flare crosses the frame",
            ),
        ),
        Template::LivingLight => (
            t("Luce viva", "Living light"),
            t(
                "Anima il tempo di cielo, aurora e particelle dello strumento Luce",
                "Animates the time of the Light tool's sky, aurora and particles",
            ),
        ),
    }
}

fn tracks(app: &mut App, ui: &mut egui::Ui) {
    let settings = app.settings.clone();
    let accent = app.accent;
    let is_still = app.video.as_ref().is_some_and(|v| v.still.is_some());
    let Some(v) = app.video.as_mut() else { return };
    let last = v.last_frame().max(1) as f32;
    let paths: Vec<String> = v
        .timeline
        .tracks
        .iter()
        .filter(|t| !t.keys.is_empty())
        .map(|t| t.path.clone())
        .collect();
    let mut remove_track = None;
    let mut add_key = None;
    let mut seek = None;
    let mut remove_key = None;

    egui::ScrollArea::vertical()
        .id_salt("tl-v")
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                // Labels.
                ui.vertical(|ui| {
                    ui.set_width(label_w());
                    ui.add_space(RULER_H);
                    label_row(ui, CLIP_H, |ui| {
                        ui.label(RichText::new("▶").color(theme::TEXT_FAINT));
                        ui.label(if is_still {
                            t("Immagine sorgente", "Source image")
                        } else {
                            t("Clip sorgente", "Source clip")
                        });
                    });
                    for p in &paths {
                        label_row(ui, row_h(), |ui| {
                            let name = param_label(&settings, p);
                            if theme::touch() {
                                // Two finger-sized buttons follow: the name gets the rest.
                                let w = ui.available_width() - 2.0 * 44.0 - 16.0;
                                ui.allocate_ui(Vec2::new(w, row_h()), |ui| {
                                    ui.set_width(w);
                                    ui.add(egui::Label::new(name).truncate());
                                });
                            } else {
                                ui.label(RichText::new("◆").color(accent.base));
                                ui.label(name).on_hover_text(p);
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if widgets::small_button(ui, "✕")
                                        .on_hover_text(t(
                                            "Rimuovi l'animazione",
                                            "Remove the animation",
                                        ))
                                        .clicked()
                                    {
                                        remove_track = Some(p.clone());
                                    }
                                    if widgets::small_button(ui, "◆")
                                        .on_hover_text(t(
                                            "Keyframe al fotogramma corrente",
                                            "Keyframe at the current frame",
                                        ))
                                        .clicked()
                                    {
                                        add_key = Some(p.clone());
                                    }
                                },
                            );
                        });
                    }
                    label_row(ui, row_h(), |ui| {
                        ui.menu_button(
                            RichText::new(t("+ Anima un parametro", "+ Animate a parameter"))
                                .color(accent.text),
                            |ui| {
                                egui::ScrollArea::vertical()
                                    .max_height(300.0)
                                    .show(ui, |ui| {
                                        for p in animatable_candidates(&settings, &paths) {
                                            if ui.button(param_label(&settings, &p)).clicked() {
                                                add_key = Some(p);
                                                ui.close();
                                            }
                                        }
                                    });
                            },
                        )
                        .response
                        .on_hover_text(t(
                            "Dopo il primo keyframe, cambiare il valore in un altro \
                                    fotogramma aggiunge un keyframe",
                            "After the first keyframe, changing the value on another \
                                    frame adds a keyframe",
                        ));
                    });
                });
                // Track area.
                let rows_h = RULER_H + CLIP_H + row_h() * (paths.len() + 1) as f32;
                egui::ScrollArea::horizontal()
                    .id_salt("tl-h")
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        let width = (ui.available_width() - 16.0) * v.zoom;
                        let (rect, resp) = ui.allocate_exact_size(
                            Vec2::new(width + 16.0, rows_h),
                            Sense::click_and_drag(),
                        );
                        let x0 = rect.left() + 8.0;
                        let x_of = |f: f32| x0 + f / last * width;
                        let p = ui.painter_at(rect);
                        // Ruler.
                        let fps = v.info.fps as f32;
                        let secs = v.info.duration.max(0.01) as f32;
                        let step = [0.5, 1.0, 2.0, 5.0, 10.0, 30.0, 60.0]
                            .into_iter()
                            .find(|s| width / (secs / s) >= 70.0)
                            .unwrap_or(120.0);
                        let mut s = 0.0;
                        while s <= secs {
                            let x = x_of(s * fps);
                            p.vline(
                                x,
                                rect.top()..=rect.top() + RULER_H,
                                Stroke::new(1.0, theme::BORDER),
                            );
                            p.text(
                                Pos2::new(x + 4.0, rect.top() + 6.0),
                                egui::Align2::LEFT_TOP,
                                format!("{s}s"),
                                egui::FontId::monospace(10.0),
                                theme::TEXT_FAINT,
                            );
                            s += step;
                        }
                        // Clip thumbnails.
                        let clip = Rect::from_min_max(
                            Pos2::new(x0, rect.top() + RULER_H + 6.0),
                            Pos2::new(x0 + width, rect.top() + RULER_H + CLIP_H - 6.0),
                        );
                        p.rect_filled(clip, 6.0, theme::APP_BG);
                        let n = v.thumbs.len().max(1);
                        let tw = clip.width() / n as f32;
                        for (i, t) in v.thumbs.iter().enumerate() {
                            if let Some(t) = t {
                                let r = Rect::from_min_size(
                                    Pos2::new(clip.left() + i as f32 * tw, clip.top()),
                                    Vec2::new(tw, clip.height()),
                                );
                                // Fill the tile without stretching: crop the middle.
                                let [w, h] = t.resolution();
                                let (ai, at) = (w as f32 / h.max(1) as f32, r.width() / r.height());
                                let uv = if ai > at {
                                    let k = at / ai / 2.0;
                                    Rect::from_min_max(
                                        Pos2::new(0.5 - k, 0.0),
                                        Pos2::new(0.5 + k, 1.0),
                                    )
                                } else {
                                    let k = ai / at / 2.0;
                                    Rect::from_min_max(
                                        Pos2::new(0.0, 0.5 - k),
                                        Pos2::new(1.0, 0.5 + k),
                                    )
                                };
                                p.image(t.id(), r, uv, Color32::WHITE);
                            }
                        }
                        p.rect_stroke(
                            clip,
                            6.0,
                            Stroke::new(1.0, Color32::from_rgb(0x3A, 0x3A, 0x44)),
                            egui::StrokeKind::Outside,
                        );
                        // Frames ready in the preview cache: a strip under the ruler.
                        if let Some(c) = &v.cache {
                            let mask = c.ready_mask();
                            let y = rect.top() + RULER_H + 1.0;
                            let mut i = 0;
                            while i < mask.len() {
                                if !mask[i] {
                                    i += 1;
                                    continue;
                                }
                                let a = i;
                                while i < mask.len() && mask[i] {
                                    i += 1;
                                }
                                let (xa, xb) = (
                                    x_of(a as f32),
                                    x_of(i as f32 - 1.0).max(x_of(a as f32) + 2.0),
                                );
                                p.rect_filled(
                                    Rect::from_min_max(Pos2::new(xa, y), Pos2::new(xb, y + 3.0)),
                                    1.0,
                                    theme::OK,
                                );
                            }
                        }
                        // Keyframes.
                        let mut y = rect.top() + RULER_H + CLIP_H;
                        for path in &paths {
                            p.hline(
                                rect.x_range(),
                                y,
                                Stroke::new(1.0, Color32::from_rgb(0x1F, 0x1F, 0x26)),
                            );
                            let cy = y + row_h() / 2.0;
                            if let Some(t) = v.timeline.track(path) {
                                // Value curve, normalised to the row.
                                let (lo, hi) =
                                    t.keys.iter().fold((f64::MAX, f64::MIN), |(a, b), k| {
                                        (a.min(k.value), b.max(k.value))
                                    });
                                if t.keys.len() > 1 {
                                    let span = (hi - lo).max(1e-9);
                                    let pts: Vec<Pos2> = (0..=80)
                                        .map(|i| {
                                            let f = i as f32 / 80.0 * last;
                                            let val = t
                                                .value_at(f as f64, v.timeline.interp)
                                                .unwrap_or(lo);
                                            let ny = 1.0 - ((val - lo) / span) as f32;
                                            Pos2::new(x_of(f), y + 6.0 + ny * (row_h() - 12.0))
                                        })
                                        .collect();
                                    p.add(egui::Shape::line(
                                        pts,
                                        Stroke::new(1.5, accent.base.gamma_multiply(0.45)),
                                    ));
                                }
                                for k in &t.keys {
                                    let c = Pos2::new(x_of(k.frame as f32), cy);
                                    let on = k.frame == v.frame;
                                    let d = 6.0;
                                    p.add(egui::Shape::convex_polygon(
                                        vec![
                                            c + Vec2::new(0.0, -d),
                                            c + Vec2::new(d, 0.0),
                                            c + Vec2::new(0.0, d),
                                            c + Vec2::new(-d, 0.0),
                                        ],
                                        if on { theme::TEXT } else { accent.base },
                                        Stroke::new(1.0, theme::PANEL),
                                    ));
                                    let hit = Rect::from_center_size(
                                        c,
                                        Vec2::splat(if theme::touch() { 32.0 } else { 14.0 }),
                                    );
                                    let kr = ui.interact(
                                        hit,
                                        ui.scope_id().with((path, k.frame)),
                                        Sense::click(),
                                    );
                                    if kr.clicked() {
                                        seek = Some(k.frame);
                                    }
                                    if kr.secondary_clicked() {
                                        remove_key = Some((path.clone(), k.frame));
                                    }
                                    kr.on_hover_text(crate::trf!(
                                        "Fotogramma {} · {:.3}\nClic: vai · tasto destro: elimina",
                                        "Frame {} · {:.3}\nClick: go · right-click: delete",
                                        k.frame + 1,
                                        k.value
                                    ));
                                }
                            }
                            y += row_h();
                        }
                        // Playhead.
                        let px = x_of(v.frame as f32);
                        p.vline(
                            px,
                            rect.y_range(),
                            Stroke::new(2.0, Color32::from_rgb(0xFC, 0xEE, 0xC8)),
                        );
                        p.add(egui::Shape::convex_polygon(
                            vec![
                                Pos2::new(px - 6.0, rect.top()),
                                Pos2::new(px + 6.0, rect.top()),
                                Pos2::new(px, rect.top() + 10.0),
                            ],
                            Color32::from_rgb(0xFC, 0xEE, 0xC8),
                            Stroke::NONE,
                        ));
                        // Scrub on the ruler and clip rows.
                        if let Some(pos) = resp.interact_pointer_pos() {
                            if (resp.clicked() || resp.dragged())
                                && pos.y < rect.top() + RULER_H + CLIP_H
                            {
                                let f = ((pos.x - x0) / width * last).round().clamp(0.0, last);
                                if f as u32 != v.frame {
                                    seek = Some(f as u32);
                                }
                            }
                        }
                    });
            });
        });

    let frame = v.frame;
    if let Some(p) = remove_track {
        v.timeline.tracks.retain(|t| t.path != p);
    }
    if let Some((p, f)) = remove_key {
        v.timeline.track_mut(&p).remove(f);
        v.timeline.tracks.retain(|t| !t.keys.is_empty());
    }
    if let Some(p) = add_key {
        if let Some(val) = timeline::get(&settings, &p) {
            v.timeline.track_mut(&p).set(frame, val);
        }
    }
    if let Some(f) = seek {
        v.playing = false;
        v.seek_to = Some(f);
    }
}

fn label_row(ui: &mut egui::Ui, h: f32, add: impl FnOnce(&mut egui::Ui)) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(label_w(), h), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.top(),
        Stroke::new(1.0, Color32::from_rgb(0x1F, 0x1F, 0x26)),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(Vec2::new(12.0, 0.0)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    child.spacing_mut().item_spacing.x = 6.0;
    add(&mut child);
    ui.painter().vline(
        rect.right(),
        rect.y_range(),
        Stroke::new(1.0, theme::BORDER),
    );
}

/// Values that can get a first keyframe, those of the current mode first.
fn animatable_candidates(settings: &dither_core::Settings, taken: &[String]) -> Vec<String> {
    let mode_ok = |p: &str| match settings.mode {
        dither_core::Mode::Dither => !p.starts_with("/ascii") && !p.starts_with("/shapes"),
        dither_core::Mode::Ascii => {
            !p.starts_with("/algorithm") && !p.starts_with("/shapes") && p != "/scale"
        }
        dither_core::Mode::Shapes => {
            !p.starts_with("/algorithm") && !p.starts_with("/ascii") && p != "/scale"
        }
        dither_core::Mode::Clean => {
            !p.starts_with("/algorithm")
                && !p.starts_with("/ascii")
                && !p.starts_with("/shapes")
                && p != "/scale"
        }
    };
    let rank = |p: &str| match p.split('/').nth(1) {
        Some("algorithm" | "ascii" | "shapes" | "light") => 0,
        Some("scale") => 1,
        Some("adjustments") => 2,
        _ => 3,
    };
    let mut candidates: Vec<String> = timeline::animatable(settings)
        .into_iter()
        .filter(|p| !taken.contains(p) && mode_ok(p))
        .collect();
    candidates.sort_by_key(|p| rank(p));
    candidates
}

/// Short label for an animatable settings path.
fn param_label(settings: &dither_core::Settings, path: &str) -> String {
    let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    let key = parts.last().copied().unwrap_or("");
    let name = match key {
        "strength" => t("Intensità", "Intensity"),
        "spread" => t("Ampiezza soglia", "Threshold spread"),
        "cell" => t("Dimensione cella", "Cell size"),
        "angle" => t("Angolo", "Angle"),
        "spacing" => t("Distanza linee", "Line spacing"),
        "amplitude" => t("Ampiezza onda", "Wave amplitude"),
        "frequency" => t("Frequenza", "Frequency"),
        "smoothing" => t("Semplificazione", "Simplification"),
        "scale" => t("Scala pixel", "Pixel scale"),
        "brightness" => t("Luminosità", "Brightness"),
        "exposure" => t("Esposizione", "Exposure"),
        "contrast" => t("Contrasto", "Contrast"),
        "gamma" => "Gamma",
        "saturation" => t("Saturazione", "Saturation"),
        "blur" => t("Sfocatura", "Blur"),
        "sharpen" => t("Nitidezza", "Sharpen"),
        "rotation" => t("Rotazione", "Rotation"),
        "offset_x" => t("Spostamento X", "Offset X"),
        "offset_y" => t("Spostamento Y", "Offset Y"),
        "threshold" => t("Soglia", "Threshold"),
        "radius" => t("Raggio", "Radius"),
        "intensity" => t("Intensità", "Intensity"),
        "quality" => t("Qualità", "Quality"),
        "corruption" => t("Corruzione", "Corruption"),
        "low" => t("Minimo", "Minimum"),
        "high" => t("Massimo", "Maximum"),
        "max_shift" => t("Spostamento massimo", "Maximum shift"),
        "probability" => t("Probabilità", "Probability"),
        "band" => t("Altezza bande", "Band height"),
        "seed" => t("Seme", "Seed"),
        "offset" => t("Spostamento caratteri", "Character offset"),
        "size" => t("Dimensione", "Size"),
        "feather" => t("Sfumatura fasce", "Band feather"),
        "tone" => t("Tono", "Tone"),
        "highlights" => t("Luci", "Highlights"),
        "hue" => t("Tonalità", "Hue"),
        "denoise" => t("Riduzione rumore", "Noise reduction"),
        "falloff" => t("Attenuazione", "Falloff"),
        "length" => t("Lunghezza scie", "Trail length"),
        "stagger" => t("Sfalsamento", "Stagger"),
        "gleam" => t("Ombra ↔ luce", "Shadow ↔ light"),
        "density" => t("Quantità", "Amount"),
        "depth" => t("Profondità", "Depth"),
        "direction" => t("Direzione", "Direction"),
        "wind" => t("Vento", "Wind"),
        "sway" => t("Ondeggiamento", "Sway"),
        "pixel" => "Pixel",
        "loop_frames" => t("Ciclo continuo", "Seamless loop"),
        "opacity" => t("Opacità", "Opacity"),
        "zoom" => "Zoom",
        "center_x" => t("Centro X", "Centre X"),
        "center_y" => t("Centro Y", "Centre Y"),
        "amount" => t("Quantità", "Amount"),
        "softness" => t("Morbidezza", "Softness"),
        "distance" => t("Distanza", "Distance"),
        "red" => t("Rosso", "Red"),
        "green" => t("Verde", "Green"),
        "blue" => t("Blu", "Blue"),
        "toner" => t("Polvere di toner", "Toner dust"),
        "streaks" => t("Strisce", "Streaks"),
        "block_shift" => t("Righe di blocchi spostate", "Shifted block rows"),
        "channel_swap" => t("Canali scambiati", "Swapped channels"),
        "scanline_offset" => t("Linee sfalsate", "Offset lines"),
        "block_scramble" => t("Blocchi rimescolati", "Scrambled blocks"),
        "interlace" => t("Interlacciamento rotto", "Broken interlace"),
        "rotation_jitter" => t("Rotazione casuale", "Random rotation"),
        "flicker" => t("Sfarfallio", "Flicker"),
        "aspect" => t("Proporzione", "Aspect ratio"),
        "black" => t("Punto del nero", "Black point"),
        "phase" => t("Fase", "Phase"),
        "wavelength" => t("Lunghezza d'onda", "Wavelength"),
        "period" => t("Periodo", "Period"),
        "split" => t("Separazione colori", "Colour split"),
        "darkness" => t("Scurimento", "Darkening"),
        "phosphor" => t("Fosfori RGB", "RGB phosphors"),
        "roll" => t("Scorrimento", "Roll"),
        "bits" => t("Bit per canale", "Bits per channel"),
        "position" => t("Posizione banda", "Band position"),
        "shift" => t("Slittamento", "Slip"),
        "noise" => t("Rumore", "Noise"),
        "bleed" => t("Sbavatura colore", "Colour bleed"),
        "canvas" => t("Tela", "Canvas"),
        "strokes" => t("Segni del pennello", "Brush marks"),
        "white" => t("Punto del bianco", "White point"),
        "x" => t("Posizione X", "Position X"),
        "line_scale" => t("Spessore linee", "Line scale"),
        "orb_count" => t("Numero orbi", "Orb count"),
        "orb_size" => t("Dimensione orbi", "Orb size"),
        "orb_intensity" => t("Intensità orbi", "Orb intensity"),
        "orb_random" => t("Casualità orbi", "Orb random"),
        "orb_offset" => t("Spostamento orbi", "Orb offset"),
        "block" => t("Blocco", "Block"),
        "glitch" => t("Blocchi spostati", "Shifted blocks"),
        "speed" => t("Velocità", "Speed"),
        "y" => t("Posizione Y", "Position Y"),
        "rays" => t("Raggi", "Rays"),
        "streak" => t("Striscia anamorfica", "Anamorphic streak"),
        "halo" => t("Alone", "Halo"),
        "ghosts" => t("Riflessi", "Ghosts"),
        "horizon_y" => t("Altezza orizzonte", "Horizon height"),
        "sun_x" => t("Sole X", "Sun X"),
        "sun_y" => t("Sole Y", "Sun Y"),
        "sun_size" => t("Dimensione sole", "Sun size"),
        "haze" => t("Foschia", "Haze"),
        "clouds" => t("Nuvole", "Clouds"),
        "cloud_scale" => t("Scala nuvole", "Cloud scale"),
        "time" => t("Tempo", "Time"),
        "height" => t("Altezza", "Height"),
        "count" => t("Quantità", "Amount"),
        "jitter" => t("Variazione", "Variation"),
        "glow" => t("Bagliore", "Glow"),
        "drift_x" => t("Deriva X", "Drift X"),
        "drift_y" => t("Deriva Y", "Drift Y"),
        "twinkle" => t("Scintillio", "Twinkle"),
        other => other,
    };
    match parts.first().copied() {
        Some("effects") => {
            let i: usize = parts.get(1).and_then(|s| s.parse().ok()).unwrap_or(0);
            let fx = settings
                .effects
                .get(i)
                .map(|l| crate::ui_effects::effect_label(&l.effect))
                .unwrap_or(t("Effetto", "Effect"));
            format!("{fx} · {name}")
        }
        Some("adjustments") => crate::trf!("Immagine · {name}", "Image · {name}"),
        Some("light") => {
            let i: usize = parts.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
            let g = settings
                .light
                .layers
                .get(i)
                .map(|l| crate::ui_light::generator_label(&l.generator))
                .unwrap_or(t("Luce", "Light"));
            format!("{g} · {name}")
        }
        Some("ascii") => format!("ASCII · {name}"),
        Some("shapes") if parts.get(1) == Some(&"bands") => {
            let i: usize = parts.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
            crate::trf!(
                "Forme · fascia {} · {name}",
                "Shapes · band {} · {name}",
                i + 1
            )
        }
        Some("shapes") if parts.get(1) == Some(&"stops") => {
            let i: usize = parts.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
            crate::trf!(
                "Forme · inizio fascia {}",
                "Shapes · start of band {}",
                i + 2
            )
        }
        Some("shapes") => crate::trf!("Forme · {name}", "Shapes · {name}"),
        _ => name.to_string(),
    }
}
