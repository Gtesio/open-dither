//! Help texts. They are written to be enough for an agent that has never seen the tool.

pub fn overview() -> String {
    "\
dither-forge-cli — dither images from the command line (the engine of Dither Forge).

USAGE
  dither-forge-cli process <INPUT>... [options]   dither images, write results
  dither-forge-cli export-lut -o FILE.cube [options]   palette mapping (no dithering) as a .cube LUT
  dither-forge-cli list <what> [--json]           algorithms | palettes | effects | light | metrics | params
  dither-forge-cli defaults                       default settings as JSON (what --settings / --set patch)
  dither-forge-cli show <FILE>                    settings, timeline and source of a preset or project
  dither-forge-cli help [command]                 this text, or details of a command

EXAMPLES
  dither-forge-cli process photo.png -a \"bayer 8x8\" --palette amber -o out.png
  dither-forge-cli process photos/ --preset look.dforge -o dithered/
  dither-forge-cli process in.jpg --set /adjustments/contrast=0.3 --set /scale=4 -o out.png
  dither-forge-cli process in.png --settings '{\"mode\":\"Ascii\"}' -f txt -o art.txt

EXIT CODES
  0 success   1 at least one file failed (the rest were still processed)   2 bad usage

Run `dither-forge-cli help process` for every option.
"
    .into()
}

const PROCESS: &str = "\
dither-forge-cli process [INPUT]... [options]

INPUT is a PNG or JPG file, or a folder (its images, not recursive). It may be left out
when --preset is a project (.dforge) that names its source image. Videos are not supported.

Settings are built in this order; later steps win:
  1. defaults, or the file given with --preset
  2. --settings (merged key by key; arrays are replaced as a whole)
  3. --algorithm, --palette, --scale, --mode
  4. --set (single values by JSON pointer)

OPTIONS
  -p, --preset FILE      .dforge project, Dither Forge preset JSON, or a preset / zipped
                         project (.preset, .ditherboy) from another app. Detected by content.
  -s, --settings JSON    JSON object merged into the settings, or @file.json. Repeatable.
                         Shape: see `dither-forge-cli defaults`.
  -a, --algorithm NAME   By name (case and punctuation ignored; exact, then unique prefix,
                         then unique substring): \"floyd\", \"bayer 8x8\". Or a JSON object
                         such as '{\"type\":\"Threshold\"}'. See `list algorithms --json`.
      --palette NAME|FILE  A built-in palette (`list palettes`) or a palette file
                         (JSON, .gpl, .ase, .pal, .hex, .txt, swatch PNG).
      --scale N          Dither pixel size, 1 or more.
      --mode MODE        dither | ascii | shapes | clean.
      --set /PATH=VALUE  Set one value by JSON pointer into the settings, e.g.
                         /adjustments/brightness=0.2, /effects/0/enabled=false.
                         VALUE is JSON (numbers, true, \"text\"), else taken as text.
                         The path must exist: effects and algorithm parameters are only
                         there for the current ones, so add them with --settings first.
                         Palette transparency: --set /remap/opacity=[0,1] makes colour 1
                         transparent (one value 0..1 per colour, missing = 1). Kept in PNG
                         and SVG; JPG flattens it onto black.
  -o, --output PATH      One input and one frame: the output file (format from its extension).
                         Otherwise a folder, created if needed. Default: next to each input.
  -f, --format FMT       png (default) | jpg | svg (vector) | txt (ASCII art).
      --frame N          Render frame N of the project's animation (keyframes and temporal
                         effects). Default 0.
      --frames A-B|all   Render a range (inclusive) as numbered files; `all` is the whole
                         still-image animation of a project.
      --lut FILE         Colour-grade with a LUT (.cube, .3dl or HALD .png) before dithering.
                         Repeatable; each is added as an effect layer. A `Lut` effect in
                         --settings may also use a path string: {\"type\":\"Lut\",\"lut\":\"look.cube\",
                         \"intensity\":1,\"interpolation\":\"Tetrahedral\"}.
      --lut-intensity N  Blend of every --lut with the original, 0..1 (default 1).
      --json             Print a machine-readable report on stdout instead of text lines.
  -q, --quiet            No progress lines or notes (errors still go to stderr).

Output names: <input name>-dithered.<ext>, or <input name>-dithered-0007.<ext> for frames.
Existing files are overwritten. Notes about things a foreign preset could not carry over
go to stderr. With --json: {\"ok\": bool, \"results\": [{\"input\", \"status\", \"outputs\"|\"error\"}]}.
";

pub fn show(topic: Option<&str>) -> crate::Res<()> {
    match topic {
        None => print!("{}", overview()),
        Some("process") => print!("{PROCESS}"),
        Some("list") => println!("dither-forge-cli list <algorithms|palettes|effects|light|metrics|params> [--json]\n\nWith --json each entry is {{\"name\", \"value\"}}; for algorithms, effects and light `value` is JSON you can put in --settings (effects: an element of the `effects` array; light layers: of `light.layers`). `params` lists every numeric setting by JSON pointer with its default, usable with --set and as keyframe paths."),
        Some("export-lut") => println!("dither-forge-cli export-lut -o FILE.cube [--size N] [settings options]\n\nSaves the colour mapping of the settings (palette, colour metric, colour mapping; no dithering) as a 3D .cube LUT, for DaVinci, Photoshop, OBS or Godot shaders. Takes the same --preset, --settings, --palette and --set options as `process`. --size is the grid size, 2..=129 (default 33)."),
        Some("defaults") => println!("dither-forge-cli defaults\n\nPrints the default settings as JSON. Every key can be overridden with --settings or --set."),
        Some("show") => println!("dither-forge-cli show <FILE>\n\nPrints the settings, timeline, still-image animation and source path a preset or project resolves to."),
        Some(other) => return crate::usage(format!("no help for «{other}»")),
    }
    Ok(())
}
