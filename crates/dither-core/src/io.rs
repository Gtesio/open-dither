//! Loading and saving through the `image` crate (feature `io`).

use crate::Image;
use std::path::Path;

pub use image::ImageError;

/// Load a PNG or JPG file as RGBA8.
pub fn load(path: impl AsRef<Path>) -> Result<Image, ImageError> {
    let img = image::open(path)?.to_rgba8();
    let (w, h) = img.dimensions();
    Ok(Image::from_rgba8(w, h, img.as_raw()).expect("RgbaImage has the right length"))
}

/// Save as PNG (or any format inferred from the extension that the `image` crate supports).
pub fn save(img: &Image, path: impl AsRef<Path>) -> Result<(), ImageError> {
    let jpeg = path
        .as_ref()
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg"));
    if jpeg {
        // JPEG has no alpha: flatten onto black.
        let rgb: Vec<u8> = img
            .as_rgba8()
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| {
                let a = p[3] as u32;
                [0, 1, 2].map(|i| (p[i] as u32 * a / 255) as u8)
            })
            .collect();
        return image::save_buffer(
            path,
            &rgb,
            img.width(),
            img.height(),
            image::ColorType::Rgb8,
        );
    }
    image::save_buffer(
        path,
        img.as_rgba8(),
        img.width(),
        img.height(),
        image::ColorType::Rgba8,
    )
}

/// Output format for [`batch`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatchFormat {
    Png,
    Svg,
}

/// The image files (PNG/JPG) directly inside `dir`, sorted by name.
pub fn list_images(dir: &Path) -> std::io::Result<Vec<std::path::PathBuf>> {
    let mut v: Vec<_> = std::fs::read_dir(dir)?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                    matches!(e.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg")
                })
        })
        .collect();
    v.sort();
    Ok(v)
}

/// Process every file in `inputs` with `settings` and write the results to `out_dir`
/// as `<name>-dithered.<ext>` (`<name>-<source ext>-dithered.<ext>` when two inputs share
/// a name). `progress(done, total, path)` is called before each
/// file; return `false` from it to cancel. Returns one result per processed file.
pub fn batch(
    inputs: &[std::path::PathBuf],
    out_dir: &Path,
    settings: &crate::Settings,
    format: BatchFormat,
    mut progress: impl FnMut(usize, usize, &Path) -> bool,
) -> Vec<(std::path::PathBuf, Result<std::path::PathBuf, String>)> {
    let mut results = Vec::new();
    if let Err(e) = std::fs::create_dir_all(out_dir) {
        log::error!("batch: cannot create {}: {e}", out_dir.display());
        return inputs
            .iter()
            .map(|p| (p.clone(), Err(e.to_string())))
            .collect();
    }
    for (i, input) in inputs.iter().enumerate() {
        if !progress(i, inputs.len(), input) {
            log::info!("batch cancelled after {i} of {} files", inputs.len());
            break;
        }
        let stem = output_stem(input, inputs);
        let result = load(input)
            .map_err(|e| e.to_string())
            .and_then(|img| match format {
                BatchFormat::Png => {
                    let out = out_dir.join(format!("{stem}-dithered.png"));
                    save(&crate::process(&img, settings), &out)
                        .map(|()| out)
                        .map_err(|e| e.to_string())
                }
                BatchFormat::Svg => {
                    let out = out_dir.join(format!("{stem}-dithered.svg"));
                    let cells = crate::process_cells(&img, settings);
                    let text = crate::export::svg(
                        &cells,
                        crate::effective_scale(settings) as f32,
                        crate::export::SvgColors::All,
                    );
                    std::fs::write(&out, text)
                        .map(|()| out)
                        .map_err(|e| e.to_string())
                }
            });
        match &result {
            Ok(out) => log::info!("batch: {} -> {}", input.display(), out.display()),
            Err(e) => log::error!("batch: {} failed: {e}", input.display()),
        }
        results.push((input.clone(), result));
    }
    progress(results.len(), inputs.len(), Path::new(""));
    results
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "image".into())
}

/// Output name for `input`: its stem, plus its extension if another input has the same stem.
fn output_stem(input: &Path, inputs: &[std::path::PathBuf]) -> String {
    let name = stem(input);
    if inputs.iter().filter(|p| stem(p) == name).count() < 2 {
        return name;
    }
    let ext = input.extension().unwrap_or_default().to_string_lossy();
    format!("{name}-{ext}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_jpeg_without_alpha() {
        let dir = std::env::temp_dir().join(format!("df-jpg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("out.jpg");
        save(&Image::new(8, 8, [200, 100, 50, 255]), &path).unwrap();
        let back = load(&path).unwrap();
        assert_eq!((back.width(), back.height()), (8, 8));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn batch_processes_a_folder_and_reports_failures() {
        let dir = std::env::temp_dir().join(format!("dither-forge-batch-{}", std::process::id()));
        let (src, out) = (dir.join("in"), dir.join("out"));
        std::fs::create_dir_all(&src).unwrap();
        save(&Image::new(8, 6, [120, 60, 30, 255]), src.join("a.png")).unwrap();
        save(&Image::new(4, 4, [10, 200, 30, 255]), src.join("b.png")).unwrap();
        std::fs::write(src.join("broken.png"), b"not an image").unwrap();
        std::fs::write(src.join("notes.txt"), b"ignored").unwrap();

        let inputs = list_images(&src).unwrap();
        assert_eq!(inputs.len(), 3);
        let mut calls = 0;
        let results = batch(
            &inputs,
            &out,
            &crate::Settings::default(),
            BatchFormat::Png,
            |_, _, _| {
                calls += 1;
                true
            },
        );
        assert_eq!(calls, 4); // 3 files + final call
        assert_eq!(results.iter().filter(|r| r.1.is_ok()).count(), 2);
        assert!(results
            .iter()
            .any(|(p, r)| p.ends_with("broken.png") && r.is_err()));
        let a = load(out.join("a-dithered.png")).unwrap();
        assert_eq!((a.width(), a.height()), (8, 6));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn output_names_stay_unique() {
        let inputs: Vec<std::path::PathBuf> = ["a.jpg", "a.png", "b.png"].map(Into::into).into();
        let names: Vec<_> = inputs.iter().map(|p| output_stem(p, &inputs)).collect();
        assert_eq!(names, ["a-jpg", "a-png", "b"]);
    }
}
