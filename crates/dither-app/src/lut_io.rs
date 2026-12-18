//! Export of the palette mapping as a `.cube` colour lookup table.

use crate::media::EXPORT_LUT;
use crate::App;
use dither_core::Lut;
use std::path::PathBuf;

/// Grid size of exported tables: fine enough for sharp palette boundaries, small enough
/// for any grading tool.
const EXPORT_SIZE: usize = 33;

impl App {
    /// Save the current palette, colour metric and colour mapping (no dithering) as `.cube`.
    pub fn export_mapping_lut(&mut self) {
        crate::files::Dialog::new()
            .filter("LUT .cube", &["cube"])
            .file_name(format!("{}.cube", self.settings.palette.name))
            .save(EXPORT_LUT);
    }

    pub fn write_mapping_lut(&mut self, path: PathBuf) {
        let s = &self.settings;
        let lut = Lut::from_mapping(EXPORT_SIZE, &s.palette, s.metric, &s.remap);
        self.status = match std::fs::write(&path, lut.to_cube()) {
            Ok(()) => crate::trf!("LUT salvata in {}", "LUT saved to {}", path.display()),
            Err(e) => crate::trf!(
                "Impossibile salvare la LUT: {e}",
                "Could not save the LUT: {e}"
            ),
        };
    }
}
