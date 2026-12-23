//! Effect stack and the parameter editors of each effect.

use crate::catalog;
use crate::files;
use crate::i18n::t;
use crate::theme::{self, Accent};
use crate::widgets::fmt::{deg, num, pct, px, px_u};
use crate::widgets::{self, check, row, seed, slider_f32, slider_u32};
use dither_core::effects::{Axis, BlendMode, FlakeShape, Group, Texture, SNOW_COLORS};
use dither_core::{Effect, Layer, Stage};
use eframe::egui::{self, RichText, Ui};

/// The effect stack editor: grouped by stage, drag the ⋮⋮ handle to reorder (also
/// across stages), click a row to edit it. Returns true if anything changed.
pub fn effect_stack(
    ui: &mut Ui,
    accent: Accent,
    layers: &mut Vec<Layer>,
    selected: &mut Option<usize>,
) -> bool {
    let mut changed = false;
    let mut moved: Option<(usize, usize, Stage)> = None; // (from, to index, new stage)
    let mut remove = None;

    for stage in [Stage::Before, Stage::After] {
        widgets::overline(
            ui,
            if stage == Stage::Before {
                t("Prima del dither", "Before the dither")
            } else {
                t("Dopo il dither", "After the dither")
            },
        );
        let idxs: Vec<usize> = (0..layers.len())
            .filter(|&i| layers[i].stage == stage)
            .collect();
        // Drop zone for an empty stage (or the end of it).
        let zone = ui.dnd_drop_zone::<usize, ()>(egui::Frame::new(), |ui| {
            ui.set_min_size(egui::vec2(
                ui.available_width(),
                if idxs.is_empty() { 26.0 } else { 0.0 },
            ));
            if idxs.is_empty() {
                ui.label(
                    RichText::new(t("Nessun effetto", "No effects"))
                        .small()
                        .color(theme::TEXT_FAINT),
                );
            }
            for &i in &idxs {
                let is_sel = *selected == Some(i);
                let row = egui::Frame::new()
                    .fill(if is_sel { theme::HOVER } else { theme::CONTROL })
                    .stroke(egui::Stroke::new(
                        1.0,
                        if is_sel {
                            theme::BORDER_STRONG
                        } else {
                            theme::BORDER
                        },
                    ))
                    .corner_radius(8)
                    .inner_margin(egui::Margin {
                        left: 6,
                        right: 6,
                        top: 6,
                        bottom: 6,
                    })
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let handle = ui
                                .dnd_drag_source(egui::Id::unique(("fx-drag", i)), i, |ui| {
                                    if theme::touch() {
                                        ui.add_space(6.0);
                                    }
                                    ui.label(
                                        RichText::new("⋮⋮")
                                            .size(theme::hit(13.0).min(22.0))
                                            .color(theme::TEXT_FAINT),
                                    );
                                })
                                .response;
                            handle.on_hover_cursor(egui::CursorIcon::Grab);
                            let l = &mut layers[i];
                            let name = RichText::new(effect_label(&l.effect)).color(if l.enabled {
                                theme::TEXT
                            } else {
                                theme::TEXT_FAINT
                            });
                            if ui
                                .add(egui::Label::new(name).sense(egui::Sense::click()))
                                .clicked()
                            {
                                *selected = if is_sel { None } else { Some(i) };
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if widgets::small_button(ui, "✕")
                                        .on_hover_text(t("Rimuovi", "Remove"))
                                        .clicked()
                                    {
                                        remove = Some(i);
                                    }
                                    changed |= widgets::toggle(ui, accent, &mut l.enabled)
                                        .on_hover_text(t("Attiva o disattiva", "Turn on or off"))
                                        .changed();
                                },
                            );
                        });
                        if is_sel {
                            ui.add_space(6.0);
                            changed |= effect_params(ui, &mut layers[i].effect);
                        }
                    })
                    .response;
                if let Some(from) = row.dnd_release_payload::<usize>() {
                    moved = Some((*from, i, stage));
                }
                ui.add_space(2.0);
            }
        });
        if let Some(from) = zone.1 {
            // Dropped on the stage but not on a row: append to this stage.
            moved = Some((*from, usize::MAX, stage));
        }
    }

    if let Some((from, to, stage)) = moved {
        if from < layers.len() && from != to {
            let mut l = layers.remove(from);
            l.stage = stage;
            let to = if to == usize::MAX {
                layers.len()
            } else if to > from {
                to - 1
            } else {
                to
            };
            let to = to.min(layers.len());
            layers.insert(to, l);
            *selected = Some(to);
            changed = true;
        } else if from < layers.len() && layers[from].stage != stage {
            layers[from].stage = stage;
            changed = true;
        }
    }
    if let Some(i) = remove {
        log::debug!("effect removed: {}", effect_label(&layers[i].effect));
        layers.remove(i);
        *selected = None;
        changed = true;
    }

    ui.add_space(4.0);
    let add = widgets::dashed(ui, t("+ Aggiungi effetto", "+ Add effect"));
    changed |= add_menu(&add, layers, selected);
    changed
}

