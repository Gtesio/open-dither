//! Parameter editors for algorithms and effects, and the effect stack.

use crate::theme::{self, Accent};
use crate::widgets::{self, slider_f32, slider_u32};
use dither_core::dither::DotShape;
use dither_core::fx::{Axis, BlendMode, Texture};
use dither_core::{Algorithm, Effect, Layer, Stage};
use eframe::egui::{self, RichText, Ui};

fn pct(v: f32) -> String {
    format!("{:.0}%", v * 100.0)
}
fn px(v: f32) -> String {
    format!("{v:.0} px")
}
fn px_u(v: u32) -> String {
    format!("{v} px")
}
fn deg(v: f32) -> String {
    format!("{v:.0}°")
}
fn num(v: f32) -> String {
    format!("{v:.2}")
}

/// Extra controls for the selected algorithm. Returns true if anything changed.
pub fn algorithm_params(ui: &mut Ui, alg: &mut Algorithm) -> bool {
    let mut c = false;
    match alg {
        Algorithm::ModulatedDiffusion {
            kernel,
            shape,
            period,
            angle,
            strength,
        } => {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Kernel").color(theme::TEXT_2));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("md-kernel")
                        .width(150.0)
                        .selected_text(crate::catalog::kernel_label(*kernel))
                        .show_ui(ui, |ui| {
                            for k in dither_core::dither::Kernel::ALL {
                                c |= ui
                                    .selectable_value(kernel, k, crate::catalog::kernel_label(k))
                                    .changed();
                            }
                        });
                });
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new(crate::i18n::t("Forma", "Shape")).color(theme::TEXT_2));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    use dither_core::dither::diffusion::ModShape;
                    c |= widgets::segmented(
                        ui,
                        shape,
                        &[
                            (ModShape::Rings, crate::i18n::t("Anelli", "Rings")),
                            (ModShape::Lines, crate::i18n::t("Linee", "Lines")),
                            (ModShape::Sine, crate::i18n::t("Onda", "Wave")),
                        ],
                    );
                });
            });
            c |= slider_f32(
                ui,
                crate::i18n::t("Periodo", "Period"),
                period,
                2.0..=64.0,
                12.0,
                px,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Angolo", "Angle"),
                angle,
                0.0..=180.0,
                90.0,
                deg,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Intensità modulazione", "Modulation strength"),
                strength,
                0.0..=10.0,
                3.0,
                num,
            );
        }
        Algorithm::Wave {
            matrix,
            amplitude,
            wavelength,
            phase,
            spread,
        } => {
            ui.horizontal(|ui| {
                ui.label(RichText::new(crate::i18n::t("Matrice", "Matrix")).color(theme::TEXT_2));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("wave-matrix")
                        .width(150.0)
                        .selected_text(crate::catalog::matrix_label(*matrix))
                        .show_ui(ui, |ui| {
                            for m in dither_core::dither::Matrix::ALL {
                                c |= ui
                                    .selectable_value(matrix, m, crate::catalog::matrix_label(m))
                                    .changed();
                            }
                        });
                });
            });
            c |= slider_f32(
                ui,
                crate::i18n::t("Ampiezza onda", "Wave amplitude"),
                amplitude,
                0.0..=40.0,
                6.0,
                px,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Lunghezza d'onda", "Wavelength"),
                wavelength,
                4.0..=200.0,
                48.0,
                px,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Fase", "Phase"),
                phase,
                0.0..=1.0,
                0.0,
                pct,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Ampiezza soglia", "Threshold spread"),
                spread,
                0.0..=255.0,
                128.0,
                |v| format!("{v:.0}"),
            );
            ui.label(
                RichText::new(crate::i18n::t(
                    "Anima «Fase» nella timeline per far scorrere le onde.",
                    "Animate «Phase» in the timeline to make the waves move.",
                ))
                .small()
                .color(theme::TEXT_MUTED),
            );
        }
        Algorithm::Threshold => {
            ui.label(
                RichText::new(crate::i18n::t(
                    "Ogni pixel prende il colore più vicino, senza dithering.",
                    "Each pixel takes the nearest colour, without dithering.",
                ))
                .color(theme::TEXT_MUTED),
            );
        }
        Algorithm::ErrorDiffusion {
            serpentine,
            strength,
            ..
        } => {
            c |= slider_f32(
                ui,
                crate::i18n::t("Intensità diffusione", "Diffusion strength"),
                strength,
                0.0..=1.0,
                1.0,
                pct,
            );
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(crate::i18n::t("Scansione a serpentina", "Serpentine scan"))
                        .color(theme::TEXT_2),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    c |= ui.checkbox(serpentine, "").changed();
                });
            });
        }
        Algorithm::Ordered { spread, .. } => {
            c |= slider_f32(
                ui,
                crate::i18n::t("Ampiezza soglia", "Threshold spread"),
                spread,
                0.0..=255.0,
                128.0,
                |v| format!("{v:.0}"),
            );
        }
        Algorithm::Halftone { shape, cell, angle } => {
            c |= shape_picker(ui, shape);
            c |= slider_f32(
                ui,
                crate::i18n::t("Dimensione cella", "Cell size"),
                cell,
                2.0..=64.0,
                8.0,
                px,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Angolo", "Angle"),
                angle,
                0.0..=90.0,
                45.0,
                deg,
            );
        }
        Algorithm::CmykHalftone { shape, cell, angle } => {
            c |= shape_picker(ui, shape);
            c |= slider_f32(
                ui,
                crate::i18n::t("Dimensione cella", "Cell size"),
                cell,
                2.0..=64.0,
                8.0,
                px,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Rotazione retini", "Screen angles"),
                angle,
                0.0..=90.0,
                0.0,
                deg,
            );
            ui.label(
                RichText::new(crate::i18n::t(
                    "Il CMYK usa i propri inchiostri: la palette non si applica.",
                    "CMYK uses its own inks: the palette doesn't apply.",
                ))
                .small()
                .color(theme::TEXT_MUTED),
            );
        }
        Algorithm::Modulation {
            mode,
            spacing,
            angle,
            amplitude,
            frequency,
        } => {
            c |= slider_f32(
                ui,
                crate::i18n::t("Distanza linee", "Line spacing"),
                spacing,
                2.0..=48.0,
                6.0,
                px,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Angolo", "Angle"),
                angle,
                -90.0..=90.0,
                0.0,
                deg,
            );
            if *mode == dither_core::dither::ModulationMode::Wave {
                c |= slider_f32(
                    ui,
                    crate::i18n::t("Ampiezza onda", "Wave amplitude"),
                    amplitude,
                    0.0..=2.0,
                    0.4,
                    num,
                );
                c |= slider_f32(
                    ui,
                    crate::i18n::t("Frequenza", "Frequency"),
                    frequency,
                    0.05..=4.0,
                    0.5,
                    num,
                );
            }
        }
        Algorithm::Woodcut {
            spacing,
            angle,
            smoothing,
            tint,
            ..
        } => {
            c |= slider_f32(
                ui,
                crate::i18n::t("Distanza linee", "Line spacing"),
                spacing,
                2.0..=32.0,
                6.0,
                px,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Angolo", "Angle"),
                angle,
                -90.0..=90.0,
                30.0,
                deg,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Semplificazione", "Simplification"),
                smoothing,
                0.0..=12.0,
                1.5,
                num,
            );
            c |= check(
                ui,
                crate::i18n::t(
                    "Carta colorata dalla palette",
                    "Paper coloured from the palette",
                ),
                tint,
            );
            ui.label(
                RichText::new(
                    crate::i18n::t("Consiglio: usa una scala pixel alta e pochi colori per un effetto da xilografia.", "Tip: use a high pixel scale and few colours for a woodcut look."),
                )
                .small()
                .color(theme::TEXT_MUTED),
            );
        }
        Algorithm::Tile { cell, spread, .. } => {
            c |= slider_f32(
                ui,
                crate::i18n::t("Dimensione motivo", "Pattern size"),
                cell,
                2.0..=64.0,
                8.0,
                px,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Ampiezza soglia", "Threshold spread"),
                spread,
                0.0..=255.0,
                160.0,
                |v| format!("{v:.0}"),
            );
        }
        Algorithm::Beehive {
            cell,
            spread,
            lines,
        } => {
            c |= slider_f32(
                ui,
                crate::i18n::t("Dimensione cella", "Cell size"),
                cell,
                2.0..=64.0,
                8.0,
                px,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Ampiezza soglia", "Threshold spread"),
                spread,
                0.0..=255.0,
                160.0,
                |v| format!("{v:.0}"),
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Linee glitch", "Glitch lines"),
                lines,
                0.0..=40.0,
                0.0,
                num,
            );
            ui.label(
                RichText::new(crate::i18n::t("Bitmap glitch: celle piccole (3–5 px), linee alte, poca luminosità e molto contrasto.", "Glitched bitmap: small cells (3–5 px), high lines, low brightness and lots of contrast."))
                    .small()
                    .color(theme::TEXT_MUTED),
            );
        }
        Algorithm::Ostromoukhov { strength } => {
            c |= slider_f32(
                ui,
                crate::i18n::t("Intensità diffusione", "Diffusion strength"),
                strength,
                0.0..=1.0,
                1.0,
                pct,
            );
            ui.label(
                RichText::new(crate::i18n::t(
                    "Pesi che cambiano con il tono: niente vermi né trame regolari nei grigi.",
                    "Weights that change with the tone: no worms or regular textures in the greys.",
                ))
                .small()
                .color(theme::TEXT_MUTED),
            );
        }
        Algorithm::Riemersma { strength } => {
            c |= slider_f32(
                ui,
                crate::i18n::t("Intensità diffusione", "Diffusion strength"),
                strength,
                0.0..=1.0,
                1.0,
                pct,
            );
            ui.label(
                RichText::new(crate::i18n::t(
                    "Diffonde l'errore lungo una curva di Hilbert: niente direzioni preferite.",
                    "Spreads the error along a Hilbert curve: no preferred directions.",
                ))
                .small()
                .color(theme::TEXT_MUTED),
            );
        }
        Algorithm::AtkinsonLines {
            strength,
            bias,
            spacing,
        } => {
            c |= slider_f32(
                ui,
                crate::i18n::t("Modulazione", "Modulation"),
                strength,
                0.0..=10.0,
                3.0,
                num,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Spinta orizzontale", "Horizontal push"),
                bias,
                0.0..=10.0,
                6.0,
                num,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Distanza linee", "Line spacing"),
                spacing,
                2.0..=24.0,
                4.0,
                px,
            );
        }
    }
    c
}

