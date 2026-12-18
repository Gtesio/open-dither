//! Inspector for the Light tool: generated light layers (lens flares, sky, aurora,
//! particles, pictures) composited before or after the dither.

use crate::files;
use crate::i18n::t;
use crate::theme::{self, Accent};
use crate::widgets::fmt::{num, pct};
use crate::widgets::{self, row, seed, slider_f32, slider_u32};
use dither_core::effects::BlendMode;
use dither_core::light::{Generator, LightLayer, LightSettings, ParticleShape};
use dither_core::{Mode, Rgb, Stage};
use eframe::egui::{self, RichText, Ui};

pub fn generator_label(g: &Generator) -> &'static str {
    match g {
        Generator::LensFlare { .. } => "Lens flare",
        Generator::Sky { .. } => t("Cielo", "Sky"),
        Generator::Aurora { .. } => "Aurora",
        Generator::Particles { .. } => t("Particelle", "Particles"),
        Generator::Picture { .. } => t("Immagine", "Image"),
    }
}

fn color(ui: &mut Ui, label: &str, hex: &mut String) {
    row(ui, label, |ui| {
        widgets::hex_color(ui, hex, Rgb(255, 255, 255))
    });
}

/// Ready-made looks: each replaces the layer list.
fn looks() -> Vec<(&'static str, Vec<LightLayer>)> {
    let all = Generator::all();
    let flare = all[0].clone();
    let sky = all[1].clone();
    let aurora = all[2].clone();
    let particles = all[3].clone();
    let with = |g: &Generator, f: &dyn Fn(&mut Generator)| {
        let mut g = g.clone();
        f(&mut g);
        LightLayer::new(g)
    };
    vec![
        (
            t("Sole radente", "Low sun"),
            vec![LightLayer::new(flare.clone())],
        ),
        (
            t("Anamorfico", "Anamorphic"),
            vec![with(&flare, &|g| {
                if let Generator::LensFlare {
                    color,
                    rays,
                    streak,
                    halo,
                    x,
                    y,
                    ..
                } = g
                {
                    *color = "#7fb8ff".into();
                    *rays = 0;
                    *streak = 3.0;
                    *halo = 0.1;
                    *x = 0.5;
                    *y = 0.45;
                }
            })],
        ),
        (
            t("Tramonto", "Sunset"),
            vec![
                LightLayer::new(sky.clone()),
                with(&flare, &|g| {
                    if let Generator::LensFlare { x, y, rays, .. } = g {
                        *x = 0.5;
                        *y = 0.62;
                        *rays = 0;
                    }
                }),
            ],
        ),
        (
            t("Notte boreale", "Northern night"),
            vec![
                with(&sky, &|g| {
                    if let Generator::Sky {
                        top,
                        horizon,
                        ground,
                        sun_size,
                        clouds,
                        haze,
                        ..
                    } = g
                    {
                        *top = "#02030a".into();
                        *horizon = "#0b1a2e".into();
                        *ground = "#030405".into();
                        *sun_size = 0.0;
                        *clouds = 0.0;
                        *haze = 0.2;
                    }
                }),
                LightLayer::new(aurora.clone()),
                with(&particles, &|g| {
                    if let Generator::Particles {
                        shape,
                        drift_y,
                        size,
                        ..
                    } = g
                    {
                        *shape = ParticleShape::Star;
                        *drift_y = 0.0;
                        *size = 0.003;
                    }
                }),
            ],
        ),
        (
            t("Polvere", "Dust"),
            vec![with(&particles, &|g| {
                if let Generator::Particles {
                    color, glow, count, ..
                } = g
                {
                    *color = "#ffe2b0".into();
                    *glow = 0.8;
                    *count = 500;
                }
            })],
        ),
    ]
}

