//! Inspector sections for the ASCII and Shapes tools.

use crate::theme;
use crate::widgets::{self, slider_f32, slider_u32};
use dither_core::ascii::{AsciiFont, Charset, Distribution, GlyphColor};
use dither_core::shapes::{
    theme_code, Band, CustomShape, Feather, Layout, Shape, ShapeColor, SizeMode,
};
use dither_core::{AsciiSettings, Rgb, ShapeSettings};
use eframe::egui::{self, RichText, Ui};

fn row(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).color(theme::TEXT_2));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add);
    });
}

fn charset_label(c: Charset) -> &'static str {
    match c {
        Charset::Standard => "Standard",
        Charset::Detailed => crate::i18n::t("Dettagliato (70)", "Detailed (70)"),
        Charset::Blocks => crate::i18n::t("Blocchi ░▒▓█", "Blocks ░▒▓█"),
        Charset::Binary => crate::i18n::t("Binario 01", "Binary 01"),
        Charset::Dots => crate::i18n::t("Punti ·•●", "Dots ·•●"),
        Charset::Letters => crate::i18n::t("Lettere", "Letters"),
        Charset::Symbols => crate::i18n::t("Simboli Unicode", "Unicode symbols"),
        Charset::Geometric => crate::i18n::t("Forme geometriche", "Geometric shapes"),
        Charset::Lines => crate::i18n::t("Linee ─┼╬", "Lines ─┼╬"),
        Charset::Braille => "Braille",
        Charset::Arrows => crate::i18n::t("Frecce", "Arrows"),
        Charset::Medieval => crate::i18n::t("Medievale", "Medieval"),
        Charset::Text => crate::i18n::t("Testo / nome", "Text / name"),
        Charset::Custom => crate::i18n::t("Personalizzato", "Custom"),
    }
}

fn charset_hint(c: Charset) -> Option<&'static str> {
    match c {
        Charset::Braille => Some(crate::i18n::t(
            "Ogni cella è 2×4 punti, accesi uno per uno dall'immagine.",
            "Each cell is 2×4 dots, each lit from the image.",
        )),
        Charset::Arrows => Some(crate::i18n::t(
            "Le frecce puntano verso la luce; le zone piatte diventano punti.",
            "Arrows point towards the light; flat areas become dots.",
        )),
        Charset::Text => Some(crate::i18n::t(
            "La frase viene scritta, in ordine, sulle celle illuminate.",
            "The phrase is written, in order, over the lit cells.",
        )),
        _ => None,
    }
}

fn font_label(f: &AsciiFont) -> String {
    match f {
        AsciiFont::Mono => "Mono".into(),
        AsciiFont::Gothic => crate::i18n::t("Gotico", "Gothic").into(),
        AsciiFont::File(p) => std::path::Path::new(p)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "File".into()),
    }
}

/// Ready-made looks. Only the ASCII settings change.
fn looks() -> Vec<(&'static str, AsciiSettings)> {
    let d = AsciiSettings::default;
    vec![
        (
            "Matrix",
            AsciiSettings {
                charset: Charset::Detailed,
                cell: 8,
                foreground: "#7bff00".into(),
                background: "#000000".into(),
                flicker: 0.12,
                ..d()
            },
        ),
        (
            "Braille",
            AsciiSettings {
                charset: Charset::Braille,
                cell: 6,
                foreground: "#f2f2f2".into(),
                background: "#0c0c0f".into(),
                threshold: 0.0,
                ..d()
            },
        ),
        (
            crate::i18n::t("Frecce", "Arrows"),
            AsciiSettings {
                charset: Charset::Arrows,
                cell: 12,
                aspect: 1.2,
                color: GlyphColor::Source,
                background: "#000000".into(),
                ..d()
            },
        ),
        (
            crate::i18n::t("Medievale", "Medieval"),
            AsciiSettings {
                charset: Charset::Medieval,
                font: AsciiFont::Gothic,
                cell: 12,
                aspect: 1.4,
                foreground: "#2b1d12".into(),
                background: "#e9dcbc".into(),
                ..d()
            },
        ),
        (
            crate::i18n::t("Il tuo nome", "Your name"),
            AsciiSettings {
                charset: Charset::Text,
                custom: "DITHER FORGE ".into(),
                cell: 10,
                color: GlyphColor::Source,
                background: "#000000".into(),
                threshold: 0.2,
                ..d()
            },
        ),
        (crate::i18n::t("Classico", "Classic"), d()),
    ]
}

