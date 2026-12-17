//! Dithering algorithms.
//!
//! Each family lives in its own module. To add an algorithm, add a variant to the
//! family's enum (or a new family to [`Algorithm`]) and handle it in [`Algorithm::apply`].

pub mod diffusion;
pub mod glitch;
pub mod ordered;
pub mod screen;
mod special;
pub mod woodcut;

use crate::color::{ColorMetric, Matcher};
use crate::{Image, Palette};
pub use diffusion::Kernel;
pub use glitch::LineAxis;
pub use ordered::Matrix;
pub use screen::{DotShape, ModulationMode};
pub use woodcut::{WoodcutParams, WoodcutStyle};

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(tag = "type"))]
pub enum Algorithm {
    /// Plain nearest-colour quantisation, no dithering.
    Threshold,
    /// Error diffusion (Floyd–Steinberg and friends).
    ErrorDiffusion {
        kernel: Kernel,
        /// Alternate scan direction on each row, which reduces directional artefacts.
        serpentine: bool,
        /// 0.0 ..= 1.0, fraction of the quantisation error that is spread.
        strength: f32,
    },
    /// Ordered (threshold-matrix) dithering.
    Ordered {
        matrix: Matrix,
        /// How far (in 0..=255 units) the threshold map pushes each pixel.
        spread: f32,
    },
    /// Single-ink halftone screen (darkest palette colour on the lightest).
    Halftone {
        shape: DotShape,
        /// Cell size in pixels.
        cell: f32,
        /// Screen angle in degrees.
        angle: f32,
    },
    /// Four-colour CMYK halftone. Ignores the palette.
    CmykHalftone {
        shape: DotShape,
        cell: f32,
        angle: f32,
    },
    /// Parallel lines modulated by the image (darkest on lightest palette colour).
    Modulation {
        mode: ModulationMode,
        /// Line spacing in pixels.
        spacing: f32,
        angle: f32,
        /// Wave mode: displacement in line spacings at full darkness.
        amplitude: f32,
        /// Wave mode: waves per line spacing.
        frequency: f32,
    },
    /// Hexagonal clustered-dot dither ("beehive"). With `lines` > 0 small cells break
    /// into dotted Bayer lines (the "glitched bitmap" look).
    Beehive {
        cell: f32,
        spread: f32,
        #[cfg_attr(feature = "serde", serde(default))]
        lines: f32,
    },
    /// Error diffusion with a wave-shaped threshold (modulated diffuse, diffusion lines).
    ModulatedDiffusion {
        kernel: Kernel,
        shape: diffusion::ModShape,
        period: f32,
        angle: f32,
        strength: f32,
    },
    /// Ordered dither seen through a wave distortion.
    Wave {
        matrix: Matrix,
        amplitude: f32,
        wavelength: f32,
        phase: f32,
        spread: f32,
    },
    /// A procedural pattern tile used as a threshold map.
    Tile {
        pattern: screen::TilePattern,
        cell: f32,
        spread: f32,
    },
    /// Error diffusion along a Hilbert curve (Riemersma).
    Riemersma { strength: f32 },
    /// Error diffusion with tone-dependent weights (Ostromoukhov).
    Ostromoukhov { strength: f32 },
    /// Atkinson diffusion drawn as broken scan lines.
    AtkinsonLines {
        /// 0..10, how strongly the lines show.
        strength: f32,
        /// 0..10, how much the error leans sideways.
        bias: f32,
        /// Line period in pixels.
        spacing: f32,
    },
    /// Diffusion drawn as lines along `axis`, with round orbs that bend and light them.
    /// Values are 0..100 unless noted.
    OrbDiffuse {
        axis: LineAxis,
        /// Higher = darker, more gaps between lines.
        threshold: f32,
        /// Line width in pixels (1..10).
        line_scale: f32,
        orb_count: u32,
        orb_size: f32,
        orb_intensity: f32,
        /// Variation between orbs.
        orb_random: f32,
        /// Moves the orbs (-100..100, % of the image); animate it to make them float.
        orb_offset: f32,
        /// Move the orbs across the lines instead of along them.
        orb_direction: bool,
        seed: u32,
    },
    /// Contrast-aware diffusion (Li & Mould) drawn as lines along `axis`.
    ContrastAware {
        axis: LineAxis,
        threshold: f32,
        line_scale: f32,
        /// Distance falloff exponent (0.5..4): higher keeps tones, lower sharpens edges.
        falloff: f32,
    },
    /// Atkinson diffusion modulated by JPEG-like block patterns, with displaced blocks.
    ArtifactModulation {
        /// 0..10.
        strength: f32,
        /// Block size in pixels.
        block: f32,
        /// 0..1, share of displaced blocks.
        glitch: f32,
        seed: u32,
    },
    /// Medieval woodcut styles: ink lines and solid blacks carved from the image.
    Woodcut {
        style: WoodcutStyle,
        /// Line spacing in pixels.
        spacing: f32,
        angle: f32,
        /// Blur before carving: higher = bolder, simpler shapes.
        smoothing: f32,
        /// Colour the paper from the palette (hand-coloured print look).
        tint: bool,
    },
}

