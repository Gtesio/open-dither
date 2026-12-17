//! Parameter editors of the dither algorithms.

use crate::i18n::t;
use crate::theme;
use crate::widgets::fmt::{deg, num, pct, px};
use crate::widgets::{self, check, row, slider_f32};
use dither_core::dither::DotShape;
use dither_core::Algorithm;
use eframe::egui::{self, RichText, Ui};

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
            row(ui, "Kernel", |ui| {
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
            row(ui, t("Forma", "Shape"), |ui| {
                use dither_core::dither::diffusion::ModShape;
                c |= widgets::segmented(
                    ui,
                    shape,
                    &[
                        (ModShape::Rings, t("Anelli", "Rings")),
                        (ModShape::Lines, t("Linee", "Lines")),
                        (ModShape::Sine, t("Onda", "Wave")),
                    ],
                );
            });
            c |= slider_f32(ui, t("Periodo", "Period"), period, 2.0..=64.0, 12.0, px);
            c |= slider_f32(ui, t("Angolo", "Angle"), angle, 0.0..=180.0, 90.0, deg);
            c |= slider_f32(
                ui,
                t("Intensità modulazione", "Modulation strength"),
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
            row(ui, t("Matrice", "Matrix"), |ui| {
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
            c |= slider_f32(
                ui,
                t("Ampiezza onda", "Wave amplitude"),
                amplitude,
                0.0..=40.0,
                6.0,
                px,
            );
            c |= slider_f32(
                ui,
                t("Lunghezza d'onda", "Wavelength"),
                wavelength,
                4.0..=200.0,
                48.0,
                px,
            );
            c |= slider_f32(ui, t("Fase", "Phase"), phase, 0.0..=1.0, 0.0, pct);
            c |= slider_f32(
                ui,
                t("Ampiezza soglia", "Threshold spread"),
                spread,
                0.0..=255.0,
                128.0,
                |v| format!("{v:.0}"),
            );
            ui.label(
                RichText::new(t(
                    "Anima «Fase» nella timeline per far scorrere le onde.",
                    "Animate «Phase» in the timeline to make the waves move.",
                ))
                .small()
                .color(theme::TEXT_MUTED),
            );
        }
        Algorithm::Threshold => {
            ui.label(
                RichText::new(t(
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
                t("Intensità diffusione", "Diffusion strength"),
                strength,
                0.0..=1.0,
                1.0,
                pct,
            );
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(t("Scansione a serpentina", "Serpentine scan"))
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
                t("Ampiezza soglia", "Threshold spread"),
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
                t("Dimensione cella", "Cell size"),
                cell,
                2.0..=64.0,
                8.0,
                px,
            );
            c |= slider_f32(ui, t("Angolo", "Angle"), angle, 0.0..=90.0, 45.0, deg);
        }
        Algorithm::CmykHalftone { shape, cell, angle } => {
            c |= shape_picker(ui, shape);
            c |= slider_f32(
                ui,
                t("Dimensione cella", "Cell size"),
                cell,
                2.0..=64.0,
                8.0,
                px,
            );
            c |= slider_f32(
                ui,
                t("Rotazione retini", "Screen angles"),
                angle,
                0.0..=90.0,
                0.0,
                deg,
            );
            ui.label(
                RichText::new(t(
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
                t("Distanza linee", "Line spacing"),
                spacing,
                2.0..=48.0,
                6.0,
                px,
            );
            c |= slider_f32(ui, t("Angolo", "Angle"), angle, -90.0..=90.0, 0.0, deg);
            if *mode == dither_core::dither::ModulationMode::Wave {
                c |= slider_f32(
                    ui,
                    t("Ampiezza onda", "Wave amplitude"),
                    amplitude,
                    0.0..=2.0,
                    0.4,
                    num,
                );
                c |= slider_f32(
                    ui,
                    t("Frequenza", "Frequency"),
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
                t("Distanza linee", "Line spacing"),
                spacing,
                2.0..=32.0,
                6.0,
                px,
            );
            c |= slider_f32(ui, t("Angolo", "Angle"), angle, -90.0..=90.0, 30.0, deg);
            c |= slider_f32(
                ui,
                t("Semplificazione", "Simplification"),
                smoothing,
                0.0..=12.0,
                1.5,
                num,
            );
            c |= check(
                ui,
                t(
                    "Carta colorata dalla palette",
                    "Paper coloured from the palette",
                ),
                tint,
            );
            ui.label(
                RichText::new(t(
                    "Consiglio: usa una scala pixel alta e pochi colori per un \
                            effetto da xilografia.",
                    "Tip: use a high pixel scale and few colours for a woodcut \
                            look.",
                ))
                .small()
                .color(theme::TEXT_MUTED),
            );
        }
        Algorithm::Tile { cell, spread, .. } => {
            c |= slider_f32(
                ui,
                t("Dimensione motivo", "Pattern size"),
                cell,
                2.0..=64.0,
                8.0,
                px,
            );
            c |= slider_f32(
                ui,
                t("Ampiezza soglia", "Threshold spread"),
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
                t("Dimensione cella", "Cell size"),
                cell,
                2.0..=64.0,
                8.0,
                px,
            );
            c |= slider_f32(
                ui,
                t("Ampiezza soglia", "Threshold spread"),
                spread,
                0.0..=255.0,
                160.0,
                |v| format!("{v:.0}"),
            );
            c |= slider_f32(
                ui,
                t("Linee glitch", "Glitch lines"),
                lines,
                0.0..=40.0,
                0.0,
                num,
            );
            ui.label(
                RichText::new(t(
                    "Bitmap glitch: celle piccole (3–5 px), linee alte, poca \
                        luminosità e molto contrasto.",
                    "Glitched bitmap: small cells (3–5 px), high lines, low \
                        brightness and lots of contrast.",
                ))
                .small()
                .color(theme::TEXT_MUTED),
            );
        }
        Algorithm::Ostromoukhov { strength } => {
            c |= slider_f32(
                ui,
                t("Intensità diffusione", "Diffusion strength"),
                strength,
                0.0..=1.0,
                1.0,
                pct,
            );
            ui.label(
                RichText::new(t(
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
                t("Intensità diffusione", "Diffusion strength"),
                strength,
                0.0..=1.0,
                1.0,
                pct,
            );
            ui.label(
                RichText::new(t(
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
                t("Modulazione", "Modulation"),
                strength,
                0.0..=10.0,
                3.0,
                num,
            );
            c |= slider_f32(
                ui,
                t("Spinta orizzontale", "Horizontal push"),
                bias,
                0.0..=10.0,
                6.0,
                num,
            );
            c |= slider_f32(
                ui,
                t("Distanza linee", "Line spacing"),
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
    row(ui, t("Forma punto", "Dot shape"), |ui| {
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
}
