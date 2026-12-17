//! The algorithm picker's catalogue: families and entries with Italian labels. Each
//! entry is a ready-to-use `Algorithm`; picking keeps the user's parameters where the
//! family has the same ones (e.g. strength, cell size).

use crate::i18n::t;
use dither_core::dither::diffusion::ModShape;
use dither_core::dither::screen::TilePattern;
use dither_core::dither::{DotShape, Kernel, LineAxis, Matrix, ModulationMode, WoodcutStyle};
use dither_core::Algorithm;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fam {
    Diffusion,
    Ordered,
    Pattern,
    Halftone,
    Lines,
    Woodcut,
    Glitch,
    Special,
}

impl Fam {
    pub const ALL: [Fam; 8] = [
        Fam::Diffusion,
        Fam::Ordered,
        Fam::Pattern,
        Fam::Halftone,
        Fam::Lines,
        Fam::Woodcut,
        Fam::Glitch,
        Fam::Special,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Fam::Diffusion => t("Diffusione", "Diffusion"),
            Fam::Ordered => t("Ordinato", "Ordered"),
            Fam::Pattern => "Pattern",
            Fam::Halftone => "Halftone",
            Fam::Lines => t("Linee", "Lines"),
            Fam::Woodcut => t("Incisione", "Woodcut"),
            Fam::Glitch => "Glitch",
            Fam::Special => t("Speciali", "Special"),
        }
    }
}

pub struct Entry {
    pub fam: Fam,
    pub label: &'static str,
    pub algorithm: Algorithm,
}

pub fn kernel_label(k: Kernel) -> &'static str {
    match k {
        Kernel::TwoRowSierra => t("Sierra a due righe", "Two-row Sierra"),
        other => other.label(),
    }
}

pub fn matrix_label(m: Matrix) -> &'static str {
    match m {
        Matrix::ClusterDot4 => "Cluster dot 4",
        Matrix::ClusterDot8 => "Cluster dot 8",
        Matrix::InterleavedGradient => t("Gradiente interlacciato", "Interleaved gradient"),
        Matrix::WhiteNoise => t("Rumore bianco", "White noise"),
        other => other.label(),
    }
}

fn shape_label(s: DotShape, cmyk: bool) -> &'static str {
    match (cmyk, s) {
        (true, _) => "CMYK",
        (_, DotShape::Round) => t("Punti tondi", "Round dots"),
        (_, DotShape::Square) => t("Punti quadrati", "Square dots"),
        (_, DotShape::Diamond) => t("Rombi", "Diamonds"),
        (_, DotShape::Line) => t("Linee", "Lines"),
    }
}

pub fn woodcut_label(s: WoodcutStyle) -> &'static str {
    match s {
        WoodcutStyle::Block => t("Blocco", "Block"),
        WoodcutStyle::Contour => t("Curve di livello", "Contour lines"),
        WoodcutStyle::Crosshatch => t("Tratteggio incrociato", "Crosshatch"),
        WoodcutStyle::Outline => t("Contorni", "Outline"),
        WoodcutStyle::Parallel => t("Linee parallele", "Parallel lines"),
    }
}

/// The default woodcut algorithm (used by the rail's "Incisione" tool).
pub fn woodcut(style: WoodcutStyle) -> Algorithm {
    Algorithm::Woodcut {
        style,
        spacing: 6.0,
        angle: 30.0,
        smoothing: 1.5,
        tint: false,
    }
}

