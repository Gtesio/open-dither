//! Export formats that don't need an imaging crate.

use crate::{Image, Rgb};
use std::collections::BTreeMap;
use std::fmt::Write;

/// Which colours go into an SVG.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SvgColors {
    /// One filled path per colour: a full-colour vector version of the image.
    All,
    /// Only pixels of this colour (e.g. the darkest "ink"), for print, plotters,
    /// laser cutting or embroidery. Everything else is left empty.
    Only(Rgb),
}

/// `input` processed with `settings`, as SVG with one square per dither cell.
pub fn svg_of(input: &Image, settings: &crate::Settings, colors: SvgColors) -> String {
    svg(
        &crate::process_cells(input, settings),
        crate::effective_scale(settings) as f32,
        colors,
    )
}

/// Vectorise a dithered image. `cells` should have one pixel per dither cell (see
/// [`crate::process_cells`]); `cell_size` is the side of each square in SVG units.
/// Horizontal runs of the same colour are merged, so the output stays compact.
/// Fully transparent pixels are skipped.
pub fn svg(cells: &Image, cell_size: f32, colors: SvgColors) -> String {
    let (w, h) = (cells.width(), cells.height());
    let mut paths: BTreeMap<[u8; 4], String> = BTreeMap::new();
    for y in 0..h {
        let mut x = 0;
        while x < w {
            let p = cells.get(x, y);
            let mut end = x + 1;
            while end < w && cells.get(end, y) == p {
                end += 1;
            }
            let wanted = p[3] > 0
                && match colors {
                    SvgColors::All => true,
                    SvgColors::Only(c) => [p[0], p[1], p[2]] == [c.0, c.1, c.2],
                };
            if wanted {
                let d = paths.entry(p).or_default();
                let _ = write!(d, "M{x} {y}h{}v1h-{}z", end - x, end - x);
            }
            x = end;
        }
    }
    let mut out = String::new();
    let _ = writeln!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="0 0 {w} {h}" shape-rendering="crispEdges">"#,
        w as f32 * cell_size,
        h as f32 * cell_size,
    );
    for (c, d) in paths {
        let opacity = if c[3] < 255 {
            format!(r#" fill-opacity="{:.3}""#, c[3] as f32 / 255.0)
        } else {
            String::new()
        };
        let _ = writeln!(
            out,
            r#"<path fill="{}"{opacity} d="{d}"/>"#,
            Rgb(c[0], c[1], c[2]).to_hex()
        );
    }
    out.push_str("</svg>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_runs_and_filters_colours() {
        let mut img = Image::new(4, 2, [255, 255, 255, 255]);
        img.set(0, 0, [0, 0, 0, 255]);
        img.set(1, 0, [0, 0, 0, 255]);
        img.set(3, 1, [0, 0, 0, 255]);
        let all = svg(&img, 2.0, SvgColors::All);
        assert!(all.contains(r#"width="8" height="4""#));
        assert!(
            all.contains(r##"<path fill="#000000" d="M0 0h2v1h-2zM3 1h1v1h-1z"/>"##),
            "{all}"
        );
        assert!(all.contains("#ffffff"));
        let ink = svg(&img, 1.0, SvgColors::Only(Rgb(0, 0, 0)));
        assert!(!ink.contains("#ffffff"));
    }
}