/// A colour stored as `#rrggbb`, empty meaning "from the palette".
fn color_field(ui: &mut Ui, label: &str, hex: &mut String) {
    row(ui, label, |ui| {
        let mut auto = hex.is_empty();
        if !auto {
            let c = Rgb::from_hex(hex).unwrap_or(Rgb(255, 255, 255));
            let mut c32 = egui::Color32::from_rgb(c.0, c.1, c.2);
            if egui::color_picker::color_edit_button_srgba(
                ui,
                &mut c32,
                egui::color_picker::Alpha::Opaque,
            )
            .changed()
            {
                *hex = Rgb(c32.r(), c32.g(), c32.b()).to_hex();
            }
        }
        if ui
            .checkbox(
                &mut auto,
                crate::i18n::t("dalla palette", "from the palette"),
            )
            .on_hover_text(crate::i18n::t(
                "Usa il colore più chiaro / più scuro della palette",
                "Use the lightest / darkest palette colour",
            ))
            .changed()
        {
            *hex = if auto {
                String::new()
            } else {
                "#ffffff".into()
            };
        }
    });
}

pub fn ascii_section(ui: &mut Ui, s: &mut AsciiSettings) {
    let summary = charset_label(s.charset);
    widgets::section(
        ui,
        "sec-ascii-looks",
        crate::i18n::t("Stili rapidi", "Quick styles"),
        "",
        true,
        |ui| {
            ui.horizontal_wrapped(|ui| {
                for (name, look) in looks() {
                    if ui.button(name).clicked() {
                        *s = look;
                    }
                }
            });
        },
    );
    widgets::section(
        ui,
        "sec-ascii",
        crate::i18n::t("Caratteri", "Characters"),
        summary,
        true,
        |ui| {
            row(
                ui,
                crate::i18n::t("Set di caratteri", "Character set"),
                |ui| {
                    egui::ComboBox::from_id_salt("charset")
                        .selected_text(charset_label(s.charset))
                        .width(170.0)
                        .show_ui(ui, |ui| {
                            for c in Charset::ALL {
                                ui.selectable_value(&mut s.charset, c, charset_label(c));
                            }
                        });
                },
            );
            match s.charset {
                Charset::Custom => {
                    ui.add(
                        egui::TextEdit::singleline(&mut s.custom)
                            .font(egui::TextStyle::Monospace)
                            .desired_width(f32::INFINITY)
                            .hint_text(crate::i18n::t(
                                "dal più chiaro al più denso, es.  .oO@",
                                "from lightest to densest, e.g.  .oO@",
                            )),
                    );
                }
                Charset::Text => {
                    ui.add(
                        egui::TextEdit::singleline(&mut s.custom)
                            .desired_width(f32::INFINITY)
                            .hint_text(crate::i18n::t(
                                "un nome, delle iniziali, una frase…",
                                "a name, initials, a phrase…",
                            )),
                    );
                }
                Charset::Braille | Charset::Arrows => {}
                c => {
                    ui.label(
                        RichText::new(c.chars())
                            .monospace()
                            .color(theme::TEXT_MUTED),
                    );
                }
            }
            if let Some(h) = charset_hint(s.charset) {
                ui.label(RichText::new(h).small().color(theme::TEXT_MUTED));
            }
            row(
                ui,
                crate::i18n::t("Carattere tipografico", "Typeface"),
                |ui| {
                    if ui
                        .button("File…")
                        .on_hover_text(crate::i18n::t(
                            "Un font TTF/OTF dal disco (i caratteri mancanti usano il Mono)",
                            "A TTF/OTF font from disk (missing characters use Mono)",
                        ))
                        .clicked()
                    {
                        if let Some(p) = rfd::FileDialog::new()
                            .add_filter("Font", &["ttf", "otf", "ttc"])
                            .pick_file()
                        {
                            s.font = AsciiFont::File(p.display().to_string());
                        }
                    }
                    let mut kind = match s.font {
                        AsciiFont::Gothic => 1,
                        AsciiFont::File(_) => 2,
                        AsciiFont::Mono => 0,
                    };
                    let before = kind;
                    let file = font_label(&s.font);
                    let mut opts = vec![(0, "Mono"), (1, crate::i18n::t("Gotico", "Gothic"))];
                    if matches!(s.font, AsciiFont::File(_)) {
                        opts.push((2, file.as_str()));
                    }
                    widgets::segmented(ui, &mut kind, &opts);
                    if kind != before {
                        s.font = match kind {
                            1 => AsciiFont::Gothic,
                            _ => AsciiFont::Mono,
                        };
                    }
                },
            );
            if !matches!(
                s.charset,
                Charset::Braille | Charset::Arrows | Charset::Text
            ) {
                row(ui, crate::i18n::t("Distribuzione", "Distribution"), |ui| {
                    widgets::segmented(
                        ui,
                        &mut s.distribution,
                        &[
                            (Distribution::Linear, crate::i18n::t("Lineare", "Linear")),
                            (
                                Distribution::BrightnessMatched,
                                crate::i18n::t("Per luminosità", "By brightness"),
                            ),
                        ],
                    );
                });
            }
            let (_, h) = s.cell_size();
            slider_u32(
                ui,
                crate::i18n::t("Larghezza cella", "Cell width"),
                &mut s.cell,
                3..=48,
                8,
                |v| format!("{v}×{h} px"),
            );
            slider_f32(
                ui,
                crate::i18n::t("Proporzione cella", "Cell aspect ratio"),
                &mut s.aspect,
                0.5..=4.0,
                2.0,
                |v| format!("1:{v:.1}"),
            );
            slider_f32(
                ui,
                crate::i18n::t("Contrasto", "Contrast"),
                &mut s.contrast,
                -0.8..=2.0,
                0.0,
                |v| format!("{:+.0}%", v * 100.0),
            );
            if matches!(
                s.charset,
                Charset::Braille | Charset::Arrows | Charset::Text
            ) {
                slider_f32(
                    ui,
                    crate::i18n::t("Soglia", "Threshold"),
                    &mut s.threshold,
                    0.0..=1.0,
                    0.15,
                    |v| format!("{:.0}%", v * 100.0),
                );
            }
        },
    );
    widgets::section(
        ui,
        "sec-ascii-color",
        crate::i18n::t("Colori", "Colours"),
        "",
        true,
        |ui| {
            row(
                ui,
                crate::i18n::t("Colore caratteri", "Character colour"),
                |ui| {
                    widgets::segmented(
                        ui,
                        &mut s.color,
                        &[
                            (GlyphColor::Mono, "Mono"),
                            (GlyphColor::Palette, "Palette"),
                            (GlyphColor::Source, crate::i18n::t("Originale", "Original")),
                        ],
                    );
                },
            );
            if s.color == GlyphColor::Mono {
                color_field(ui, crate::i18n::t("Inchiostro", "Ink"), &mut s.foreground);
            }
            color_field(
                ui,
                crate::i18n::t("Sfondo", "Background"),
                &mut s.background,
            );
            row(
                ui,
                crate::i18n::t("Scuro su chiaro", "Dark on light"),
                |ui| {
                    ui.checkbox(&mut s.invert, "");
                },
            );
        },
    );
    widgets::section(
        ui,
        "sec-ascii-anim",
        crate::i18n::t("Animazione caratteri", "Character animation"),
        "",
        false,
        |ui| {
            slider_f32(
                ui,
                crate::i18n::t("Spostamento caratteri", "Character offset"),
                &mut s.offset,
                -40.0..=40.0,
                0.0,
                |v| format!("{v:+.0}"),
            );
            slider_f32(
                ui,
                crate::i18n::t("Sfarfallio", "Flicker"),
                &mut s.flicker,
                0.0..=1.0,
                0.0,
                |v| format!("{:.0}%", v * 100.0),
            );
            row(ui, crate::i18n::t("Seme", "Seed"), |ui| {
                ui.add(egui::DragValue::new(&mut s.seed).range(0..=99_999));
            });
            ui.label(
            RichText::new(
                crate::i18n::t("In modalità Video anima «Spostamento caratteri» per farli scorrere (nel testo: la frase scorre). Con «Seed ogni N fot.» lo sfarfallio cambia nel tempo.", "In Video mode animate «Character offset» to scroll them (in text mode the phrase scrolls). With «Seed every N fr.» the flicker changes over time."),
            )
            .small()
            .color(theme::TEXT_MUTED),
        );
            ui.label(
                RichText::new(crate::i18n::t(
                    "Esporta come TXT per avere il testo, o come PNG/MP4/GIF per l'immagine.",
                    "Export as TXT for the text, or as PNG/MP4/GIF for the image.",
                ))
                .small()
                .color(theme::TEXT_MUTED),
            );
        },
    );
}