/// Generator parameters. Values are relative to the image (0..1).
fn params(ui: &mut Ui, g: &mut Generator) {
    match g {
        Generator::LensFlare {
            x,
            y,
            size,
            intensity,
            color: c,
            rays,
            streak,
            halo,
            ghosts,
            seed: s,
        } => {
            slider_f32(ui, t("Posizione X", "Position X"), x, -0.2..=1.2, 0.7, pct);
            slider_f32(ui, t("Posizione Y", "Position Y"), y, -0.2..=1.2, 0.3, pct);
            slider_f32(ui, t("Dimensione", "Size"), size, 0.005..=0.3, 0.05, pct);
            slider_f32(
                ui,
                t("Intensità", "Intensity"),
                intensity,
                0.0..=3.0,
                1.0,
                num,
            );
            color(ui, t("Colore", "Colour"), c);
            slider_u32(ui, t("Raggi", "Rays"), rays, 0..=16, 6, |v| v.to_string());
            slider_f32(
                ui,
                t("Striscia anamorfica", "Anamorphic streak"),
                streak,
                0.0..=4.0,
                1.0,
                num,
            );
            slider_f32(ui, t("Alone", "Halo"), halo, 0.0..=1.0, 0.4, pct);
            slider_u32(
                ui,
                t("Riflessi (ghost)", "Ghosts"),
                ghosts,
                0..=12,
                5,
                |v| v.to_string(),
            );
            seed(ui, s);
        }
        Generator::Sky {
            top,
            horizon,
            ground,
            horizon_y,
            sun_x,
            sun_y,
            sun_size,
            sun_color,
            haze,
            clouds,
            cloud_scale,
            time,
            seed: s,
        } => {
            color(ui, t("Cielo in alto", "Sky at the top"), top);
            color(ui, t("Orizzonte", "Horizon"), horizon);
            color(ui, t("Terra", "Ground"), ground);
            slider_f32(
                ui,
                t("Altezza orizzonte", "Horizon height"),
                horizon_y,
                0.0..=1.0,
                0.68,
                pct,
            );
            color(ui, t("Sole", "Sun"), sun_color);
            slider_f32(ui, t("Sole X", "Sun X"), sun_x, -0.2..=1.2, 0.5, pct);
            slider_f32(ui, t("Sole Y", "Sun Y"), sun_y, -0.2..=1.2, 0.62, pct);
            slider_f32(
                ui,
                t("Dimensione sole", "Sun size"),
                sun_size,
                0.0..=0.3,
                0.06,
                pct,
            );
            slider_f32(ui, t("Foschia", "Haze"), haze, 0.0..=1.0, 0.5, pct);
            slider_f32(ui, t("Nuvole", "Clouds"), clouds, 0.0..=1.0, 0.35, pct);
            slider_f32(
                ui,
                t("Scala nuvole", "Cloud scale"),
                cloud_scale,
                0.2..=4.0,
                1.0,
                num,
            );
            slider_f32(ui, t("Tempo", "Time"), time, 0.0..=10.0, 0.0, num);
            seed(ui, s);
        }
        Generator::Aurora {
            color_a,
            color_b,
            y,
            height,
            amplitude,
            frequency,
            intensity,
            time,
            seed: s,
        } => {
            color(ui, t("Colore base", "Base colour"), color_a);
            color(ui, t("Colore cime", "Tip colour"), color_b);
            slider_f32(ui, "Base", y, 0.0..=1.0, 0.55, pct);
            slider_f32(ui, t("Altezza", "Height"), height, 0.05..=1.0, 0.35, pct);
            slider_f32(
                ui,
                t("Ondulazione", "Ripple"),
                amplitude,
                0.0..=0.3,
                0.08,
                pct,
            );
            slider_f32(
                ui,
                t("Frequenza", "Frequency"),
                frequency,
                0.5..=8.0,
                2.0,
                num,
            );
            slider_f32(
                ui,
                t("Intensità", "Intensity"),
                intensity,
                0.0..=3.0,
                1.0,
                num,
            );
            slider_f32(ui, t("Tempo", "Time"), time, 0.0..=10.0, 0.0, num);
            seed(ui, s);
        }
        Generator::Particles {
            count,
            size,
            jitter,
            color: c,
            shape,
            glow,
            drift_x,
            drift_y,
            twinkle,
            time,
            seed: s,
        } => {
            row(ui, t("Forma", "Shape"), |ui| {
                widgets::segmented(
                    ui,
                    shape,
                    &[
                        (ParticleShape::Sparkle, t("Scintilla", "Sparkle")),
                        (ParticleShape::Star, t("Stella", "Star")),
                        (ParticleShape::Dot, t("Punto", "Dot")),
                    ],
                );
            });
            slider_u32(ui, t("Quantità", "Amount"), count, 1..=3000, 300, |v| {
                v.to_string()
            });
            slider_f32(
                ui,
                t("Dimensione", "Size"),
                size,
                0.001..=0.05,
                0.004,
                |v| format!("{:.1}%", v * 100.0),
            );
            slider_f32(
                ui,
                t("Variazione dimensione", "Size variation"),
                jitter,
                0.0..=1.0,
                0.6,
                pct,
            );
            color(ui, t("Colore", "Colour"), c);
            slider_f32(ui, t("Bagliore", "Glow"), glow, 0.0..=1.0, 0.5, pct);
            slider_f32(ui, t("Deriva X", "Drift X"), drift_x, -0.5..=0.5, 0.0, pct);
            slider_f32(
                ui,
                t("Deriva Y", "Drift Y"),
                drift_y,
                -0.5..=0.5,
                -0.05,
                pct,
            );
            slider_f32(ui, t("Scintillio", "Twinkle"), twinkle, 0.0..=1.0, 0.5, pct);
            slider_f32(ui, t("Tempo", "Time"), time, 0.0..=10.0, 0.0, num);
            seed(ui, s);
        }
        Generator::Picture { path, x, y, scale } => {
            ui.horizontal(|ui| {
                let name = std::path::Path::new(path.as_str())
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "nessuna".into());
                ui.label(RichText::new(name).color(theme::TEXT_2));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let key = ui.scope_id().with("light-image");
                    if ui.button(t("Scegli…", "Choose…")).clicked() {
                        files::Dialog::new()
                            .filter(t("Immagini", "Images"), dither_core::io::IMAGE_EXTS)
                            .open(key);
                    }
                    if let Some(p) = files::take(key) {
                        *path = p.to_string_lossy().into_owned();
                    }
                });
            });
            ui.label(
                RichText::new(t(
                    "Le PNG trasparenti mantengono la trasparenza.",
                    "Transparent PNGs keep their transparency.",
                ))
                .small()
                .color(theme::TEXT_MUTED),
            );
            slider_f32(ui, t("Centro X", "Centre X"), x, -0.5..=1.5, 0.5, pct);
            slider_f32(ui, t("Centro Y", "Centre Y"), y, -0.5..=1.5, 0.5, pct);
            slider_f32(ui, t("Larghezza", "Width"), scale, 0.02..=2.0, 0.5, pct);
        }
    }
}