/// Algorithm families, for grouping in UIs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Basic,
    ErrorDiffusion,
    Ordered,
    Screen,
    Woodcut,
}

impl Family {
    pub const ALL: [Family; 5] = [
        Family::Basic,
        Family::ErrorDiffusion,
        Family::Ordered,
        Family::Screen,
        Family::Woodcut,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Family::Basic => "Basic",
            Family::ErrorDiffusion => "Error diffusion",
            Family::Ordered => "Ordered",
            Family::Screen => "Halftone & pattern",
            Family::Woodcut => "Woodcut",
        }
    }
}

impl Default for Algorithm {
    fn default() -> Self {
        Algorithm::ErrorDiffusion {
            kernel: Kernel::FloydSteinberg,
            serpentine: true,
            strength: 1.0,
        }
    }
}

impl Algorithm {
    /// Human-readable name, for UIs.
    pub fn label(&self) -> String {
        match self {
            Algorithm::Threshold => "Threshold".into(),
            Algorithm::ErrorDiffusion { kernel, .. } => kernel.label().into(),
            Algorithm::Ordered { matrix, .. } => matrix.label().into(),
            Algorithm::Halftone { .. } => "Halftone".into(),
            Algorithm::CmykHalftone { .. } => "CMYK halftone".into(),
            Algorithm::Modulation { .. } => "Modulation lines".into(),
            Algorithm::Beehive { .. } => "Beehive".into(),
            Algorithm::Tile { pattern, .. } => format!("Pattern {pattern:?}"),
            Algorithm::ModulatedDiffusion { kernel, shape, .. } => {
                format!("{} modulated ({shape:?})", kernel.label())
            }
            Algorithm::Wave { .. } => "Wave dither".into(),
            Algorithm::Riemersma { .. } => "Riemersma".into(),
            Algorithm::Ostromoukhov { .. } => "Ostromoukhov".into(),
            Algorithm::AtkinsonLines { .. } => "Atkinson line modulation".into(),
            Algorithm::OrbDiffuse { axis, .. } => format!("Orb diffuse {axis:?}"),
            Algorithm::ContrastAware { axis, .. } => format!("Contrast aware {axis:?}"),
            Algorithm::ArtifactModulation { .. } => "Artifact modulation".into(),
            Algorithm::Woodcut { style, .. } => style.label().into(),
        }
    }

    pub fn family(&self) -> Family {
        match self {
            Algorithm::Threshold => Family::Basic,
            Algorithm::ErrorDiffusion { .. }
            | Algorithm::Riemersma { .. }
            | Algorithm::Ostromoukhov { .. }
            | Algorithm::ModulatedDiffusion { .. }
            | Algorithm::AtkinsonLines { .. }
            | Algorithm::OrbDiffuse { .. }
            | Algorithm::ContrastAware { .. }
            | Algorithm::ArtifactModulation { .. } => Family::ErrorDiffusion,
            Algorithm::Ordered { .. } => Family::Ordered,
            Algorithm::Woodcut { .. } => Family::Woodcut,
            _ => Family::Screen,
        }
    }

    /// False for algorithms that produce their own colours (CMYK halftone).
    pub fn uses_palette(&self) -> bool {
        !matches!(self, Algorithm::CmykHalftone { .. })
    }