pub fn entries() -> Vec<Entry> {
    let mut v = Vec::new();
    for k in Kernel::ALL {
        v.push(Entry {
            fam: Fam::Diffusion,
            label: kernel_label(k),
            algorithm: Algorithm::ErrorDiffusion {
                kernel: k,
                serpentine: true,
                strength: 1.0,
            },
        });
    }
    for m in Matrix::ALL {
        v.push(Entry {
            fam: Fam::Ordered,
            label: matrix_label(m),
            algorithm: Algorithm::Ordered {
                matrix: m,
                spread: 128.0,
            },
        });
    }
    v.push(Entry {
        fam: Fam::Diffusion,
        label: t("Riemersma (curva di Hilbert)", "Riemersma (Hilbert curve)"),
        algorithm: Algorithm::Riemersma { strength: 1.0 },
    });
    v.push(Entry {
        fam: Fam::Diffusion,
        label: t(
            "Ostromoukhov (coefficienti variabili)",
            "Ostromoukhov (variable coefficients)",
        ),
        algorithm: Algorithm::Ostromoukhov { strength: 1.0 },
    });
    let md = |kernel, shape, period, angle, strength| Algorithm::ModulatedDiffusion {
        kernel,
        shape,
        period,
        angle,
        strength,
    };
    let fs = Kernel::FloydSteinberg;
    for (label, a) in [
        (
            t("Diffusione modulata X", "Modulated diffusion X"),
            md(fs, ModShape::Sine, 16.0, 0.0, 5.0),
        ),
        (
            t("Diffusione modulata Y", "Modulated diffusion Y"),
            md(fs, ModShape::Sine, 16.0, 90.0, 5.0),
        ),
        (
            t(
                "Diffusione modulata ad anelli",
                "Modulated diffusion, rings",
            ),
            md(fs, ModShape::Rings, 16.0, 0.0, 5.0),
        ),
    ] {
        v.push(Entry {
            fam: Fam::Diffusion,
            label,
            algorithm: a,
        });
    }
    for (label, k) in [
        (t("Stucki a linee", "Stucki lines"), Kernel::Stucki),
        (t("Floyd–Steinberg a linee", "Floyd–Steinberg lines"), fs),
        (
            t("Jarvis a linee", "Jarvis lines"),
            Kernel::JarvisJudiceNinke,
        ),
    ] {
        v.push(Entry {
            fam: Fam::Lines,
            label,
            algorithm: md(k, ModShape::Lines, 5.0, 90.0, 4.0),
        });
    }
    v.push(Entry {
        fam: Fam::Special,
        label: t("Onde (wave dither)", "Waves (wave dither)"),
        algorithm: Algorithm::Wave {
            matrix: Matrix::Bayer8,
            amplitude: 8.0,
            wavelength: 48.0,
            phase: 0.0,
            spread: 200.0,
        },
    });
    v.push(Entry {
        fam: Fam::Lines,
        label: t("Atkinson a linee", "Atkinson lines"),
        algorithm: Algorithm::AtkinsonLines {
            strength: 3.0,
            bias: 6.0,
            spacing: 4.0,
        },
    });
    v.push(Entry {
        fam: Fam::Pattern,
        label: t("Alveare", "Beehive"),
        algorithm: Algorithm::Beehive {
            cell: 8.0,
            spread: 160.0,
            lines: 0.0,
        },
    });
    v.push(Entry {
        fam: Fam::Pattern,
        label: "Bitmap glitch",
        algorithm: Algorithm::Beehive {
            cell: 4.0,
            spread: 160.0,
            lines: 13.0,
        },
    });
    for p in TilePattern::ALL {
        v.push(Entry {
            fam: Fam::Pattern,
            label: tile_label(p),
            algorithm: Algorithm::Tile {
                pattern: p,
                cell: 8.0,
                spread: 160.0,
            },
        });
    }
    for s in DotShape::ALL {
        v.push(Entry {
            fam: Fam::Halftone,
            label: shape_label(s, false),
            algorithm: Algorithm::Halftone {
                shape: s,
                cell: 8.0,
                angle: 45.0,
            },
        });
    }
    v.push(Entry {
        fam: Fam::Halftone,
        label: "CMYK",
        algorithm: Algorithm::CmykHalftone {
            shape: DotShape::Round,
            cell: 8.0,
            angle: 0.0,
        },
    });
    for (mode, label) in [
        (
            ModulationMode::Thickness,
            t("Modulazione spessore", "Thickness modulation"),
        ),
        (
            ModulationMode::Wave,
            t("Modulazione onda", "Wave modulation"),
        ),
    ] {
        v.push(Entry {
            fam: Fam::Lines,
            label,
            algorithm: Algorithm::Modulation {
                mode,
                spacing: 6.0,
                angle: 0.0,
                amplitude: 0.4,
                frequency: 0.5,
            },
        });
    }
    for s in WoodcutStyle::ALL {
        v.push(Entry {
            fam: Fam::Woodcut,
            label: woodcut_label(s),
            algorithm: woodcut(s),
        });
    }
    for axis in [LineAxis::X, LineAxis::Y] {
        v.push(Entry {
            fam: Fam::Special,
            label: orb_label(axis),
            algorithm: Algorithm::orb_diffuse(axis),
        });
        v.push(Entry {
            fam: Fam::Glitch,
            label: contrast_label(axis),
            algorithm: Algorithm::contrast_aware(axis),
        });
    }
    v.push(Entry {
        fam: Fam::Glitch,
        label: artifact_label(),
        algorithm: Algorithm::artifact_modulation(),
    });
    v.push(Entry {
        fam: Fam::Special,
        label: t("Soglia", "Threshold"),
        algorithm: Algorithm::Threshold,
    });
    v
}

