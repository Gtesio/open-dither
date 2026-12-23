//! Palette files: import into the library, export, extraction from the image.

use crate::i18n::t;
use crate::media::{EXPORT_PALETTE, IMPORT_PALETTES};
use crate::App;
use dither_core::io::{self, has_ext};
use dither_core::Palette;
use std::path::PathBuf;

/// Where index `i` ends up after moving `from` to `to`.
fn moved_index(i: usize, from: usize, to: usize) -> usize {
    if i == from {
        to
    } else if from < to && i > from && i <= to {
        i - 1
    } else if from > to && i >= to && i < from {
        i + 1
    } else {
        i
    }
}

impl App {
    /// Add `p` to the user library and report it in the status bar.
    pub fn save_to_library(&mut self, p: Palette) {
        let name = p.name.clone();
        self.status = match self.library.add(p) {
            Ok(()) => crate::trf!(
                "«{}» salvata nella libreria",
                "«{}» saved to the library",
                name
            ),
            Err(e) => crate::trf!("Salvataggio non riuscito: {e}", "Save failed: {e}"),
        };
    }

    pub fn import_palettes(&mut self) {
        crate::files::Dialog::new()
            .filter("Palette", PALETTE_IMPORT_EXTS)
            .open_many(IMPORT_PALETTES);
    }

    pub fn import_palette_files(&mut self, paths: Vec<PathBuf>) {
        let (mut ok, mut failed) = (0, Vec::new());
        let mut last = None;
        for path in &paths {
            let parsed = read_palette(path);
            match parsed.and_then(|p| self.library.add(p.clone()).map(|()| p)) {
                Ok(p) => {
                    ok += 1;
                    last = Some(p);
                }
                Err(e) => failed.push(format!("{}: {e}", path.display())),
            }
        }
        if let Some(p) = last {
            self.settings.palette = p;
            self.settings.remap = Default::default();
            self.highlight = None;
            self.request();
        }
        self.status = if failed.is_empty() {
            crate::trf!(
                "{ok} palette importate nella libreria",
                "{ok} palettes imported into the library"
            )
        } else {
            crate::trf!(
                "Importate {ok}, non riuscite {}: {}",
                "Imported {ok}, failed {}: {}",
                failed.len(),
                failed.join("; ")
            )
        };
    }

    pub fn export_palette(&mut self) {
        palette_save_dialog(&self.settings.palette.name, EXPORT_PALETTE);
    }

    pub fn write_current_palette(&mut self, path: PathBuf) {
        let p = &self.settings.palette;
        self.status = match write_palette(p, &path) {
            Ok(()) => crate::trf!(
                "Palette salvata in {}",
                "Palette saved to {}",
                path.display()
            ),
            Err(e) => crate::trf!(
                "Impossibile salvare la palette: {e}",
                "Can't save the palette: {e}"
            ),
        };
    }

    /// Move palette colour `from` to position `to`; remap entries and selection follow.
    pub fn move_swatch(&mut self, from: usize, to: usize) {
        let n = self.settings.palette.colors.len();
        if from >= n || to >= n || from == to {
            return;
        }
        fn mv<T>(v: &mut Vec<T>, from: usize, to: usize) {
            if from < v.len() && to < v.len() {
                let x = v.remove(from);
                v.insert(to, x);
            }
        }
        let pal = &mut self.settings.palette;
        mv(&mut pal.colors, from, to);
        if let Some(s) = pal.shares.as_mut() {
            mv(s, from, to);
        }
        let remap = &mut self.settings.remap;
        remap.entries.resize(n, None);
        mv(&mut remap.entries, from, to);
        remap.opacity.resize(n, 1.0);
        mv(&mut remap.opacity, from, to);
        // Drop the padding again.
        remap.set_opacity(n - 1, remap.opacity(n - 1));
        let follow = |i: usize| moved_index(i, from, to);
        self.selected_swatch = moved_index(self.selected_swatch, from, to);
        self.highlight = self.highlight.map(follow);
    }

    pub fn extract_palette(&mut self) {
        if let Some(src) = &self.source {
            let p = Palette::extract(&src.full, self.extract_count);
            self.status = crate::trf!(
                "Estratti {} colori dall'immagine",
                "Extracted {} colours from the image",
                p.colors.len()
            );
            self.settings.palette = p;
            self.request();
        }
    }
}

/// Extensions offered when importing palettes.
pub const PALETTE_IMPORT_EXTS: &[&str] = &["json", "gpl", "ase", "pal", "hex", "txt", "png"];

/// Read a palette file in any supported format (a PNG is read as a swatch image).
pub fn read_palette(path: &std::path::Path) -> Result<Palette, String> {
    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| t("Importata", "Imported").into());
    let found = if has_ext(path, &["png"]) {
        let img = io::load(path).map_err(|e| e.to_string())?;
        dither_core::palette_edit::from_swatch_image(&name, &img)
    } else {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        dither_core::palette_edit::parse_bytes(&name, &bytes)
    };
    found.ok_or_else(|| t("nessun colore trovato", "no colours found").to_string())
}

/// Save dialog listing every palette format we write.
pub fn palette_save_dialog(name: &str, key: impl std::hash::Hash) {
    use dither_core::palette_edit::PaletteFormat as F;
    let mut d = crate::files::Dialog::new();
    for (label, f) in [
        (t("Palette JSON", "JSON palette"), F::Json),
        ("GIMP / Inkscape / Krita (.gpl)", F::Gpl),
        ("Adobe Swatch Exchange (.ase)", F::Ase),
        (t("Lista hex (Lospec)", "Hex list (Lospec)"), F::Hex),
        ("JASC / PaintShop / Aseprite (.pal)", F::Jasc),
        ("Paint.NET (.txt)", F::PaintNet),
    ] {
        d = d.filter(label, &[f.ext()]);
    }
    d.file_name(format!("{name}.json")).save(key);
}

/// Write `p` in the format given by the file extension (JSON when unknown).
pub fn write_palette(p: &Palette, path: &std::path::Path) -> std::io::Result<()> {
    use dither_core::palette_edit::{encode, PaletteFormat};
    let f = path
        .extension()
        .and_then(|e| PaletteFormat::from_ext(&e.to_string_lossy()))
        .unwrap_or(PaletteFormat::Json);
    std::fs::write(path, encode(p, f))
}

#[cfg(test)]
mod tests {
    use super::moved_index;

    #[test]
    fn indices_follow_a_move() {
        let mut v = vec![0, 1, 2, 3];
        let x = v.remove(1);
        v.insert(3, x);
        let after: Vec<usize> = (0..4).map(|i| moved_index(i, 1, 3)).collect();
        assert_eq!(after, vec![0, 3, 1, 2]);
        assert_eq!(v, vec![0, 2, 3, 1]);
    }
}