fn shape_picker(ui: &mut Ui, shape: &mut DotShape) -> bool {
    ui.horizontal(|ui| {
        ui.label(RichText::new(crate::i18n::t("Forma punto", "Dot shape")).color(theme::TEXT_2));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            widgets::segmented(
                ui,
                shape,
                &[
                    (DotShape::Round, "●"),
                    (DotShape::Square, "■"),
                    (DotShape::Diamond, "◆"),
                    (DotShape::Line, "▬"),
                ],
            )
        })
        .inner
    })
    .inner
}

/// Groups of the "add effect" menu: (Italian, English) titles.
const EFFECT_GROUPS: [(&str, &str); 4] = [
    ("Luce", "Light"),
    ("Colore e lente", "Colour and lens"),
    ("Glitch", "Glitch"),
    ("Grana e texture", "Grain and texture"),
];

fn effect_group(e: &Effect) -> usize {
    match e {
        Effect::Glow { .. } | Effect::EpsilonGlow { .. } | Effect::NeoGlow { .. } => 0,
        Effect::Tint { .. }
        | Effect::ChannelShift { .. }
        | Effect::ChromaticAberration { .. }
        | Effect::LensCurve { .. }
        | Effect::Vignette { .. } => 1,
        Effect::JpegGlitch { .. }
        | Effect::PixelSort { .. }
        | Effect::RowShift { .. }
        | Effect::Waveform { .. }
        | Effect::BitCrush { .. }
        | Effect::Vhs { .. }
        | Effect::Scanlines { .. } => 2,
        Effect::Paper { .. }
        | Effect::Noise { .. }
        | Effect::Grain { .. }
        | Effect::Subtexture { .. }
        | Effect::Photocopy { .. }
        | Effect::Paint { .. } => 3,
    }
}