/// The searchable effect menu under `button`: the picked effect is appended (and
/// selected). Returns true if one was added.
pub fn add_menu(
    button: &egui::Response,
    layers: &mut Vec<Layer>,
    selected: &mut Option<usize>,
) -> bool {
    let mut changed = false;
    egui::Popup::menu(button)
        .width(260.0)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            let qid = ui.make_persistent_id("fx-search");
            let mut q: String = ui.data_mut(|d| d.get_temp(qid)).unwrap_or_default();
            let r = ui.add(
                egui::TextEdit::singleline(&mut q)
                    .hint_text(t("Cerca un effetto…", "Search effects…"))
                    .margin(egui::Margin::symmetric(
                        8,
                        if theme::touch() { 13 } else { 3 },
                    ))
                    .desired_width(f32::INFINITY),
            );
            if !theme::touch() && !r.has_focus() && q.is_empty() {
                r.request_focus();
            }
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
            let ql = q.to_lowercase();
            let all: Vec<Effect> = Effect::all()
                .into_iter()
                .filter(|e| ql.is_empty() || effect_label(e).to_lowercase().contains(&ql))
                .collect();
            let mut add_one = None;
            if enter {
                add_one = all.first().cloned();
            }
            egui::ScrollArea::vertical()
                .max_height(380.0)
                .show(ui, |ui| {
                    for g in Group::ALL {
                        let items: Vec<&Effect> = all.iter().filter(|e| e.group() == g).collect();
                        if items.is_empty() {
                            continue;
                        }
                        widgets::overline(ui, group_label(g));
                        for e in items {
                            if ui
                                .add(
                                    egui::Button::new(effect_label(e))
                                        .fill(egui::Color32::TRANSPARENT)
                                        .min_size(egui::vec2(
                                            ui.available_width(),
                                            theme::hit(26.0),
                                        )),
                                )
                                .clicked()
                            {
                                add_one = Some(e.clone());
                            }
                        }
                    }
                    if all.is_empty() {
                        ui.label(
                            RichText::new(t("Nessun effetto trovato.", "No effect found."))
                                .color(theme::TEXT_MUTED),
                        );
                    }
                });
            if let Some(e) = add_one {
                log::debug!("effect added: {}", e.label());
                layers.push(Layer::new(e));
                *selected = Some(layers.len() - 1);
                changed = true;
                q.clear();
                ui.close();
            }
            ui.data_mut(|d| d.insert_temp(qid, q));
        });
    changed
}

fn group_label(g: Group) -> &'static str {
    match g {
        Group::Glow => t("Luce", "Light"),
        Group::Lens => t("Colore e lente", "Colour and lens"),
        Group::Glitch => "Glitch",
        Group::Texture => t("Grana e texture", "Grain and texture"),
        Group::Animated => t("Animati", "Animated"),
    }
}

pub fn effect_label(e: &Effect) -> &'static str {
    match e {
        Effect::ChromaticAberration { .. } => t("Aberrazione cromatica", "Chromatic aberration"),
        Effect::Glow { .. } => t("Bagliore", "Glow"),
        Effect::JpegGlitch { .. } => t("Glitch JPEG", "JPEG glitch"),
        Effect::PixelSort { .. } => "Pixel sort",
        Effect::RowShift { .. } => t("Spostamento righe", "Row shift"),
        Effect::Paper { .. } => t("Texture carta", "Paper texture"),
        Effect::Noise { .. } => t("Rumore", "Noise"),
        Effect::EpsilonGlow { .. } => "Epsilon Glow",
        Effect::NeoGlow { .. } => t("Neo Glow (scie)", "Neo Glow (trails)"),
        Effect::Tint { .. } => t("Tinta", "Tint"),
        Effect::Lut { .. } => "LUT",
        Effect::LensCurve { .. } => t("Curva lente", "Lens curve"),
        Effect::Vignette { .. } => t("Vignettatura", "Vignette"),
        Effect::Grain { .. } => t("Grana pellicola", "Film grain"),
        Effect::ChannelShift { .. } => t("Spostamento canali RGB", "RGB channel shift"),
        Effect::Subtexture { .. } => t("Sottotrama", "Subtexture"),
        Effect::Photocopy { .. } => t("Fotocopia", "Photocopy"),
        Effect::Waveform { .. } => "Waveform",
        Effect::Scanlines { .. } => t("Linee CRT", "CRT scanlines"),
        Effect::BitCrush { .. } => "Bit crush",
        Effect::Vhs { .. } => t("Tracking VHS", "VHS tracking"),
        Effect::Paint { .. } => t("Pittura (mixed media)", "Paint (mixed media)"),
        Effect::TemporalVariation { .. } => t("Variazione temporale", "Temporal variation"),
        Effect::Snow { .. } => t("Neve", "Snow"),
    }
}

