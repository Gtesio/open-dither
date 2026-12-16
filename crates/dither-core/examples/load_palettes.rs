//! Load every palette JSON in a folder and print a summary.
//! Usage: cargo run -p dither-core --example load_palettes -- <folder>
fn main() {
    let dir = std::env::args()
        .nth(1)
        .expect("usage: load_palettes <folder>");
    let mut ok = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "json") {
            let text = std::fs::read_to_string(&path).unwrap();
            match dither_core::Palette::from_json(&text) {
                Ok(p) => {
                    ok += 1;
                    println!(
                        "{:<14} {:<12} {} colours",
                        p.name,
                        p.category.unwrap_or_default(),
                        p.colors.len()
                    )
                }
                Err(e) => println!("FAILED {}: {e}", path.display()),
            }
        }
    }
    println!("{ok} palettes loaded");
}