pub fn effect_label(e: &Effect) -> &'static str {
    match e {
        Effect::ChromaticAberration { .. } => {
            crate::i18n::t("Aberrazione cromatica", "Chromatic aberration")
        }
        Effect::Glow { .. } => crate::i18n::t("Bagliore", "Glow"),
        Effect::JpegGlitch { .. } => crate::i18n::t("Glitch JPEG", "JPEG glitch"),
        Effect::PixelSort { .. } => "Pixel sort",
        Effect::RowShift { .. } => crate::i18n::t("Spostamento righe", "Row shift"),
        Effect::Paper { .. } => crate::i18n::t("Texture carta", "Paper texture"),
        Effect::Noise { .. } => crate::i18n::t("Rumore", "Noise"),
        Effect::EpsilonGlow { .. } => "Epsilon Glow",
        Effect::NeoGlow { .. } => crate::i18n::t("Neo Glow (scie)", "Neo Glow (trails)"),
        Effect::Tint { .. } => crate::i18n::t("Tinta", "Tint"),
        Effect::LensCurve { .. } => crate::i18n::t("Curva lente", "Lens curve"),
        Effect::Vignette { .. } => crate::i18n::t("Vignettatura", "Vignette"),
        Effect::Grain { .. } => crate::i18n::t("Grana pellicola", "Film grain"),
        Effect::ChannelShift { .. } => {
            crate::i18n::t("Spostamento canali RGB", "RGB channel shift")
        }
        Effect::Subtexture { .. } => crate::i18n::t("Sottotrama", "Subtexture"),
        Effect::Photocopy { .. } => crate::i18n::t("Fotocopia", "Photocopy"),
        Effect::Waveform { .. } => "Waveform",
        Effect::Scanlines { .. } => crate::i18n::t("Linee CRT", "CRT scanlines"),
        Effect::BitCrush { .. } => "Bit crush",
        Effect::Vhs { .. } => crate::i18n::t("Tracking VHS", "VHS tracking"),
        Effect::Paint { .. } => crate::i18n::t("Pittura (mixed media)", "Paint (mixed media)"),
    }
}