/// The whole Light tool inspector.
pub fn light_section(
    ui: &mut Ui,
    accent: Accent,
    s: &mut LightSettings,
    mode: &mut Mode,
    selected: &mut Option<usize>,
) {
    widgets::section(
        ui,
        "sec-light-looks",
        t("Look pronti", "Ready-made looks"),
        "",
        true,
        |ui| {
            ui.horizontal_wrapped(|ui| {
                for (name, layers) in looks() {
                    if ui.button(name).clicked() {
                        s.layers = layers;
                        *selected = Some(0);
                    }
                }
            });
            ui.add_space(4.0);
            row(ui, t("Resa", "Render"), |ui| {
                widgets::segmented(
                    ui,
                    mode,
                    &[
                        (Mode::Clean, t("Pulita", "Clean")),
                        (Mode::Shapes, t("Forme", "Shapes")),
                        (Mode::Ascii, "ASCII"),
                        (Mode::Dither, "Dither"),
                    ],
                );
            });
            row(ui, t("Luce", "Light"), |ui| {
                widgets::segmented(
                    ui,
                    &mut s.stage,
                    &[
                        (Stage::After, t("Sopra", "On top")),
                        (Stage::Before, t("Dentro", "Inside")),
                    ],
                );
            });
            ui.label(
                RichText::new(t(
                    "«Dentro» passa la luce nel dither; «Sopra» la aggiunge \
                        pulita dopo. «Pulita» non applica alcun dither.",
                    "«Inside» sends the light through the dither; «On top» adds \
                        it clean afterwards. «Clean» applies no dither.",
                ))
                .small()
                .color(theme::TEXT_MUTED),
            );
        },
    );

    let active = s.layers.iter().filter(|l| l.enabled).count();
    widgets::section(
        ui,
        "sec-light",
        t("Livelli di luce", "Light layers"),
        &crate::trf!("{active} attivi", "{active} on"),
        true,
        |ui| {
            let mut remove = None;
            let mut swap = None;
            let n = s.layers.len();
            if n == 0 {
                ui.label(
                    RichText::new(t(
                        "Nessun livello: aggiungine uno qui sotto o scegli un look.",
                        "No layers: add one below or pick a look.",
                    ))
                    .small()
                    .color(theme::TEXT_FAINT),
                );
            }
            for (i, l) in s.layers.iter_mut().enumerate() {
                let is_sel = *selected == Some(i);
                egui::Frame::new()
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
                    .inner_margin(egui::Margin::same(6))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let name =
                                RichText::new(generator_label(&l.generator)).color(if l.enabled {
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
                                    if ui
                                        .small_button("✕")
                                        .on_hover_text(t("Rimuovi", "Remove"))
                                        .clicked()
                                    {
                                        remove = Some(i);
                                    }
                                    if ui
                                        .add_enabled(i + 1 < n, egui::Button::new("↓").small())
                                        .on_hover_text(t("Sotto", "Below"))
                                        .clicked()
                                    {
                                        swap = Some((i, i + 1));
                                    }
                                    if ui
                                        .add_enabled(i > 0, egui::Button::new("↑").small())
                                        .on_hover_text(t("Sopra", "On top"))
                                        .clicked()
                                    {
                                        swap = Some((i - 1, i));
                                    }
                                    widgets::toggle(ui, accent, &mut l.enabled)
                                        .on_hover_text(t("Attiva o disattiva", "Turn on or off"));
                                },
                            );
                        });
                        if is_sel {
                            ui.add_space(6.0);
                            row(ui, t("Fusione", "Blend"), |ui| {
                                egui::ComboBox::from_id_salt(("light-blend", i))
                                    .width(120.0)
                                    .selected_text(crate::catalog::blend_label(l.blend))
                                    .show_ui(ui, |ui| {
                                        for m in BlendMode::ALL {
                                            ui.selectable_value(
                                                &mut l.blend,
                                                m,
                                                crate::catalog::blend_label(m),
                                            );
                                        }
                                    });
                            });
                            slider_f32(
                                ui,
                                t("Opacità", "Opacity"),
                                &mut l.opacity,
                                0.0..=1.0,
                                1.0,
                                pct,
                            );
                            params(ui, &mut l.generator);
                        }
                    });
                ui.add_space(2.0);
            }
            if let Some(i) = remove {
                s.layers.remove(i);
                *selected = None;
            }
            if let Some((a, b)) = swap {
                s.layers.swap(a, b);
                if *selected == Some(a) {
                    *selected = Some(b);
                } else if *selected == Some(b) {
                    *selected = Some(a);
                }
            }
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                for g in Generator::all() {
                    if ui.button(format!("+ {}", generator_label(&g))).clicked() {
                        s.layers.push(LightLayer::new(g));
                        *selected = Some(s.layers.len() - 1);
                    }
                }
            });
            ui.label(
                RichText::new(t(
                    "Ogni valore si anima dalla timeline: anima «Tempo» per far \
                            muovere aurora, nuvole e particelle.",
                    "Every value animates from the timeline: animate «Time» to \
                            move aurora, clouds and particles.",
                ))
                .small()
                .color(theme::TEXT_MUTED),
            );
        },
    );
}