fn orb_label(axis: LineAxis) -> &'static str {
    match axis {
        LineAxis::X => t("Diffusione a orbi X", "Orb diffuse X"),
        LineAxis::Y => t("Diffusione a orbi Y", "Orb diffuse Y"),
    }
}

fn contrast_label(axis: LineAxis) -> &'static str {
    match axis {
        LineAxis::X => t("Sensibile al contrasto X", "Contrast aware X"),
        LineAxis::Y => t("Sensibile al contrasto Y", "Contrast aware Y"),
    }
}

fn artifact_label() -> &'static str {
    t("Modulazione ad artefatti", "Artifact modulation")
}

/// Which catalogue entry the current algorithm corresponds to (ignoring parameters).
pub fn identify(a: &Algorithm) -> (Fam, &'static str) {
    match a {
        Algorithm::ErrorDiffusion { kernel, .. } => (Fam::Diffusion, kernel_label(*kernel)),
        Algorithm::Ordered { matrix, .. } => (Fam::Ordered, matrix_label(*matrix)),
        Algorithm::Beehive { lines, .. } if *lines > 0.0 => (Fam::Pattern, "Bitmap glitch"),
        Algorithm::Beehive { .. } => (Fam::Pattern, t("Alveare", "Beehive")),
        Algorithm::Tile { pattern, .. } => (Fam::Pattern, tile_label(*pattern)),
        Algorithm::Riemersma { .. } => (
            Fam::Diffusion,
            t("Riemersma (curva di Hilbert)", "Riemersma (Hilbert curve)"),
        ),
        Algorithm::Ostromoukhov { .. } => (
            Fam::Diffusion,
            t(
                "Ostromoukhov (coefficienti variabili)",
                "Ostromoukhov (variable coefficients)",
            ),
        ),
        Algorithm::AtkinsonLines { .. } => (Fam::Lines, t("Atkinson a linee", "Atkinson lines")),
        Algorithm::ModulatedDiffusion { kernel, shape, .. } if *shape == ModShape::Lines => (
            Fam::Lines,
            match kernel {
                Kernel::Stucki => t("Stucki a linee", "Stucki lines"),
                Kernel::JarvisJudiceNinke => t("Jarvis a linee", "Jarvis lines"),
                _ => t("Floyd–Steinberg a linee", "Floyd–Steinberg lines"),
            },
        ),
        Algorithm::ModulatedDiffusion {
            shape: ModShape::Rings,
            ..
        } => (
            Fam::Diffusion,
            t(
                "Diffusione modulata ad anelli",
                "Modulated diffusion, rings",
            ),
        ),
        Algorithm::ModulatedDiffusion { angle, .. } => (
            Fam::Diffusion,
            if (angle.rem_euclid(180.0) - 90.0).abs() < 45.0 {
                t("Diffusione modulata Y", "Modulated diffusion Y")
            } else {
                t("Diffusione modulata X", "Modulated diffusion X")
            },
        ),
        Algorithm::Wave { .. } => (Fam::Special, t("Onde (wave dither)", "Waves (wave dither)")),
        Algorithm::Halftone { shape, .. } => (Fam::Halftone, shape_label(*shape, false)),
        Algorithm::CmykHalftone { .. } => (Fam::Halftone, "CMYK"),
        Algorithm::Modulation {
            mode: ModulationMode::Thickness,
            ..
        } => (
            Fam::Lines,
            t("Modulazione spessore", "Thickness modulation"),
        ),
        Algorithm::Modulation { .. } => (Fam::Lines, t("Modulazione onda", "Wave modulation")),
        Algorithm::Threshold => (Fam::Special, t("Soglia", "Threshold")),
        Algorithm::Woodcut { style, .. } => (Fam::Woodcut, woodcut_label(*style)),
        Algorithm::OrbDiffuse { axis, .. } => (Fam::Special, orb_label(*axis)),
        Algorithm::ContrastAware { axis, .. } => (Fam::Glitch, contrast_label(*axis)),
        Algorithm::ArtifactModulation { .. } => (Fam::Glitch, artifact_label()),
    }
}