    /// One default-configured instance of every algorithm, for pickers.
    pub fn all() -> Vec<Algorithm> {
        let mut v = vec![Algorithm::Threshold];
        v.extend(Kernel::ALL.iter().map(|&kernel| Algorithm::ErrorDiffusion {
            kernel,
            serpentine: true,
            strength: 1.0,
        }));
        v.extend(Matrix::ALL.iter().map(|&matrix| Algorithm::Ordered {
            matrix,
            spread: 128.0,
        }));
        v.extend([
            Algorithm::Halftone {
                shape: DotShape::Round,
                cell: 8.0,
                angle: 45.0,
            },
            Algorithm::CmykHalftone {
                shape: DotShape::Round,
                cell: 8.0,
                angle: 0.0,
            },
            Algorithm::Modulation {
                mode: ModulationMode::Thickness,
                spacing: 6.0,
                angle: 0.0,
                amplitude: 0.4,
                frequency: 0.5,
            },
            Algorithm::Beehive {
                cell: 8.0,
                spread: 160.0,
                lines: 0.0,
            },
            Algorithm::ModulatedDiffusion {
                kernel: Kernel::FloydSteinberg,
                shape: diffusion::ModShape::Sine,
                period: 12.0,
                angle: 90.0,
                strength: 3.0,
            },
            Algorithm::Wave {
                matrix: Matrix::Bayer8,
                amplitude: 6.0,
                wavelength: 48.0,
                phase: 0.0,
                spread: 128.0,
            },
            Algorithm::Tile {
                pattern: screen::TilePattern::Bricks,
                cell: 8.0,
                spread: 160.0,
            },
            Algorithm::Riemersma { strength: 1.0 },
            Algorithm::Ostromoukhov { strength: 1.0 },
            Algorithm::AtkinsonLines {
                strength: 3.0,
                bias: 6.0,
                spacing: 4.0,
            },
        ]);
        for axis in [LineAxis::X, LineAxis::Y] {
            v.push(Algorithm::orb_diffuse(axis));
            v.push(Algorithm::contrast_aware(axis));
        }
        v.push(Algorithm::artifact_modulation());
        v.extend(WoodcutStyle::ALL.iter().map(|&style| Algorithm::Woodcut {
            style,
            spacing: 6.0,
            angle: 30.0,
            smoothing: 1.5,
            tint: false,
        }));
        v
    }

    pub fn orb_diffuse(axis: LineAxis) -> Algorithm {
        Algorithm::OrbDiffuse {
            axis,
            threshold: 50.0,
            line_scale: 1.0,
            orb_count: 8,
            orb_size: 20.0,
            orb_intensity: 60.0,
            orb_random: 0.0,
            orb_offset: 0.0,
            orb_direction: false,
            seed: 1,
        }
    }

    pub fn contrast_aware(axis: LineAxis) -> Algorithm {
        Algorithm::ContrastAware {
            axis,
            threshold: 50.0,
            line_scale: 1.0,
            falloff: 2.6,
        }
    }

    pub fn artifact_modulation() -> Algorithm {
        Algorithm::ArtifactModulation {
            strength: 4.0,
            block: 8.0,
            glitch: 0.05,
            seed: 1,
        }
    }