fn canvas_sizes() -> [(u32, u32, &'static str); 5] {
    [
        (1920, 1080, "1920×1080 · 16:9"),
        (1080, 1080, t("1080×1080 · quadrato", "1080×1080 · square")),
        (
            1080,
            1920,
            t("1080×1920 · verticale", "1080×1920 · portrait"),
        ),
        (1280, 720, "1280×720 · 16:9"),
        (800, 600, "800×600 · 4:3"),
    ]
}

/// Size and colour of a blank canvas; returns the canvas to create when confirmed.
pub fn canvas_picker(ui: &mut Ui) -> Option<(u32, u32, Rgb)> {
    let id = ui.make_persistent_id("new-canvas");
    let (mut size, mut hex): (usize, String) = ui
        .data_mut(|d| d.get_temp(id))
        .unwrap_or((0, "#000000".to_string()));
    let mut create = None;
    row(ui, t("Formato", "Format"), |ui| {
        egui::ComboBox::from_id_salt("canvas-size")
            .width(170.0)
            .selected_text(canvas_sizes()[size].2)
            .show_ui(ui, |ui| {
                for (i, s) in canvas_sizes().iter().enumerate() {
                    ui.selectable_value(&mut size, i, s.2);
                }
            });
    });
    color(ui, t("Sfondo", "Background"), &mut hex);
    if ui
        .button(t("Crea nuova tela", "Create new canvas"))
        .on_hover_text(t(
            "Sostituisce l'immagine aperta con una tela vuota",
            "Replaces the open image with a blank canvas",
        ))
        .clicked()
    {
        let (w, h, _) = canvas_sizes()[size];
        create = Some((w, h, Rgb::from_hex(&hex).unwrap_or(Rgb(0, 0, 0))));
    }
    ui.data_mut(|d| d.insert_temp(id, (size, hex)));
    create
}