pub fn shape_label(s: Shape) -> &'static str {
    match s {
        Shape::Empty => crate::i18n::t("Vuoto", "Empty"),
        Shape::Dot => crate::i18n::t("Puntino", "Dot"),
        Shape::Circle => crate::i18n::t("Cerchio", "Circle"),
        Shape::Ring => crate::i18n::t("Anello", "Ring"),
        Shape::Square => crate::i18n::t("Quadrato", "Square"),
        Shape::Diamond => crate::i18n::t("Rombo", "Diamond"),
        Shape::Triangle => crate::i18n::t("Triangolo", "Triangle"),
        Shape::Cross => crate::i18n::t("Croce ×", "Cross ×"),
        Shape::Plus => crate::i18n::t("Più +", "Plus +"),
        Shape::Star => crate::i18n::t("Stella", "Star"),
        Shape::HLine => crate::i18n::t("Linea orizzontale", "Horizontal line"),
        Shape::VLine => crate::i18n::t("Linea verticale", "Vertical line"),
        Shape::Slash => crate::i18n::t("Barra /", "Slash /"),
        Shape::Full => crate::i18n::t("Pieno", "Full"),
        Shape::Hexagon => crate::i18n::t("Esagono", "Hexagon"),
        Shape::Heart => crate::i18n::t("Cuore", "Heart"),
        Shape::Custom(_) => crate::i18n::t("Personalizzata", "Custom"),
    }
}