fn flake_label(f: FlakeShape) -> &'static str {
    match f {
        FlakeShape::Round => t("Tondi", "Round"),
        FlakeShape::Crystal => t("Cristalli", "Crystals"),
        FlakeShape::Heart => t("Cuori", "Hearts"),
        FlakeShape::Star => t("Stelle", "Stars"),
        FlakeShape::Diamond => t("Rombi", "Diamonds"),
        FlakeShape::Square => t("Quadrati", "Squares"),
        FlakeShape::Petal => t("Petali", "Petals"),
    }
}

/// The colours mixed in the snow: the first is always there, the others come and go.
fn flake_colors(ui: &mut Ui, first: &mut String, more: &mut Vec<String>) -> bool {
    let white = dither_core::Rgb(255, 255, 255);
    let mut c = false;
    row(ui, t("Colori", "Colours"), |ui| {
        ui.spacing_mut().interact_size.x = 22.0;
        ui.spacing_mut().item_spacing.x = 4.0;
        // The row runs right to left.
        if more.len() + 1 < SNOW_COLORS
            && widgets::small_button(ui, "+")
                .on_hover_text(t(
                    "Aggiungi un colore: ogni fiocco ne prende uno a caso",
                    "Add a colour: each flake takes one at random",
                ))
                .clicked()
        {
            const NEXT: [&str; SNOW_COLORS - 1] = [
                "#ff5a7a", "#ffd166", "#4cc9f0", "#b794f6", "#a3e635", "#ff7a45", "#ff9ecf",
            ];
            more.push(NEXT[more.len()].into());
            c = true;
        }
        if !more.is_empty()
            && widgets::small_button(ui, "−")
                .on_hover_text(t("Togli l'ultimo colore", "Remove the last colour"))
                .clicked()
        {
            more.pop();
            c = true;
        }
        for hex in more.iter_mut().rev() {
            c |= widgets::hex_color(ui, hex, white);
        }
        c |= widgets::hex_color(ui, first, white);
    });
    c
}

fn texture_label(tex: Texture) -> &'static str {
    match tex {
        Texture::Lines => t("Righe", "Lines"),
        Texture::Dots => t("Puntini", "Dots"),
        Texture::Grid => t("Griglia", "Grid"),
        Texture::Diagonal => t("Diagonali", "Diagonals"),
        Texture::Crosshatch => t("Tratteggio incrociato", "Crosshatch"),
        Texture::Noise => t("Rumore", "Noise"),
    }
}

fn axis_picker(ui: &mut Ui, axis: &mut Axis) -> bool {
    row(ui, t("Asse", "Axis"), |ui| {
        widgets::segmented(
            ui,
            axis,
            &[
                (Axis::Horizontal, t("Orizz.", "Horiz.")),
                (Axis::Vertical, "Vert."),
                (Axis::Both, t("Entrambi", "Both")),
            ],
        )
    })
}

