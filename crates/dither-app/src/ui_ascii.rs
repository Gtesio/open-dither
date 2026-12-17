//! Inspector section of the ASCII tool.

use crate::i18n::t;
use crate::theme;
use crate::widgets::{self, row, slider_f32, slider_u32};
use dither_core::ascii::{AsciiFont, Charset, Distribution, GlyphColor};
use dither_core::AsciiSettings;
use eframe::egui::{self, RichText, Ui};

pub fn ascii_section(ui: &mut Ui, s: &mut AsciiSettings) {
    let summary = charset_label(s.charset);
    widgets::section(
        ui,
        "sec-ascii-looks",
        t("Stili rapidi", "Quick styles"),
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
        t("Caratteri", "Characters"),
        summary,
        true,
        |ui| {
            row(ui, t("Set di caratteri", "Character set"), |ui| {
                egui::ComboBox::from_id_salt("charset")
                    .selected_text(charset_label(s.charset))
                    .width(170.0)
                    .show_ui(ui, |ui| {
                        for c in Charset::ALL {
                            ui.selectable_value(&mut s.charset, c, charset_label(c));
                        }
                    });
            });
            match s.charset {
                Charset::Custom => {
                    ui.add(
                        egui::TextEdit::singleline(&mut s.custom)
                            .font(egui::TextStyle::Monospace)
                            .desired_width(f32::INFINITY)
                            .hint_text(t(
                                "dal più chiaro al più denso, es.  .oO@",
                                "from lightest to densest, e.g.  .oO@",
                            )),
                    );
                }
                Charset::Text => {
                    ui.add(
                        egui::TextEdit::singleline(&mut s.custom)
                            .desired_width(f32::INFINITY)
                            .hint_text(t(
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
            row(ui, t("Carattere tipografico", "Typeface"), |ui| {
                if ui
                    .button("File…")
                    .on_hover_text(t(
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
                let mut opts = vec![(0, "Mono"), (1, t("Gotico", "Gothic"))];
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
            });
            if !matches!(
                s.charset,
                Charset::Braille | Charset::Arrows | Charset::Text
            ) {
                row(ui, t("Distribuzione", "Distribution"), |ui| {
                    widgets::segmented(
                        ui,
                        &mut s.distribution,
                        &[
                            (Distribution::Linear, t("Lineare", "Linear")),
                            (
                                Distribution::BrightnessMatched,
                                t("Per luminosità", "By brightness"),
                            ),
                        ],
                    );
                });
            }
            let (_, h) = s.cell_size();
            slider_u32(
                ui,
                t("Larghezza cella", "Cell width"),
                &mut s.cell,
                3..=48,
                8,
                |v| format!("{v}×{h} px"),
            );
            slider_f32(
                ui,
                t("Proporzione cella", "Cell aspect ratio"),
                &mut s.aspect,
                0.5..=4.0,
                2.0,
                |v| format!("1:{v:.1}"),
            );
            slider_f32(
                ui,
                t("Contrasto", "Contrast"),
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
                    t("Soglia", "Threshold"),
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
        t("Colori", "Colours"),
        "",
        true,
        |ui| {
            row(ui, t("Colore caratteri", "Character colour"), |ui| {
                widgets::segmented(
                    ui,
                    &mut s.color,
                    &[
                        (GlyphColor::Mono, "Mono"),
                        (GlyphColor::Palette, "Palette"),
                        (GlyphColor::Source, t("Originale", "Original")),
                    ],
                );
            });
            if s.color == GlyphColor::Mono {
                widgets::color_or_palette(ui, t("Inchiostro", "Ink"), &mut s.foreground);
            }
            widgets::color_or_palette(ui, t("Sfondo", "Background"), &mut s.background);
            row(ui, t("Scuro su chiaro", "Dark on light"), |ui| {
                ui.checkbox(&mut s.invert, "");
            });
        },
    );
    widgets::section(
        ui,
        "sec-ascii-anim",
        t("Animazione caratteri", "Character animation"),
        "",
        false,
        |ui| {
            slider_f32(
                ui,
                t("Spostamento caratteri", "Character offset"),
                &mut s.offset,
                -40.0..=40.0,
                0.0,
                |v| format!("{v:+.0}"),
            );
            slider_f32(
                ui,
                t("Sfarfallio", "Flicker"),
                &mut s.flicker,
                0.0..=1.0,
                0.0,
                |v| format!("{:.0}%", v * 100.0),
            );
            row(ui, t("Seme", "Seed"), |ui| {
                ui.add(egui::DragValue::new(&mut s.seed).range(0..=99_999));
            });
            ui.label(
                RichText::new(t(
                    "In modalità Video anima «Spostamento caratteri» per farli \
                        scorrere (nel testo: la frase scorre). Con «Seed ogni N \
                        fot.» lo sfarfallio cambia nel tempo.",
                    "In Video mode animate «Character offset» to scroll them (in \
                        text mode the phrase scrolls). With «Seed every N fr.» the \
                        flicker changes over time.",
                ))
                .small()
                .color(theme::TEXT_MUTED),
            );
            ui.label(
                RichText::new(t(
                    "Esporta come TXT per avere il testo, o come PNG/MP4/GIF per l'immagine.",
                    "Export as TXT for the text, or as PNG/MP4/GIF for the image.",
                ))
                .small()
                .color(theme::TEXT_MUTED),
            );
        },
    );
}

fn charset_label(c: Charset) -> &'static str {
    match c {
        Charset::Standard => "Standard",
        Charset::Detailed => t("Dettagliato (70)", "Detailed (70)"),
        Charset::Blocks => t("Blocchi ░▒▓█", "Blocks ░▒▓█"),
        Charset::Binary => t("Binario 01", "Binary 01"),
        Charset::Dots => t("Punti ·•●", "Dots ·•●"),
        Charset::Letters => t("Lettere", "Letters"),
        Charset::Symbols => t("Simboli Unicode", "Unicode symbols"),
        Charset::Geometric => t("Forme geometriche", "Geometric shapes"),
        Charset::Lines => t("Linee ─┼╬", "Lines ─┼╬"),
        Charset::Braille => "Braille",
        Charset::Arrows => t("Frecce", "Arrows"),
        Charset::Medieval => t("Medievale", "Medieval"),
        Charset::Text => t("Testo / nome", "Text / name"),
        Charset::Custom => t("Personalizzato", "Custom"),
    }
}

fn charset_hint(c: Charset) -> Option<&'static str> {
    match c {
        Charset::Braille => Some(t(
            "Ogni cella è 2×4 punti, accesi uno per uno dall'immagine.",
            "Each cell is 2×4 dots, each lit from the image.",
        )),
        Charset::Arrows => Some(t(
            "Le frecce puntano verso la luce; le zone piatte diventano punti.",
            "Arrows point towards the light; flat areas become dots.",
        )),
        Charset::Text => Some(t(
            "La frase viene scritta, in ordine, sulle celle illuminate.",
            "The phrase is written, in order, over the lit cells.",
        )),
        _ => None,
    }
}

fn font_label(f: &AsciiFont) -> String {
    match f {
        AsciiFont::Mono => "Mono".into(),
        AsciiFont::Gothic => t("Gotico", "Gothic").into(),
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
            t("Frecce", "Arrows"),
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
            t("Medievale", "Medieval"),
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
            t("Il tuo nome", "Your name"),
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
        (t("Classico", "Classic"), d()),
    ]
}