    pub fn apply(&self, input: &Image, palette: &Palette, metric: ColorMetric) -> Image {
        if palette.colors.is_empty() {
            return input.clone();
        }
        let matcher = Matcher::new(&palette.colors, metric);
        let m = &matcher;
        match *self {
            Algorithm::Threshold => ordered::threshold(input, palette, m),
            Algorithm::ErrorDiffusion {
                kernel,
                serpentine,
                strength,
            } => diffusion::apply(input, palette, m, kernel, serpentine, strength),
            Algorithm::Ordered { matrix, spread } => {
                ordered::apply(input, palette, m, matrix, spread)
            }
            Algorithm::Halftone { shape, cell, angle } => {
                screen::halftone(input, palette, shape, cell, angle)
            }
            Algorithm::CmykHalftone { shape, cell, angle } => {
                screen::cmyk_halftone(input, shape, cell, angle)
            }
            Algorithm::Modulation {
                mode,
                spacing,
                angle,
                amplitude,
                frequency,
            } => screen::modulation(input, palette, mode, spacing, angle, amplitude, frequency),
            Algorithm::Beehive {
                cell,
                spread,
                lines,
            } => screen::beehive(input, palette, m, cell, spread, lines),
            Algorithm::Tile {
                pattern,
                cell,
                spread,
            } => screen::tile(input, palette, m, pattern, cell, spread),
            Algorithm::ModulatedDiffusion {
                kernel,
                shape,
                period,
                angle,
                strength,
            } => diffusion::modulated(input, palette, m, kernel, shape, period, angle, strength),
            Algorithm::Wave {
                matrix,
                amplitude,
                wavelength,
                phase,
                spread,
            } => ordered::wave(
                input, palette, m, matrix, amplitude, wavelength, phase, spread,
            ),
            Algorithm::Riemersma { strength } => special::riemersma(input, palette, m, strength),
            Algorithm::Ostromoukhov { strength } => {
                special::ostromoukhov(input, palette, m, strength)
            }
            Algorithm::AtkinsonLines {
                strength,
                bias,
                spacing,
            } => special::atkinson_lines(input, palette, m, strength, bias, spacing),
            Algorithm::OrbDiffuse {
                axis,
                threshold,
                line_scale,
                orb_count,
                orb_size,
                orb_intensity,
                orb_random,
                orb_offset,
                orb_direction,
                seed,
            } => glitch::orb_diffuse(
                input,
                palette,
                m,
                &glitch::OrbParams {
                    axis,
                    threshold,
                    line_scale,
                    orb_count,
                    orb_size,
                    orb_intensity,
                    orb_random,
                    orb_offset,
                    orb_direction,
                    seed,
                },
            ),
            Algorithm::ContrastAware {
                axis,
                threshold,
                line_scale,
                falloff,
            } => glitch::contrast_aware(input, palette, m, axis, threshold, line_scale, falloff),
            Algorithm::ArtifactModulation {
                strength,
                block,
                glitch: g,
                seed,
            } => glitch::artifact_modulation(input, palette, m, strength, block, g, seed),
            Algorithm::Woodcut {
                style,
                spacing,
                angle,
                smoothing,
                tint,
            } => woodcut::apply(
                input,
                palette,
                m,
                WoodcutParams {
                    style,
                    spacing,
                    angle,
                    smoothing,
                    tint,
                },
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rgb;

    fn gradient(w: u32, h: u32) -> Image {
        let mut img = Image::new(w, h, [0, 0, 0, 255]);
        for y in 0..h {
            for x in 0..w {
                let v = (x * 255 / (w - 1)) as u8;
                img.set(x, y, [v, v, v, 255]);
            }
        }
        img
    }

    #[test]
    fn every_algorithm_outputs_only_palette_colours() {
        let img = gradient(64, 16);
        let pal = Palette::new(
            "t",
            vec![Rgb(0, 0, 0), Rgb(128, 64, 32), Rgb(255, 255, 255)],
        );
        for alg in Algorithm::all().into_iter().filter(|a| a.uses_palette()) {
            for metric in ColorMetric::ALL {
                let out = alg.apply(&img, &pal, metric);
                assert_eq!((out.width(), out.height()), (64, 16));
                for p in out.pixels() {
                    assert!(
                        pal.colors.contains(&Rgb(p[0], p[1], p[2])),
                        "{} produced {p:?}",
                        alg.label()
                    );
                    assert_eq!(p[3], 255, "alpha must be preserved");
                }
            }
        }
    }

    /// Colours the palette can't reach must not leak error into other regions.
    #[test]
    fn unreachable_colours_do_not_smear() {
        let mut img = Image::new(64, 64, [128, 128, 128, 255]);
        for y in 0..32 {
            for x in 0..64 {
                img.set(x, y, [0, 0, 255, 255]);
            }
        }
        let pal = Palette::new(
            "no blue",
            vec![Rgb(0, 0, 0), Rgb(255, 255, 255), Rgb(255, 0, 0)],
        );
        for kernel in Kernel::ALL {
            let alg = Algorithm::ErrorDiffusion {
                kernel,
                serpentine: true,
                strength: 1.0,
            };
            let out = alg.apply(&img, &pal, ColorMetric::Redmean);
            // Look at the grey half, a few rows away from the boundary.
            let grey: Vec<_> = out.pixels()[40 * 64..].to_vec();
            let red = grey.iter().filter(|p| p[0] == 255 && p[1] == 0).count();
            let white = grey.iter().filter(|p| p[1] == 255).count() as f32 / grey.len() as f32;
            assert!(
                red < grey.len() / 20,
                "{}: {red} red pixels in grey area",
                kernel.label()
            );
            assert!(
                (0.35..0.65).contains(&white),
                "{}: white ratio {white}",
                kernel.label()
            );
        }
    }

    #[test]
    fn dithering_preserves_average_brightness() {
        // A flat 50% grey in black & white should come out roughly half white.
        // (Screens have their own coverage tests in `screen`.)
        let img = Image::new(64, 64, [128, 128, 128, 255]);
        let pal = Palette::black_white();
        for alg in Algorithm::all()
            .into_iter()
            .filter(|a| matches!(a.family(), Family::ErrorDiffusion | Family::Ordered))
        {
            let out = alg.apply(&img, &pal, ColorMetric::Redmean);
            let white = out.pixels().iter().filter(|p| p[0] == 255).count() as f32;
            let ratio = white / (64.0 * 64.0);
            assert!(
                (0.4..0.6).contains(&ratio),
                "{}: white ratio {ratio}",
                alg.label()
            );
        }
    }
}
