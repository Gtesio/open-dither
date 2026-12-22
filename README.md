# dither-forge

A dithering app for **Windows, Linux and Android** (tablets and phones), written in Rust.

Developed with the assistance of [Claude](https://claude.ai), Anthropic's AI assistant.

## Layout

| Crate | What it is |
|---|---|
| `crates/dither-core` | The engine: algorithms, palettes, adjustments. **No GUI dependency**. Works on plain RGBA8 buffers, so it can be reused from other hosts (a CLI, or Godot through `godot-rust`/gdext). Optional features: `serde` (presets/palette JSON), `io` (PNG/JPG through the `image` crate). |
| `crates/dither-app` | The egui GUI, as a library plus the desktop binary `dither-forge`. UI only: it calls `dither_core::process`. |
| `crates/dither-android` | `libdither_forge.so` for the Android APK; the Gradle project around it is in `android/`. |
| `crates/dither-cli` | Command-line tool (binary `dither-forge-cli`) for scripts and agents. |

## Build and run

```sh
cargo run -p dither-app --release              # or: ... --release -- path/to/image.png
cargo test --workspace
cargo run -p dither-core --release --example sheet -- in.png out_dir [palette.json]
```

The `sheet` example renders an image with every algorithm, which is handy to compare them.

## Android

The `latest` release includes `dither-forge-android.apk` (arm64, Android 8 or newer): open
it on the device to install it (allow installs from your browser or file manager when
asked). It is the same app with layouts for small screens. On upright tablets the chain
opens from the ▤ button; pinch to zoom, drag with two fingers to pan.

Files are opened through the system picker (copied into the app's cache first).
Exports and saves need no picker: images go to `Pictures/Dither Forge`, videos to
`Movies/Dither Forge`, presets, palettes and projects to `Documents/Dither Forge`.

On a phone, tools sit in a bar at the bottom (on the right in landscape) and open one panel
each. On the photo: hold for the original, tap to hide the controls, double tap or pinch to
zoom. On a slider: drag from anywhere, tap beside the handle for one step, double tap the
handle to reset, tap the number to type. To try this interface on a computer, start the
desktop app with `DITHER_FORGE_TOUCH=1` and make the window narrow.

Video works as on desktop: ffmpeg and ffprobe, built for Android with x264 by
`packaging/build-ffmpeg-android.sh`, ship inside the APK. Build instructions are in
`android/README.md`.

## Video

Video needs `ffmpeg` and `ffprobe`. The release archives bundle them next to the app
(GPL builds from [BtbN/FFmpeg-Builds](https://github.com/BtbN/FFmpeg-Builds), run as
separate programs; version and source links in `FFMPEG-LEGGIMI.txt`). Lookup order:
the `DITHER_FORGE_FFMPEG` environment variable (a folder), the app's folder, then the
`PATH`. Settings (⚙) shows which one is used.

Playback dithers each frame live. With the memory preview on (⚡ in the timeline, on
by default) frames are dithered ahead in the background once edits pause and kept in
memory up to a limit set in Settings (1 GB by default); ready frames, shown by the
green strip under the ruler, play at the clip's real speed. Any edit to the settings
or the timeline rebuilds it. Export always renders at full quality.

Open a video with Ctrl+O or by dropping it on the window. The timeline at the bottom
plays and scrubs the clip; "+ Anima un parametro" adds a keyframe track, and once a
parameter has keyframes, changing it at another frame adds a keyframe there. Export
as MP4 (H.264, optional full-colour yuv444 and audio), GIF (exact palette colours) or a
numbered PNG sequence.

A still image can be animated too: with an image open, switch the top bar to **Video**.
The image gets a timeline (5 s at 30 fps by default, both editable) and exports like a
clip.

## Command line

`dither-forge-cli` runs the same engine without a window (it ships next to the app in
the Windows and Linux downloads; `cargo run -p dither-cli --release -- …` from source).
Run `dither-forge-cli help` and `dither-forge-cli help process` for every option.

```sh
dither-forge-cli process photo.png -a "bayer 8x8" --palette amber -o out.png
dither-forge-cli process photos/ --preset look.dforge -o dithered/        # a whole folder
dither-forge-cli process in.jpg --settings '{"mode":"Ascii"}' -f txt -o art.txt
dither-forge-cli process --preset anim.dforge --frames all -o frames/     # animated project
dither-forge-cli process in.png --lut look.cube --lut-intensity 0.8 -o out.png   # LUT grade
dither-forge-cli export-lut --palette amber -o amber.cube      # palette mapping as a LUT
dither-forge-cli list algorithms --json      # also: palettes, effects, light, metrics, params
dither-forge-cli defaults                    # the settings JSON that --settings / --set patch
```

Settings come from the defaults or `--preset` (a `.dforge` project, preset JSON, or a
preset / zipped project from another app), then `--settings` JSON, the shortcut options
and finally `--set /json/pointer=value`. Output is PNG, JPG, SVG or ASCII text; `--json`
prints a machine-readable report. Exit code 0 = success, 1 = some file failed, 2 = bad
usage. The CLI handles images and image animations, not video files.

## Projects and external presets

**File → Salva progetto** (Ctrl+S) writes a `.dforge` file with the image or video
path, all settings and the timeline. **Importa preset esterno…** reads
presets (`.preset`) and zipped projects saved by other dithering apps in the common JSON
layout (projects are unpacked with their media into the app's data folder). Parts that don't exist here yet are listed after the import.
Files can also be dropped on the window or passed on the command line.

## ASCII

The ASCII tool has quick looks (Matrix, Braille, Frecce, Medievale, Il tuo nome) and
many character sets: braille fills each cell's 2×4 dots from the image, arrows point
towards the light, and text mode writes a name or phrase over the lit cells. Characters
can use the bundled mono or Gothic font, or any TTF/OTF file. In Video mode animate
"Spostamento caratteri" to scroll them, or raise "Sfarfallio" and set "Seed ogni N"
for flickering characters.

## Light

The **Luce** tool (✷ in the left bar) adds generated light layers: lens flares, sky, aurora, particles and picture layers, each with a blend
mode and opacity. «Dentro» sends the light through the dither, «Sopra» lays it on top
afterwards, and «Resa: Pulita» skips dithering for clean renders. Start from a blank
canvas with **Nuova tela** (no photo needed) and animate «Tempo» in the timeline to move
auroras, clouds and particles. Images can also be exported as JPG.

## Animation templates

In Video mode (or after **Video** on a still image) the **✨ Modelli** menu in the
timeline adds ready-made animations: reveal, ASCII reveal, fade out, pixel focus,
glitch pulse, scrolling text, flare sweep and living light. They only replace the
values they animate, so they can be combined and edited like any keyframes.

## Palettes

**Palette → Import…** reads several files at once in any of the formats listed below:
JSON (`category`, `name`, `colors: [{r, g, b}]`, the layout of the palette packs shared
for dithering tools), GIMP, Adobe Swatch Exchange, JASC/Aseprite, Paint.NET, Lospec hex
lists and swatch PNGs. Imported
and saved palettes are kept in the app's library folder, shown at the bottom of the
palette section. Third-party palettes are never committed to this repository.

Linux needs `libxkbcommon-dev libgtk-3-dev libwayland-dev` (or equivalents) to build the GUI.
CI builds Linux and Windows binaries on every push to main and publishes them as the
**"latest" pre-release** (Releases page): `dither-forge-windows-x64.zip` is portable,
just extract it and run `dither-forge.exe` (no installer; the C runtime is linked
statically). `ffmpeg.exe` and `ffprobe.exe` for video are included.

## File formats

| What | Open / import | Save / export |
|---|---|---|
| Images | PNG, JPG | PNG (1×, 2×, 4×), JPG, SVG (vector, dither and woodcut), TXT (ASCII art) |
| Video (needs ffmpeg) | MP4, MOV, M4V, MKV, WebM, AVI, GIF | MP4 (H.264), GIF, PNG sequence; a single frame as PNG/JPG |
| Projects | `.dforge` (JSON: source path, settings, timeline, still-image animation) | `.dforge` |
| Presets | Dither Forge preset JSON; presets (`.preset`) and zipped projects from other apps in the common JSON layout | Dither Forge preset JSON |
| Palettes | JSON, GIMP `.gpl`, Adobe `.ase`, JASC/Aseprite `.pal`, Paint.NET `.txt`, Lospec `.hex`, swatch PNG | JSON, `.gpl`, `.ase`, `.pal`, `.txt`, `.hex`; gradient PNG up to 4K |
| Fonts (ASCII) | TTF, OTF, TTC | – |
| Shapes | images for custom shapes; theme codes (text) | theme codes |
| Batch | a folder of images | PNG or SVG per image |

The work in progress is saved on its own after each change and reopened at the next start
(Settings → «Pick up the last work at start»; File → New project starts over).

Everything is saved as plain files: projects and presets are readable JSON, and the
project stores the source path (relative when it sits next to the project) rather than
a copy of the media. A blank canvas is stored as its size and colour.

## Logs and crash reports

Logging is off by default. Turn it on in **⚙ Settings**, or start the app with `--log`
(debug level) or `--log=<error|warn|info|debug|trace>`, or set `DITHER_FORGE_LOG`.
Logs are written to `<data dir>/logs/dither-forge.log` and rotated at 5 MB.

Crash reports are always written to `<data dir>/crashes/` with the panic message,
location, backtrace, version, OS and the last log lines. The app shows a notice on
the next start. `<data dir>` is `~/.local/share/dither-forge` on Linux and
`%APPDATA%\dither-forge\data` on Windows; both folders are shown in Settings.

## Presets

**Preset → Save/Load** stores every setting (algorithm, palette, adjustments and the
whole effect stack, disabled effects included) in a versioned JSON file.

## Interface

The app uses the «Forgia» design: a dark interface with the processing chain on the left, the
canvas with split before/after compare in the middle and the inspector on the right, whose tabs
switch tool (Dither, ASCII, Shapes, Woodcut, Light).

The left panel has two tabs. **Chain** lists the steps applied to the image in order
(adjustments, light, effects before the dither, algorithm/ASCII/shapes, palette, colour
replacements, effects after the dither). Each step has an on/off switch that keeps its
settings (saved in presets and projects as `bypass`); click a step to open it in the
inspector; drag an effect to reorder it, also across the dither to move it before or after.
**Look** shows the open image with starting styles, your saved looks (presets kept in the
data folder under `looks/`) and your favourite algorithms; a click applies one. The interface is
available in English and Italian: it starts in the system language and can be switched in
Settings (⚙) → Language. The accent colour can be changed there too. The bundled fonts (Inter, Space Grotesk,
JetBrains Mono) are under the SIL Open Font License; see `crates/dither-app/assets/fonts/`.

Every parameter is one row: name, slider, a number you can click to type (in the units
shown, e.g. `75%`) or drag, and ↺ when it differs from its default. A tick on the slider
marks the default; double-click the slider to go back to it, hold Shift while dragging for
fine steps. Section headers show what changed and reset the whole section. The algorithm
field opens a browser with every algorithm as a thumbnail of the open image, with search,
families, favourites (☆) and recent picks; hovering a thumbnail previews it on the canvas.
The inspector can be resized by dragging its left edge.

Shortcuts: Ctrl+K command palette (search and run any command, effect or algorithm),
Ctrl+O open, Ctrl+S / Ctrl+Shift+S save project, Ctrl+E export, Ctrl+Z / Ctrl+Shift+Z undo
and redo, hold Space to see the original, Ctrl+wheel to zoom.

## Status

See [docs/FEATURES.md](docs/FEATURES.md) for the full feature inventory and progress.

## License

Dither Forge is free software under the **GNU General Public License, version 3 or later**
(`GPL-3.0-or-later`, see `LICENSE`): you can use, study, share and modify it, and anything
you distribute that is built from it must stay under the same licence with its source.
It was MIT until December 2026; the move to the GPL lets the releases bundle FFmpeg
(built with GPL components such as x264). The bundled fonts keep the SIL Open Font License.
