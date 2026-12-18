//! Export of the palette mapping as a `.cube` colour lookup table.

use crate::App;
use dither_core::Lut;

/// Grid size of exported tables: fine enough for sharp palette boundaries, small enough
/// for any grading tool.
const EXPORT_SIZE: usize = 33;

impl App {
    /// Save the current palette, colour metric and colour mapping (no dithering) as `.cube`.
    pub fn export_mapping_lut(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("LUT .cube", &["cube"])
            .set_file_name(format!("{}.cube", self.settings.palette.name))
            .save_file()
        else {
            return;
        };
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