fn blend_label(m: BlendMode) -> &'static str {
    match m {
        BlendMode::Normal => crate::i18n::t("Normale", "Normal"),
        BlendMode::Multiply => crate::i18n::t("Moltiplica", "Multiply"),
        BlendMode::Screen => crate::i18n::t("Scherma", "Screen"),
        BlendMode::Overlay => crate::i18n::t("Sovrapponi", "Overlay"),
        BlendMode::SoftLight => crate::i18n::t("Luce soffusa", "Soft light"),
        BlendMode::Add => crate::i18n::t("Aggiungi", "Add"),
        BlendMode::Color => crate::i18n::t("Colore", "Colour"),
    }
}

fn texture_label(t: Texture) -> &'static str {
    match t {
        Texture::Lines => crate::i18n::t("Righe", "Lines"),
        Texture::Dots => crate::i18n::t("Puntini", "Dots"),
        Texture::Grid => crate::i18n::t("Griglia", "Grid"),
        Texture::Diagonal => crate::i18n::t("Diagonali", "Diagonals"),
        Texture::Crosshatch => crate::i18n::t("Tratteggio incrociato", "Crosshatch"),
        Texture::Noise => crate::i18n::t("Rumore", "Noise"),
    }
}

fn axis_picker(ui: &mut Ui, axis: &mut Axis) -> bool {
    ui.horizontal(|ui| {
        ui.label(RichText::new(crate::i18n::t("Asse", "Axis")).color(theme::TEXT_2));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            widgets::segmented(
                ui,
                axis,
                &[
                    (Axis::Horizontal, crate::i18n::t("Orizz.", "Horiz.")),
                    (Axis::Vertical, "Vert."),
                    (Axis::Both, crate::i18n::t("Entrambi", "Both")),
                ],
            )
        })
        .inner
    })
    .inner
}

fn seed(ui: &mut Ui, seed: &mut u32) -> bool {
    ui.horizontal(|ui| {
        ui.label(RichText::new(crate::i18n::t("Seme casuale", "Random seed")).color(theme::TEXT_2));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mut c = false;
            if ui.small_button(crate::i18n::t("Nuovo", "New")).clicked() {
                *seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345) % 100_000;
                c = true;
            }
            c | ui.add(egui::DragValue::new(seed)).changed()
        })
        .inner
    })
    .inner
}

