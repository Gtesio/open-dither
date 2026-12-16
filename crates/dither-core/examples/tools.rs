//! Render ASCII and shape versions of an image.
//! Usage: cargo run -p dither-core --release --example tools -- <input> <out_dir>
use dither_core::{io, process, Mode, Palette, Settings};

fn main() {
    let mut args = std::env::args().skip(1);
    let (input, out_dir) = (args.next().expect("input"), args.next().expect("out_dir"));
    let img = io::load(&input).unwrap();
    std::fs::create_dir_all(&out_dir).unwrap();
    for (name, mode, pal) in [
        ("ascii", Mode::Ascii, Palette::black_white()),
        ("shapes", Mode::Shapes, Palette::black_white()),
    ] {
        let mut s = Settings {
            mode,
            palette: pal,
            ..Default::default()
        };
        io::save(&process(&img, &s), format!("{out_dir}/{name}.png")).unwrap();
        s.ascii.color = dither_core::ascii::GlyphColor::Source;
        s.shapes.color = dither_core::shapes::ShapeColor::Source;
        io::save(&process(&img, &s), format!("{out_dir}/{name}_color.png")).unwrap();
    }
    let s = Settings::default();
    std::fs::write(
        format!("{out_dir}/ascii.txt"),
        dither_core::ascii_art(&img, &s).to_text(),
    )
    .unwrap();
}
