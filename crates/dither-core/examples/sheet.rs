//! Render an input image with every algorithm, one PNG per algorithm.
//! Usage: cargo run -p dither-core --release --example sheet -- <input> <out_dir> [palette.json]
use dither_core::{io, process, Algorithm, Palette, Settings};

fn main() {
    let mut args = std::env::args().skip(1);
    let (input, out_dir) = (args.next().expect("input"), args.next().expect("out_dir"));
    let palette = args
        .next()
        .map(|p| Palette::from_json(&std::fs::read_to_string(p).unwrap()).unwrap())
        .unwrap_or_else(|| Palette::greyscale(4));
    let img = io::load(&input).unwrap();
    std::fs::create_dir_all(&out_dir).unwrap();
    for (i, algorithm) in Algorithm::all().into_iter().enumerate() {
        let settings = Settings {
            algorithm: algorithm.clone(),
            palette: palette.clone(),
            ..Default::default()
        };
        let out = process(&img, &settings);
        let name: String = algorithm
            .label()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        io::save(&out, format!("{out_dir}/{i:02}_{name}.png")).unwrap();
    }
}