fn shape_name(sh: Shape, custom: &[CustomShape]) -> String {
    match sh {
        Shape::Custom(i) => match custom.get(i as usize) {
            Some(c) => format!("★ {}", c.name),
            None => crate::i18n::t("★ (mancante)", "★ (missing)").into(),
        },
        sh => shape_label(sh).into(),
    }
}

/// Ready-made shape themes.
fn shape_themes() -> Vec<(&'static str, ShapeSettings)> {
    let d = ShapeSettings::default;
    let band = |shape, size: f32, color: &str| Band {
        shape,
        size,
        color: color.into(),
    };
    vec![
        (
            crate::i18n::t("Mezzatinta", "Halftone"),
            ShapeSettings {
                bands: vec![
                    band(Shape::Empty, 1.0, "#000000"),
                    band(Shape::Circle, 0.3, "#333333"),
                    band(Shape::Circle, 0.5, "#666666"),
                    band(Shape::Circle, 0.7, "#999999"),
                    band(Shape::Circle, 0.9, "#cccccc"),
                    band(Shape::Circle, 1.15, "#ffffff"),
                ],
                cell: 14,
                feather: 0.35,
                color: ShapeColor::Bands,
                background: "#000000".into(),
                ..d()
            },
        ),
        (
            crate::i18n::t("Alveare", "Beehive"),
            ShapeSettings {
                bands: vec![
                    band(Shape::Empty, 1.0, ""),
                    band(Shape::Hexagon, 0.4, ""),
                    band(Shape::Hexagon, 0.7, ""),
                    band(Shape::Hexagon, 1.0, ""),
                    band(Shape::Hexagon, 1.25, ""),
                ],
                cell: 14,
                layout: Layout::Hex,
                color: ShapeColor::Palette,
                ..d()
            },
        ),
        (
            crate::i18n::t("Mosaico", "Mosaic"),
            ShapeSettings {
                bands: vec![
                    band(Shape::Empty, 1.0, ""),
                    band(Shape::Square, 0.5, ""),
                    band(Shape::Square, 0.8, ""),
                    band(Shape::Square, 1.1, ""),
                ],
                cell: 16,
                rotation_jitter: 12.0,
                color: ShapeColor::Source,
                feather: 0.5,
                feather_style: Feather::Random,
                ..d()
            },
        ),
        (
            crate::i18n::t("Cuori", "Hearts"),
            ShapeSettings {
                bands: vec![
                    band(Shape::Empty, 1.0, ""),
                    band(Shape::Heart, 0.45, ""),
                    band(Shape::Heart, 0.75, ""),
                    band(Shape::Heart, 1.05, ""),
                ],
                cell: 16,
                layout: Layout::Hex,
                ..d()
            },
        ),
        (
            crate::i18n::t("Stelle", "Stars"),
            ShapeSettings {
                bands: vec![
                    band(Shape::Empty, 1.0, ""),
                    band(Shape::Dot, 1.0, ""),
                    band(Shape::Plus, 0.8, ""),
                    band(Shape::Star, 1.0, ""),
                    band(Shape::Star, 1.3, ""),
                ],
                cell: 14,
                rotation_jitter: 30.0,
                ..d()
            },
        ),
        (crate::i18n::t("Classico", "Classic"), d()),
    ]
}

