//! Palette files: import into the library, export, extraction from the image.

use crate::i18n::t;
use crate::App;
use dither_core::io::{self, has_ext};
use dither_core::Palette;
use std::path::PathBuf;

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
        let Some(paths) = rfd::FileDialog::new()
            .add_filter("Palette", PALETTE_IMPORT_EXTS)
            .pick_files()
        else {
            return;
        };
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
        let p = &self.settings.palette;
        let Some(path) = palette_save_dialog(&p.name) else {
            return;
        };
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
pub fn palette_save_dialog(name: &str) -> Option<PathBuf> {
    use dither_core::palette_edit::PaletteFormat as F;
    let mut d = rfd::FileDialog::new();
    for (label, f) in [
        (t("Palette JSON", "JSON palette"), F::Json),
        ("GIMP / Inkscape / Krita (.gpl)", F::Gpl),
        ("Adobe Swatch Exchange (.ase)", F::Ase),
        (t("Lista hex (Lospec)", "Hex list (Lospec)"), F::Hex),
        ("JASC / PaintShop / Aseprite (.pal)", F::Jasc),
        ("Paint.NET (.txt)", F::PaintNet),
    ] {
        d = d.add_filter(label, &[f.ext()]);
    }
    d.set_file_name(format!("{name}.json")).save_file()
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
