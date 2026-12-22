//! Desktop entry point: the app itself is the `dither_app` library.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use std::path::PathBuf;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([360.0, 560.0]),
        ..Default::default()
    };
    // Optional: an image, video, project or external preset on the command line.
    let initial = std::env::args_os()
        .skip(1)
        .find(|a| !a.to_string_lossy().starts_with("--"))
        // Absolute, as the work is reopened later from any folder.
        .map(|a| std::path::absolute(&a).unwrap_or(PathBuf::from(a)));
    dither_app::run(options, initial)
}