pub fn shapes_section(ui: &mut Ui, s: &mut ShapeSettings) {
    widgets::section(
        ui,
        "sec-shapes-themes",
        crate::i18n::t("Temi", "Themes"),
        "",
        true,
        |ui| {
            ui.horizontal_wrapped(|ui| {
                for (name, theme) in shape_themes() {
                    if ui.button(name).clicked() {
                        let custom = std::mem::take(&mut s.custom);
                        *s = theme;
                        s.custom = custom;
                    }
                }
            });
            ui.add_space(4.0);
            let code_id = ui.make_persistent_id("theme-code-input");
            let mut code: String = ui.data_mut(|d| d.get_temp(code_id).unwrap_or_default());
            ui.horizontal(|ui| {
                if ui
                    .button(crate::i18n::t("Copia codice tema", "Copy theme code"))
                    .on_hover_text(crate::i18n::t(
                        "Copia negli appunti un codice che descrive queste forme, da condividere",
                        "Copy to the clipboard a code describing these shapes, to share",
                    ))
                    .clicked()
                {
                    ui.ctx().copy_text(theme_code::encode(s));
                }
                ui.add(
                    egui::TextEdit::singleline(&mut code)
                        .desired_width(90.0)
                        .hint_text(crate::i18n::t("incolla un codice…", "paste a code…")),
                );
                if ui.button(crate::i18n::t("Applica", "Apply")).clicked() {
                    match theme_code::decode(&code) {
                        Ok(t) => {
                            *s = t;
                            code.clear();
                        }
                        Err(e) => log::warn!("theme code: {e}"),
                    }
                }
            });
            if !code.trim().is_empty() && theme_code::decode(&code).is_err() {
                ui.label(
                    RichText::new(crate::i18n::t("Codice non valido", "Invalid code"))
                        .small()
                        .color(theme::TEXT_MUTED),
                );
            }
            ui.data_mut(|d| d.insert_temp(code_id, code));
        },
    );

    let summary = crate::trf!("{} fasce", "{} bands", s.bands.len());
    widgets::section(
        ui,
        "sec-shapes",
        crate::i18n::t("Fasce", "Bands"),
        &summary,
        true,
        |ui| {
            ui.label(
            RichText::new(crate::i18n::t("Una forma per fascia di luminosità, dalla più scura alla più chiara. «da» sposta il punto in cui inizia la fascia.", "One shape per brightness band, from darkest to lightest. «from» moves where the band starts."))
                .small()
                .color(theme::TEXT_MUTED),
        );
            let mut edges = s.edges();
            let mut edges_changed = false;
            let mut remove = None;
            let n = s.bands.len();
            let bands_colour = s.color == ShapeColor::Bands;
            let custom = s.custom.clone();
            for (i, band) in s.bands.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.spacing_mut().interact_size.x = 30.0;
                    if i == 0 {
                        ui.label(
                            RichText::new(crate::i18n::t("da   0%", "from   0%"))
                                .monospace()
                                .color(theme::TEXT_FAINT),
                        );
                    } else {
                        let mut v = edges[i - 1] * 100.0;
                        let r = ui.add(
                            egui::DragValue::new(&mut v)
                                .range(0.0..=100.0)
                                .speed(0.5)
                                .max_decimals(0)
                                .prefix(crate::i18n::t("da ", "from "))
                                .suffix("%"),
                        );
                        if r.changed() {
                            edges[i - 1] = v / 100.0;
                            edges_changed = true;
                        }
                    }
                    egui::ComboBox::from_id_salt(("band", i))
                        .selected_text(shape_name(band.shape, &custom))
                        .width(88.0)
                        .show_ui(ui, |ui| {
                            for sh in Shape::ALL {
                                ui.selectable_value(&mut band.shape, sh, shape_label(sh));
                            }
                            for (j, c) in custom.iter().enumerate() {
                                ui.selectable_value(
                                    &mut band.shape,
                                    Shape::Custom(j as u16),
                                    format!("★ {}", c.name),
                                );
                            }
                        });
                    let mut pct = band.size * 100.0;
                    if ui
                        .add(
                            egui::DragValue::new(&mut pct)
                                .range(0.0..=300.0)
                                .speed(1.0)
                                .max_decimals(0)
                                .suffix("%"),
                        )
                        .on_hover_text(crate::i18n::t(
                            "Dimensione della forma in questa fascia",
                            "Size of the shape in this band",
                        ))
                        .changed()
                    {
                        band.size = pct / 100.0;
                    }
                    if bands_colour {
                        let c = Rgb::from_hex(&band.color).unwrap_or(Rgb(255, 255, 255));
                        let mut c32 = egui::Color32::from_rgb(c.0, c.1, c.2);
                        if egui::color_picker::color_edit_button_srgba(
                            ui,
                            &mut c32,
                            egui::color_picker::Alpha::Opaque,
                        )
                        .changed()
                        {
                            band.color = Rgb(c32.r(), c32.g(), c32.b()).to_hex();
                        }
                    }
                    if n > 1
                        && ui
                            .small_button("✕")
                            .on_hover_text(crate::i18n::t("Rimuovi fascia", "Remove band"))
                            .clicked()
                    {
                        remove = Some(i);
                    }
                });
            }
            if edges_changed {
                for i in 1..edges.len() {
                    edges[i] = edges[i].max(edges[i - 1]);
                }
                s.stops = edges;
            }
            if let Some(i) = remove {
                s.bands.remove(i);
                s.stops.clear();
            }
            ui.horizontal(|ui| {
                if s.bands.len() < 12
                    && widgets::dashed(ui, crate::i18n::t("+ Aggiungi fascia", "+ Add band"))
                        .clicked()
                {
                    s.bands.push(Band::new(Shape::Square));
                    s.stops.clear();
                }
                if !s.stops.is_empty()
                    && ui
                        .small_button(crate::i18n::t("Fasce uguali", "Equal bands"))
                        .on_hover_text(crate::i18n::t(
                            "Distribuisci le fasce in modo uniforme",
                            "Spread the bands evenly",
                        ))
                        .clicked()
                {
                    s.stops.clear();
                }
            });
        },
    );

    widgets::section(
        ui,
        "sec-shapes-layout",
        crate::i18n::t("Disposizione", "Layout"),
        "",
        true,
        |ui| {
            slider_u32(
                ui,
                crate::i18n::t("Dimensione cella", "Cell size"),
                &mut s.cell,
                3..=96,
                12,
                |v| format!("{v} px"),
            );
            slider_f32(
                ui,
                crate::i18n::t("Dimensione forme", "Shape size"),
                &mut s.scale,
                0.1..=2.5,
                1.0,
                |v| format!("{:.0}%", v * 100.0),
            );
            row(ui, crate::i18n::t("Dimensione", "Size"), |ui| {
                widgets::segmented(
                    ui,
                    &mut s.size,
                    &[
                        (SizeMode::Fixed, crate::i18n::t("Per fascia", "Per band")),
                        (
                            SizeMode::ByBrightness,
                            crate::i18n::t("Per luminosità", "By brightness"),
                        ),
                    ],
                );
            });
            row(ui, crate::i18n::t("Griglia", "Grid"), |ui| {
                widgets::segmented(
                    ui,
                    &mut s.layout,
                    &[
                        (Layout::Square, crate::i18n::t("Quadrata", "Square")),
                        (Layout::Hex, crate::i18n::t("Esagonale", "Hexagonal")),
                    ],
                );
            });
            slider_f32(
                ui,
                crate::i18n::t("Rotazione", "Rotation"),
                &mut s.rotation,
                -180.0..=180.0,
                0.0,
                |v| format!("{v:.0}°"),
            );
            slider_f32(
                ui,
                crate::i18n::t("Rotazione casuale", "Random rotation"),
                &mut s.rotation_jitter,
                0.0..=180.0,
                0.0,
                |v| format!("±{v:.0}°"),
            );
            slider_f32(
                ui,
                crate::i18n::t("Sfumatura fasce", "Band feather"),
                &mut s.feather,
                0.0..=1.0,
                0.0,
                |v| format!("{:.0}%", v * 100.0),
            );
            if s.feather > 0.0 {
                row(
                    ui,
                    crate::i18n::t("Stile sfumatura", "Feather style"),
                    |ui| {
                        widgets::segmented(
                            ui,
                            &mut s.feather_style,
                            &[
                                (Feather::Ordered, crate::i18n::t("Ordinata", "Ordered")),
                                (Feather::Random, crate::i18n::t("Casuale", "Random")),
                            ],
                        );
                    },
                );
            }
            slider_f32(
                ui,
                crate::i18n::t("Tono", "Tone"),
                &mut s.tone,
                -2.0..=2.0,
                0.0,
                |v| format!("{v:+.1}"),
            );
            row(ui, crate::i18n::t("Bordi netti", "Hard edges"), |ui| {
                ui.checkbox(&mut s.crisp, "").on_hover_text(crate::i18n::t(
                    "Senza anti-aliasing: pixel puliti, adatti a stampa e pixel art",
                    "No anti-aliasing: clean pixels, good for print and pixel art",
                ));
            });
            if s.rotation_jitter > 0.0 || (s.feather > 0.0 && s.feather_style == Feather::Random) {
                row(ui, crate::i18n::t("Seme", "Seed"), |ui| {
                    ui.add(egui::DragValue::new(&mut s.seed).range(0..=99_999));
                });
            }
        },
    );

    widgets::section(
        ui,
        "sec-shapes-color",
        crate::i18n::t("Colori forme", "Shape colours"),
        "",
        true,
        |ui| {
            row(ui, crate::i18n::t("Colore forme", "Shape colour"), |ui| {
                widgets::segmented(
                    ui,
                    &mut s.color,
                    &[
                        (ShapeColor::Mono, "Mono"),
                        (ShapeColor::Palette, "Palette"),
                        (ShapeColor::Source, crate::i18n::t("Originale", "Original")),
                        (ShapeColor::Bands, crate::i18n::t("Per fascia", "Per band")),
                    ],
                );
            });
            color_field(
                ui,
                crate::i18n::t("Sfondo", "Background"),
                &mut s.background,
            );
            row(
                ui,
                crate::i18n::t("Scuro su chiaro", "Dark on light"),
                |ui| {
                    ui.checkbox(&mut s.invert, "");
                },
            );
        },
    );

    let summary = format!("{}", s.custom.len());
    widgets::section(
        ui,
        "sec-shapes-custom",
        crate::i18n::t("Forme personalizzate", "Custom shapes"),
        &summary,
        false,
        |ui| {
            ui.label(
                RichText::new(crate::i18n::t(
                    "Da un PNG con trasparenza, o da un'immagine scura su fondo chiaro.",
                    "From a PNG with transparency, or a dark image on a light background.",
                ))
                .small()
                .color(theme::TEXT_MUTED),
            );
            let mut remove = None;
            for (i, c) in s.custom.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(format!("★ {}", c.name));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .small_button("✕")
                            .on_hover_text(crate::i18n::t("Elimina", "Delete"))
                            .clicked()
                        {
                            remove = Some(i);
                        }
                    });
                });
            }
            if let Some(i) = remove {
                s.custom.remove(i);
                for b in &mut s.bands {
                    if let Shape::Custom(j) = b.shape {
                        if j as usize == i {
                            b.shape = Shape::Empty;
                        } else if j as usize > i {
                            b.shape = Shape::Custom(j - 1);
                        }
                    }
                }
            }
            if s.custom.len() < 32
                && widgets::dashed(
                    ui,
                    crate::i18n::t("+ Forma da immagine…", "+ Shape from image…"),
                )
                .clicked()
            {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter(
                        crate::i18n::t("Immagini", "Images"),
                        dither_core::io::IMAGE_EXTS,
                    )
                    .pick_file()
                {
                    match dither_core::io::load(&path) {
                        Ok(img) => {
                            let name = path
                                .file_stem()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_else(|| "forma".into());
                            s.custom.push(CustomShape::from_image(name, &img));
                            // Use it right away in the densest band.
                            if let Some(b) = s.bands.last_mut() {
                                b.shape = Shape::Custom(s.custom.len() as u16 - 1);
                            }
                        }
                        Err(e) => log::warn!("custom shape {}: {e}", path.display()),
                    }
                }
            }
        },
    );
}