fn check(ui: &mut Ui, label: &str, v: &mut bool) -> bool {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).color(theme::TEXT_2));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.checkbox(v, "").changed()
        })
        .inner
    })
    .inner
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
                crate::i18n::t("Spostamento X", "Offset X"),
                offset_x,
                -30.0..=30.0,
                3.0,
                px,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Spostamento Y", "Offset Y"),
                offset_y,
                -30.0..=30.0,
                0.0,
                px,
            );
            c |= check(
                ui,
                crate::i18n::t(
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
            c |= slider_f32(
                ui,
                crate::i18n::t("Soglia", "Threshold"),
                threshold,
                0.0..=1.0,
                0.6,
                num,
            );
            c |= slider_u32(
                ui,
                crate::i18n::t("Raggio", "Radius"),
                radius,
                1..=60,
                8,
                |v| format!("{v} px"),
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Intensità", "Intensity"),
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
                crate::i18n::t("Qualità", "Quality"),
                quality,
                1.0..=100.0,
                15.0,
                |v| format!("{v:.0}"),
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Blocchi corrotti", "Corrupted blocks"),
                corruption,
                0.0..=1.0,
                0.05,
                pct,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Righe di blocchi spostate", "Shifted block rows"),
                block_shift,
                0.0..=1.0,
                0.0,
                pct,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Canali scambiati", "Swapped channels"),
                channel_swap,
                0.0..=1.0,
                0.0,
                pct,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Linee sfalsate", "Offset lines"),
                scanline_offset,
                0.0..=1.0,
                0.0,
                pct,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Blocchi rimescolati", "Scrambled blocks"),
                block_scramble,
                0.0..=1.0,
                0.0,
                pct,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Interlacciamento rotto", "Broken interlace"),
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
                crate::i18n::t("Da luminosità", "From brightness"),
                low,
                0.0..=1.0,
                0.25,
                num,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("A luminosità", "By brightness"),
                high,
                0.0..=1.0,
                0.8,
                num,
            );
            c |= check(ui, crate::i18n::t("Verticale", "Vertical"), vertical);
            c |= check(
                ui,
                crate::i18n::t("Ordine inverso", "Reverse order"),
                reverse,
            );
        }
        Effect::RowShift {
            max_shift,
            probability,
            band,
            seed: s,
        } => {
            c |= slider_f32(
                ui,
                crate::i18n::t("Spostamento massimo", "Maximum shift"),
                max_shift,
                0.0..=1.0,
                0.08,
                pct,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Probabilità", "Probability"),
                probability,
                0.0..=1.0,
                0.15,
                pct,
            );
            c |= slider_u32(
                ui,
                crate::i18n::t("Altezza fascia", "Band height"),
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
                crate::i18n::t("Intensità", "Intensity"),
                strength,
                0.0..=1.0,
                0.25,
                pct,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Scala", "Scale"),
                scale,
                0.1..=8.0,
                1.0,
                num,
            );
            c |= seed(ui, s);
        }
        Effect::Noise {
            amount,
            monochrome,
            seed: s,
        } => {
            c |= slider_f32(
                ui,
                crate::i18n::t("Quantità", "Amount"),
                amount,
                0.0..=1.0,
                0.15,
                pct,
            );
            c |= check(
                ui,
                crate::i18n::t("Monocromatico", "Monochrome"),
                monochrome,
            );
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
                crate::i18n::t("Soglia", "Threshold"),
                threshold,
                0.0..=1.0,
                0.55,
                num,
            );
            c |= slider_u32(
                ui,
                crate::i18n::t("Raggio", "Radius"),
                radius,
                1..=64,
                16,
                |v| format!("{v} px"),
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Intensità", "Intensity"),
                intensity,
                0.0..=3.0,
                1.0,
                num,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Allungamento", "Stretch"),
                aspect,
                0.2..=8.0,
                3.0,
                |v| format!("{v:.1}×"),
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Direzione", "Direction"),
                angle,
                -90.0..=90.0,
                0.0,
                deg,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Attenuazione", "Falloff"),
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
                crate::i18n::t("Lunghezza scie", "Trail length"),
                length,
                1..=400,
                40,
                |v| format!("{v} px"),
            );
            let mut o = *offset as f32;
            if slider_f32(
                ui,
                crate::i18n::t("Distacco", "Separation"),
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
                crate::i18n::t("Sfalsamento", "Stagger"),
                stagger,
                0.0..=1.0,
                0.4,
                pct,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Ombra ↔ luce", "Shadow ↔ light"),
                gleam,
                -1.0..=1.0,
                0.7,
                |v| format!("{v:+.2}"),
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Attenuazione", "Falloff"),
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
            ui.horizontal(|ui| {
                ui.label(RichText::new(crate::i18n::t("Colore", "Colour")).color(theme::TEXT_2));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let col =
                        dither_core::Rgb::from_hex(color).unwrap_or(dither_core::Rgb(255, 0, 0));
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
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new(crate::i18n::t("Fusione", "Blend")).color(theme::TEXT_2));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("tint-blend")
                        .selected_text(blend_label(*blend))
                        .show_ui(ui, |ui| {
                            for m in BlendMode::ALL {
                                c |= ui.selectable_value(blend, m, blend_label(m)).changed();
                            }
                        });
                });
            });
            c |= slider_f32(
                ui,
                crate::i18n::t("Opacità", "Opacity"),
                opacity,
                0.0..=1.0,
                0.6,
                pct,
            );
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
                crate::i18n::t("Curvatura", "Curvature"),
                strength,
                -1.0..=1.0,
                0.3,
                |v| format!("{v:+.2}"),
            );
            c |= slider_f32(ui, "Zoom", zoom, 0.5..=2.0, 1.05, |v| format!("{v:.2}×"));
            c |= slider_f32(
                ui,
                crate::i18n::t("Centro X", "Centre X"),
                center_x,
                0.0..=1.0,
                0.5,
                pct,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Centro Y", "Centre Y"),
                center_y,
                0.0..=1.0,
                0.5,
                pct,
            );
            c |= axis_picker(ui, axis);
        }
        Effect::Vignette {
            amount,
            size,
            softness,
        } => {
            c |= slider_f32(
                ui,
                crate::i18n::t("Quantità", "Amount"),
                amount,
                -1.0..=1.0,
                0.6,
                |v| format!("{v:+.2}"),
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Inizio", "Start"),
                size,
                0.0..=1.0,
                0.45,
                pct,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Morbidezza", "Softness"),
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
            c |= slider_f32(
                ui,
                crate::i18n::t("Quantità", "Amount"),
                amount,
                0.0..=1.0,
                0.2,
                pct,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Dimensione grana", "Grain size"),
                size,
                0.5..=8.0,
                1.5,
                |v| format!("{v:.1} px"),
            );
            c |= check(
                ui,
                crate::i18n::t("Monocromatica", "Monochromatic"),
                monochrome,
            );
            c |= seed(ui, s);
        }
        Effect::ChannelShift {
            distance,
            angle,
            red,
            green,
            blue,
        } => {
            c |= slider_f32(
                ui,
                crate::i18n::t("Distanza", "Distance"),
                distance,
                0.0..=40.0,
                4.0,
                px,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Angolo", "Angle"),
                angle,
                -180.0..=180.0,
                0.0,
                deg,
            );
            let signed = |v: f32| format!("{v:+.2}");
            c |= slider_f32(
                ui,
                crate::i18n::t("Rosso", "Red"),
                red,
                -1.0..=1.0,
                1.0,
                signed,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Verde", "Green"),
                green,
                -1.0..=1.0,
                0.0,
                signed,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Blu", "Blue"),
                blue,
                -1.0..=1.0,
                -1.0,
                signed,
            );
        }
        Effect::Subtexture {
            pattern,
            scale,
            strength,
            angle,
        } => {
            ui.horizontal(|ui| {
                ui.label(RichText::new(crate::i18n::t("Motivo", "Pattern")).color(theme::TEXT_2));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("subtexture")
                        .selected_text(texture_label(*pattern))
                        .show_ui(ui, |ui| {
                            for t in Texture::ALL {
                                c |= ui.selectable_value(pattern, t, texture_label(t)).changed();
                            }
                        });
                });
            });
            c |= slider_f32(
                ui,
                crate::i18n::t("Scala", "Scale"),
                scale,
                1.0..=40.0,
                4.0,
                px,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Intensità", "Intensity"),
                strength,
                0.0..=1.0,
                0.35,
                pct,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Angolo", "Angle"),
                angle,
                -90.0..=90.0,
                0.0,
                deg,
            );
        }
        Effect::Photocopy {
            contrast,
            toner,
            streaks,
            seed: s,
        } => {
            c |= slider_f32(
                ui,
                crate::i18n::t("Contrasto", "Contrast"),
                contrast,
                0.0..=1.0,
                0.6,
                pct,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Polvere di toner", "Toner dust"),
                toner,
                0.0..=1.0,
                0.4,
                pct,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Strisce", "Streaks"),
                streaks,
                0.0..=1.0,
                0.4,
                pct,
            );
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
                crate::i18n::t("Ampiezza", "Amplitude"),
                amplitude,
                0.0..=80.0,
                12.0,
                px,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Frequenza", "Frequency"),
                frequency,
                0.1..=40.0,
                3.0,
                num,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Fase", "Phase"),
                phase,
                0.0..=1.0,
                0.0,
                pct,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Disturbo", "Jitter"),
                jitter,
                0.0..=1.0,
                0.3,
                pct,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Separazione colori", "Colour split"),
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
                crate::i18n::t("Distanza linee", "Line spacing"),
                spacing,
                2.0..=16.0,
                3.0,
                px,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Scurimento", "Darkening"),
                darkness,
                0.0..=1.0,
                0.5,
                pct,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Fosfori RGB", "RGB phosphors"),
                phosphor,
                0.0..=1.0,
                0.3,
                pct,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Scorrimento", "Roll"),
                roll,
                0.0..=1.0,
                0.0,
                pct,
            );
        }
        Effect::BitCrush {
            bits,
            corruption,
            seed: s,
        } => {
            c |= slider_u32(
                ui,
                crate::i18n::t("Bit per canale", "Bits per channel"),
                bits,
                1..=8,
                3,
                |v| v.to_string(),
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Bit corrotti", "Corrupted bits"),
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
                crate::i18n::t("Posizione banda", "Band position"),
                position,
                0.0..=1.0,
                0.7,
                pct,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Altezza banda", "Band height"),
                height,
                0.0..=1.0,
                0.12,
                pct,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Slittamento", "Slip"),
                shift,
                0.0..=120.0,
                30.0,
                px,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Rumore", "Noise"),
                noise,
                0.0..=1.0,
                0.5,
                pct,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Sbavatura colore", "Colour bleed"),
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
            c |= slider_u32(
                ui,
                crate::i18n::t("Pennellata", "Brush stroke"),
                radius,
                1..=12,
                4,
                px_u,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Tela", "Canvas"),
                canvas,
                0.0..=1.0,
                0.5,
                pct,
            );
            c |= slider_f32(
                ui,
                crate::i18n::t("Segni del pennello", "Brush marks"),
                strokes,
                0.0..=1.0,
                0.5,
                pct,
            );
            c |= seed(ui, s);
        }
    }
    c
}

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
                crate::i18n::t("Prima del dither", "Before the dither")
            } else {
                crate::i18n::t("Dopo il dither", "After the dither")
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
                    RichText::new(crate::i18n::t("Nessun effetto", "No effects"))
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
                                    ui.label(RichText::new("⋮⋮").color(theme::TEXT_FAINT));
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
                                    if ui
                                        .small_button("✕")
                                        .on_hover_text(crate::i18n::t("Rimuovi", "Remove"))
                                        .clicked()
                                    {
                                        remove = Some(i);
                                    }
                                    changed |= widgets::toggle(ui, accent, &mut l.enabled)
                                        .on_hover_text(crate::i18n::t(
                                            "Attiva o disattiva",
                                            "Turn on or off",
                                        ))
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
    let add = ui
        .add_enabled_ui(true, |ui| {
            widgets::dashed(ui, crate::i18n::t("+ Aggiungi effetto", "+ Add effect"))
        })
        .inner;
    egui::Popup::menu(&add)
        .width(260.0)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            let qid = ui.make_persistent_id("fx-search");
            let mut q: String = ui.data_mut(|d| d.get_temp(qid)).unwrap_or_default();
            let r = ui.add(
                egui::TextEdit::singleline(&mut q)
                    .hint_text(crate::i18n::t("Cerca un effetto…", "Search effects…"))
                    .desired_width(f32::INFINITY),
            );
            if !r.has_focus() && q.is_empty() {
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
                    for (g, title) in EFFECT_GROUPS.iter().enumerate() {
                        let items: Vec<&Effect> =
                            all.iter().filter(|e| effect_group(e) == g).collect();
                        if items.is_empty() {
                            continue;
                        }
                        widgets::overline(ui, crate::i18n::t(title.0, title.1));
                        for e in items {
                            if ui
                                .add(
                                    egui::Button::new(effect_label(e))
                                        .fill(egui::Color32::TRANSPARENT)
                                        .min_size(egui::vec2(ui.available_width(), 26.0)),
                                )
                                .clicked()
                            {
                                add_one = Some(e.clone());
                            }
                        }
                    }
                    if all.is_empty() {
                        ui.label(
                            RichText::new(crate::i18n::t(
                                "Nessun effetto trovato.",
                                "No effect found.",
                            ))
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