fn effect_params(ui: &mut Ui, e: &mut Effect) -> bool {
    let mut c = false;
    match e {
        Effect::ChromaticAberration {
            offset_x,
            offset_y,
            radial,
        } => {
            c |= slider_f32(
                ui,
                t("Spostamento X", "Offset X"),
                offset_x,
                -30.0..=30.0,
                3.0,
                px,
            );
            c |= slider_f32(
                ui,
                t("Spostamento Y", "Offset Y"),
                offset_y,
                -30.0..=30.0,
                0.0,
                px,
            );
            c |= check(
                ui,
                t(
                    "Radiale (cresce verso i bordi)",
                    "Radial (grows towards the edges)",
                ),
                radial,
            );
        }
        Effect::Glow {
            threshold,
            radius,
            intensity,
        } => {
            c |= slider_f32(ui, t("Soglia", "Threshold"), threshold, 0.0..=1.0, 0.6, num);
            c |= slider_u32(ui, t("Raggio", "Radius"), radius, 1..=60, 8, |v| {
                format!("{v} px")
            });
            c |= slider_f32(
                ui,
                t("Intensità", "Intensity"),
                intensity,
                0.0..=3.0,
                0.8,
                num,
            );
        }
        Effect::JpegGlitch {
            quality,
            corruption,
            seed: s,
            block_shift,
            channel_swap,
            scanline_offset,
            block_scramble,
            interlace,
        } => {
            c |= slider_f32(
                ui,
                t("Qualità", "Quality"),
                quality,
                1.0..=100.0,
                15.0,
                |v| format!("{v:.0}"),
            );
            c |= slider_f32(
                ui,
                t("Blocchi corrotti", "Corrupted blocks"),
                corruption,
                0.0..=1.0,
                0.05,
                pct,
            );
            c |= slider_f32(
                ui,
                t("Righe di blocchi spostate", "Shifted block rows"),
                block_shift,
                0.0..=1.0,
                0.0,
                pct,
            );
            c |= slider_f32(
                ui,
                t("Canali scambiati", "Swapped channels"),
                channel_swap,
                0.0..=1.0,
                0.0,
                pct,
            );
            c |= slider_f32(
                ui,
                t("Linee sfalsate", "Offset lines"),
                scanline_offset,
                0.0..=1.0,
                0.0,
                pct,
            );
            c |= slider_f32(
                ui,
                t("Blocchi rimescolati", "Scrambled blocks"),
                block_scramble,
                0.0..=1.0,
                0.0,
                pct,
            );
            c |= slider_f32(
                ui,
                t("Interlacciamento rotto", "Broken interlace"),
                interlace,
                0.0..=1.0,
                0.0,
                pct,
            );
            c |= seed(ui, s);
        }
        Effect::PixelSort {
            low,
            high,
            vertical,
            reverse,
        } => {
            c |= slider_f32(
                ui,
                t("Da luminosità", "From brightness"),
                low,
                0.0..=1.0,
                0.25,
                num,
            );
            c |= slider_f32(
                ui,
                t("A luminosità", "By brightness"),
                high,
                0.0..=1.0,
                0.8,
                num,
            );
            c |= check(ui, t("Verticale", "Vertical"), vertical);
            c |= check(ui, t("Ordine inverso", "Reverse order"), reverse);
        }
        Effect::RowShift {
            max_shift,
            probability,
            band,
            seed: s,
        } => {
            c |= slider_f32(
                ui,
                t("Spostamento massimo", "Maximum shift"),
                max_shift,
                0.0..=1.0,
                0.08,
                pct,
            );
            c |= slider_f32(
                ui,
                t("Probabilità", "Probability"),
                probability,
                0.0..=1.0,
                0.15,
                pct,
            );
            c |= slider_u32(
                ui,
                t("Altezza fascia", "Band height"),
                band,
                1..=100,
                6,
                |v| format!("{v} px"),
            );
            c |= seed(ui, s);
        }
        Effect::Paper {
            strength,
            scale,
            seed: s,
        } => {
            c |= slider_f32(
                ui,
                t("Intensità", "Intensity"),
                strength,
                0.0..=1.0,
                0.25,
                pct,
            );
            c |= slider_f32(ui, t("Scala", "Scale"), scale, 0.1..=8.0, 1.0, num);
            c |= seed(ui, s);
        }
        Effect::Noise {
            amount,
            monochrome,
            seed: s,
        } => {
            c |= slider_f32(ui, t("Quantità", "Amount"), amount, 0.0..=1.0, 0.15, pct);
            c |= check(ui, t("Monocromatico", "Monochrome"), monochrome);
            c |= seed(ui, s);
        }
        Effect::EpsilonGlow {
            threshold,
            radius,
            intensity,
            aspect,
            angle,
            falloff,
        } => {
            c |= slider_f32(
                ui,
                t("Soglia", "Threshold"),
                threshold,
                0.0..=1.0,
                0.55,
                num,
            );
            c |= slider_u32(ui, t("Raggio", "Radius"), radius, 1..=64, 16, |v| {
                format!("{v} px")
            });
            c |= slider_f32(
                ui,
                t("Intensità", "Intensity"),
                intensity,
                0.0..=3.0,
                1.0,
                num,
            );
            c |= slider_f32(
                ui,
                t("Allungamento", "Stretch"),
                aspect,
                0.2..=8.0,
                3.0,
                |v| format!("{v:.1}×"),
            );
            c |= slider_f32(
                ui,
                t("Direzione", "Direction"),
                angle,
                -90.0..=90.0,
                0.0,
                deg,
            );
            c |= slider_f32(
                ui,
                t("Attenuazione", "Falloff"),
                falloff,
                0.0..=1.0,
                0.3,
                pct,
            );
        }
        Effect::NeoGlow {
            axis,
            length,
            offset,
            stagger,
            gleam,
            falloff,
            seed: s,
        } => {
            c |= axis_picker(ui, axis);
            c |= slider_u32(
                ui,
                t("Lunghezza scie", "Trail length"),
                length,
                1..=400,
                40,
                |v| format!("{v} px"),
            );
            let mut o = *offset as f32;
            if slider_f32(
                ui,
                t("Distacco", "Separation"),
                &mut o,
                -100.0..=100.0,
                0.0,
                px,
            ) {
                *offset = o.round() as i32;
                c = true;
            }
            c |= slider_f32(
                ui,
                t("Sfalsamento", "Stagger"),
                stagger,
                0.0..=1.0,
                0.4,
                pct,
            );
            c |= slider_f32(
                ui,
                t("Ombra ↔ luce", "Shadow ↔ light"),
                gleam,
                -1.0..=1.0,
                0.7,
                |v| format!("{v:+.2}"),
            );
            c |= slider_f32(
                ui,
                t("Attenuazione", "Falloff"),
                falloff,
                0.0..=1.0,
                0.3,
                pct,
            );
            c |= seed(ui, s);
        }
        Effect::Tint {
            color,
            blend,
            opacity,
        } => {
            row(ui, t("Colore", "Colour"), |ui| {
                let col = dither_core::Rgb::from_hex(color).unwrap_or(dither_core::Rgb(255, 0, 0));
                let mut c32 = egui::Color32::from_rgb(col.0, col.1, col.2);
                if egui::color_picker::color_edit_button_srgba(
                    ui,
                    &mut c32,
                    egui::color_picker::Alpha::Opaque,
                )
                .changed()
                {
                    *color = dither_core::Rgb(c32.r(), c32.g(), c32.b()).to_hex();
                    c = true;
                }
            });
            row(ui, t("Fusione", "Blend"), |ui| {
                egui::ComboBox::from_id_salt("tint-blend")
                    .selected_text(catalog::blend_label(*blend))
                    .show_ui(ui, |ui| {
                        for m in BlendMode::ALL {
                            c |= ui
                                .selectable_value(blend, m, catalog::blend_label(m))
                                .changed();
                        }
                    });
            });
            c |= slider_f32(ui, t("Opacità", "Opacity"), opacity, 0.0..=1.0, 0.6, pct);
        }
        Effect::Lut {
            lut,
            intensity,
            interpolation,
        } => {
            row(ui, t("Tabella", "Table"), |ui| {
                let key = ui.scope_id().with("lut");
                if ui.button(t("Carica LUT…", "Load LUT…")).clicked() {
                    files::Dialog::new()
                        .filter("LUT (.cube, .3dl, HALD .png)", &["cube", "3dl", "png"])
                        .open(key);
                }
                if let Some(path) = files::take(key) {
                    match dither_core::lut::load_file(&path.to_string_lossy()) {
                        Ok(l) => {
                            *lut = l;
                            c = true;
                        }
                        Err(e) => log::warn!("LUT non caricata: {e}"),
                    }
                }
            });
            ui.label(
                RichText::new(if lut.is_identity() {
                    t("Nessuna LUT caricata", "No LUT loaded").to_string()
                } else {
                    format!("{} · {}³", lut.title, lut.size())
                })
                .small()
                .color(theme::TEXT_MUTED),
            );
            c |= slider_f32(
                ui,
                t("Intensità", "Intensity"),
                intensity,
                0.0..=1.0,
                1.0,
                pct,
            );
            row(ui, t("Interpolazione", "Interpolation"), |ui| {
                egui::ComboBox::from_id_salt("lut-interp")
                    .selected_text(interpolation.label())
                    .show_ui(ui, |ui| {
                        for m in dither_core::Interpolation::ALL {
                            c |= ui.selectable_value(interpolation, m, m.label()).changed();
                        }
                    });
            });
        }
        Effect::LensCurve {
            strength,
            zoom,
            center_x,
            center_y,
            axis,
        } => {
            c |= slider_f32(
                ui,
                t("Curvatura", "Curvature"),
                strength,
                -1.0..=1.0,
                0.3,
                |v| format!("{v:+.2}"),
            );
            c |= slider_f32(ui, "Zoom", zoom, 0.5..=2.0, 1.05, |v| format!("{v:.2}×"));
            c |= slider_f32(ui, t("Centro X", "Centre X"), center_x, 0.0..=1.0, 0.5, pct);
            c |= slider_f32(ui, t("Centro Y", "Centre Y"), center_y, 0.0..=1.0, 0.5, pct);
            c |= axis_picker(ui, axis);
        }
        Effect::Vignette {
            amount,
            size,
            softness,
        } => {
            c |= slider_f32(ui, t("Quantità", "Amount"), amount, -1.0..=1.0, 0.6, |v| {
                format!("{v:+.2}")
            });
            c |= slider_f32(ui, t("Inizio", "Start"), size, 0.0..=1.0, 0.45, pct);
            c |= slider_f32(
                ui,
                t("Morbidezza", "Softness"),
                softness,
                0.0..=1.0,
                0.6,
                pct,
            );
        }
        Effect::Grain {
            amount,
            size,
            monochrome,
            seed: s,
        } => {
            c |= slider_f32(ui, t("Quantità", "Amount"), amount, 0.0..=1.0, 0.2, pct);
            c |= slider_f32(
                ui,
                t("Dimensione grana", "Grain size"),
                size,
                0.5..=8.0,
                1.5,
                |v| format!("{v:.1} px"),
            );
            c |= check(ui, t("Monocromatica", "Monochromatic"), monochrome);
            c |= seed(ui, s);
        }
        Effect::ChannelShift {
            distance,
            angle,
            red,
            green,
            blue,
        } => {
            c |= slider_f32(ui, t("Distanza", "Distance"), distance, 0.0..=40.0, 4.0, px);
            c |= slider_f32(ui, t("Angolo", "Angle"), angle, -180.0..=180.0, 0.0, deg);
            let signed = |v: f32| format!("{v:+.2}");
            c |= slider_f32(ui, t("Rosso", "Red"), red, -1.0..=1.0, 1.0, signed);
            c |= slider_f32(ui, t("Verde", "Green"), green, -1.0..=1.0, 0.0, signed);
            c |= slider_f32(ui, t("Blu", "Blue"), blue, -1.0..=1.0, -1.0, signed);
        }
        Effect::Subtexture {
            pattern,
            scale,
            strength,
            angle,
        } => {
            row(ui, t("Motivo", "Pattern"), |ui| {
                egui::ComboBox::from_id_salt("subtexture")
                    .selected_text(texture_label(*pattern))
                    .show_ui(ui, |ui| {
                        for t in Texture::ALL {
                            c |= ui.selectable_value(pattern, t, texture_label(t)).changed();
                        }
                    });
            });
            c |= slider_f32(ui, t("Scala", "Scale"), scale, 1.0..=40.0, 4.0, px);
            c |= slider_f32(
                ui,
                t("Intensità", "Intensity"),
                strength,
                0.0..=1.0,
                0.35,
                pct,
            );
            c |= slider_f32(ui, t("Angolo", "Angle"), angle, -90.0..=90.0, 0.0, deg);
        }
        Effect::Photocopy {
            contrast,
            toner,
            streaks,
            seed: s,
        } => {
            c |= slider_f32(
                ui,
                t("Contrasto", "Contrast"),
                contrast,
                0.0..=1.0,
                0.6,
                pct,
            );
            c |= slider_f32(
                ui,
                t("Polvere di toner", "Toner dust"),
                toner,
                0.0..=1.0,
                0.4,
                pct,
            );
            c |= slider_f32(ui, t("Strisce", "Streaks"), streaks, 0.0..=1.0, 0.4, pct);
            c |= seed(ui, s);
        }
        Effect::Waveform {
            amplitude,
            frequency,
            phase,
            jitter,
            split,
            seed: s,
        } => {
            c |= slider_f32(
                ui,
                t("Ampiezza", "Amplitude"),
                amplitude,
                0.0..=80.0,
                12.0,
                px,
            );
            c |= slider_f32(
                ui,
                t("Frequenza", "Frequency"),
                frequency,
                0.1..=40.0,
                3.0,
                num,
            );
            c |= slider_f32(ui, t("Fase", "Phase"), phase, 0.0..=1.0, 0.0, pct);
            c |= slider_f32(ui, t("Disturbo", "Jitter"), jitter, 0.0..=1.0, 0.3, pct);
            c |= slider_f32(
                ui,
                t("Separazione colori", "Colour split"),
                split,
                0.0..=2.0,
                0.5,
                num,
            );
            c |= seed(ui, s);
        }
        Effect::Scanlines {
            spacing,
            darkness,
            phosphor,
            roll,
        } => {
            c |= slider_f32(
                ui,
                t("Distanza linee", "Line spacing"),
                spacing,
                2.0..=16.0,
                3.0,
                px,
            );
            c |= slider_f32(
                ui,
                t("Scurimento", "Darkening"),
                darkness,
                0.0..=1.0,
                0.5,
                pct,
            );
            c |= slider_f32(
                ui,
                t("Fosfori RGB", "RGB phosphors"),
                phosphor,
                0.0..=1.0,
                0.3,
                pct,
            );
            c |= slider_f32(ui, t("Scorrimento", "Roll"), roll, 0.0..=1.0, 0.0, pct);
        }
        Effect::BitCrush {
            bits,
            corruption,
            seed: s,
        } => {
            c |= slider_u32(
                ui,
                t("Bit per canale", "Bits per channel"),
                bits,
                1..=8,
                3,
                |v| v.to_string(),
            );
            c |= slider_f32(
                ui,
                t("Bit corrotti", "Corrupted bits"),
                corruption,
                0.0..=1.0,
                0.3,
                pct,
            );
            c |= seed(ui, s);
        }
        Effect::Vhs {
            position,
            height,
            shift,
            noise,
            bleed,
            seed: s,
        } => {
            c |= slider_f32(
                ui,
                t("Posizione banda", "Band position"),
                position,
                0.0..=1.0,
                0.7,
                pct,
            );
            c |= slider_f32(
                ui,
                t("Altezza banda", "Band height"),
                height,
                0.0..=1.0,
                0.12,
                pct,
            );
            c |= slider_f32(ui, t("Slittamento", "Slip"), shift, 0.0..=120.0, 30.0, px);
            c |= slider_f32(ui, t("Rumore", "Noise"), noise, 0.0..=1.0, 0.5, pct);
            c |= slider_f32(
                ui,
                t("Sbavatura colore", "Colour bleed"),
                bleed,
                0.0..=1.0,
                0.5,
                pct,
            );
            c |= seed(ui, s);
        }
        Effect::Paint {
            radius,
            canvas,
            strokes,
            seed: s,
        } => {
            c |= slider_u32(ui, t("Pennellata", "Brush stroke"), radius, 1..=12, 4, px_u);
            c |= slider_f32(ui, t("Tela", "Canvas"), canvas, 0.0..=1.0, 0.5, pct);
            c |= slider_f32(
                ui,
                t("Segni del pennello", "Brush marks"),
                strokes,
                0.0..=1.0,
                0.5,
                pct,
            );
            c |= seed(ui, s);
        }
        Effect::TemporalVariation {
            pattern,
            intensity,
            speed,
            scale,
            ..
        } => {
            use dither_core::dither::Matrix;
            row(ui, "Pattern", |ui| {
                egui::ComboBox::from_id_salt("tv-pattern")
                    .width(150.0)
                    .selected_text(crate::catalog::matrix_label(*pattern))
                    .show_ui(ui, |ui| {
                        for m in [
                            Matrix::BlueNoise,
                            Matrix::WhiteNoise,
                            Matrix::Bayer8,
                            Matrix::InterleavedGradient,
                        ] {
                            c |= ui
                                .selectable_value(pattern, m, crate::catalog::matrix_label(m))
                                .changed();
                        }
                    });
            });
            c |= slider_f32(
                ui,
                t("Intensità", "Intensity"),
                intensity,
                0.0..=5.0,
                1.0,
                num,
            );
            c |= slider_f32(
                ui,
                t(
                    "Velocità (cambi per fotogramma)",
                    "Speed (changes per frame)",
                ),
                speed,
                0.0..=4.0,
                1.0,
                num,
            );
            c |= slider_f32(ui, t("Scala", "Scale"), scale, 1.0..=16.0, 1.0, px);
            ui.label(
                RichText::new(t(
                    "Si vede in riproduzione e nei video esportati: va lasciato «Prima del dithering».",
                    "Shows in playback and exported videos: keep it “Before dithering”.",
                ))
                .small()
                .color(theme::TEXT_MUTED),
            );
        }
        Effect::Snow {
            pattern,
            shape,
            color,
            more_colors,
            opacity,
            density,
            size,
            depth,
            softness,
            speed,
            direction,
            wind,
            sway,
            pixel,
            loop_frames,
            seed: s,
            ..
        } => {
            use dither_core::dither::Matrix;
            row(ui, t("Forma", "Shape"), |ui| {
                let before = *shape;
                egui::ComboBox::from_id_salt("snow-shape")
                    .width(150.0)
                    .selected_text(flake_label(*shape))
                    .show_ui(ui, |ui| {
                        for f in FlakeShape::ALL {
                            c |= ui.selectable_value(shape, f, flake_label(f)).changed();
                        }
                    });
                // Shapes need more cells and clean edges than plain dots to be readable.
                if before == FlakeShape::Round && *shape != before && *size < 10.0 {
                    (*size, *softness) = (10.0, 0.0);
                }
            });
            // Squared scale: half of the slider is for sparse snow.
            let mut amount = density.max(0.0).sqrt();
            if slider_f32(
                ui,
                t("Quantità", "Amount"),
                &mut amount,
                0.0..=1.0,
                0.3f32.sqrt(),
                pct,
            ) {
                *density = amount * amount;
                c = true;
            }
            c |= slider_f32(ui, t("Fiocchi", "Flakes"), size, 1.0..=24.0, 4.0, num);
            c |= slider_f32(ui, t("Profondità", "Depth"), depth, 0.0..=1.0, 0.8, pct);
            c |= slider_f32(
                ui,
                t("Sfocatura", "Softness"),
                softness,
                0.0..=1.0,
                0.4,
                pct,
            );
            c |= slider_f32(ui, "Pixel", pixel, 1.0..=32.0, 3.0, px);
            row(ui, "Pattern", |ui| {
                egui::ComboBox::from_id_salt("snow-pattern")
                    .width(150.0)
                    .selected_text(catalog::matrix_label(*pattern))
                    .show_ui(ui, |ui| {
                        for m in [
                            Matrix::Bayer2,
                            Matrix::Bayer4,
                            Matrix::Bayer8,
                            Matrix::ClusterDot4,
                            Matrix::BlueNoise,
                            Matrix::WhiteNoise,
                        ] {
                            c |= ui
                                .selectable_value(pattern, m, catalog::matrix_label(m))
                                .changed();
                        }
                    });
            });
            c |= flake_colors(ui, color, more_colors);
            c |= slider_f32(ui, t("Opacità", "Opacity"), opacity, 0.0..=1.0, 1.0, pct);
            c |= slider_f32(ui, t("Velocità", "Speed"), speed, 0.0..=12.0, 1.5, num);
            c |= slider_f32(
                ui,
                t("Direzione", "Direction"),
                direction,
                -180.0..=180.0,
                0.0,
                deg,
            );
            c |= row(ui, "", |ui| {
                widgets::segmented(
                    ui,
                    direction,
                    &[
                        (0.0, t("Giù", "Down")),
                        (180.0, t("Su", "Up")),
                        (-90.0, t("Sinistra", "Left")),
                        (90.0, t("Destra", "Right")),
                    ],
                )
            });
            c |= slider_f32(ui, t("Vento", "Wind"), wind, -8.0..=8.0, 0.3, num);
            c |= slider_f32(ui, t("Ondeggiamento", "Sway"), sway, 0.0..=20.0, 2.0, num);
            c |= slider_u32(
                ui,
                t("Ciclo continuo ogni", "Seamless loop every"),
                loop_frames,
                0..=600,
                0,
                |v| match v {
                    0 => "off".into(),
                    v => crate::trf!("{} fot.", "{} fr.", v),
                },
            );
            c |= seed(ui, s);
            ui.label(
                RichText::new(t(
                    "La neve cade in riproduzione e nei video o GIF esportati; su una foto, anima prima l'immagine. Per un ciclo perfetto metti qui il numero di fotogrammi dell'animazione: con pochi fiocchi, un ciclo breve li rende più veloci. Spostata «Prima del dither» prende i colori della palette.",
                    "Snow falls in playback and in exported videos or GIFs; on a photo, animate the image first. For a perfect loop, enter the animation's number of frames here: with few flakes, a short loop makes them faster. Moved “Before the dither”, it takes the palette's colours.",
                ))
                .small()
                .color(theme::TEXT_MUTED),
            );
        }
    }
    c
}