/// Switch to `target`, carrying over parameters the two share.
pub fn tile_label(p: TilePattern) -> &'static str {
    match p {
        TilePattern::Bricks => t("Mattoni", "Bricks"),
        TilePattern::Diamonds => t("Rombi", "Diamonds"),
        TilePattern::Crosses => t("Croci", "Crosses"),
        TilePattern::Waves => t("Onde", "Waves"),
        TilePattern::Checker => t("Scacchiera", "Checker"),
        TilePattern::Rings => t("Anelli", "Rings"),
        TilePattern::Scales => t("Squame", "Scales"),
        TilePattern::Weave => t("Intreccio", "Weave"),
    }
}

pub fn switch(current: &Algorithm, target: &Algorithm) -> Algorithm {
    use Algorithm as A;
    match (current, target) {
        (
            A::Tile { cell, spread, .. } | A::Beehive { cell, spread, .. },
            A::Tile { pattern, .. },
        ) => A::Tile {
            pattern: *pattern,
            cell: *cell,
            spread: *spread,
        },
        (
            A::ErrorDiffusion {
                serpentine,
                strength,
                ..
            },
            A::ErrorDiffusion { kernel, .. },
        ) => A::ErrorDiffusion {
            kernel: *kernel,
            serpentine: *serpentine,
            strength: *strength,
        },
        (A::Ordered { spread, .. }, A::Ordered { matrix, .. }) => A::Ordered {
            matrix: *matrix,
            spread: *spread,
        },
        (
            A::Halftone { cell, angle, .. } | A::CmykHalftone { cell, angle, .. },
            A::Halftone { shape, .. },
        ) => A::Halftone {
            shape: *shape,
            cell: *cell,
            angle: *angle,
        },
        (A::Halftone { shape, cell, angle }, A::CmykHalftone { .. }) => A::CmykHalftone {
            shape: *shape,
            cell: *cell,
            angle: *angle,
        },
        (
            A::Modulation {
                spacing,
                angle,
                amplitude,
                frequency,
                ..
            },
            A::Modulation { mode, .. },
        ) => A::Modulation {
            mode: *mode,
            spacing: *spacing,
            angle: *angle,
            amplitude: *amplitude,
            frequency: *frequency,
        },
        (
            A::Woodcut {
                spacing,
                angle,
                smoothing,
                tint,
                ..
            },
            A::Woodcut { style, .. },
        ) => A::Woodcut {
            style: *style,
            spacing: *spacing,
            angle: *angle,
            smoothing: *smoothing,
            tint: *tint,
        },
        (A::OrbDiffuse { .. }, A::OrbDiffuse { axis, .. }) => {
            let mut a = current.clone();
            if let A::OrbDiffuse { axis: ax, .. } = &mut a {
                *ax = *axis;
            }
            a
        }
        (A::ContrastAware { .. }, A::ContrastAware { axis, .. }) => {
            let mut a = current.clone();
            if let A::ContrastAware { axis: ax, .. } = &mut a {
                *ax = *axis;
            }
            a
        }
        _ => target.clone(),
    }
}

pub fn blend_label(m: dither_core::effects::BlendMode) -> &'static str {
    use dither_core::effects::BlendMode;
    match m {
        BlendMode::Normal => t("Normale", "Normal"),
        BlendMode::Multiply => t("Moltiplica", "Multiply"),
        BlendMode::Screen => t("Scherma", "Screen"),
        BlendMode::Overlay => t("Sovrapponi", "Overlay"),
        BlendMode::SoftLight => t("Luce soffusa", "Soft light"),
        BlendMode::Add => t("Aggiungi", "Add"),
        BlendMode::Color => t("Colore", "Colour"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_entry_identifies_as_itself_and_core_is_fully_covered() {
        let e = entries();
        for entry in &e {
            assert_eq!(identify(&entry.algorithm), (entry.fam, entry.label));
        }
        // Every core algorithm variant is reachable from the picker.
        for a in Algorithm::all() {
            let (fam, label) = identify(&a);
            assert!(
                e.iter().any(|x| x.fam == fam && x.label == label),
                "{label} missing"
            );
        }
    }
}
