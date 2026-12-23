# Feature inventory

Everything Dither Forge does or plans to do, with its status. All of it is our own
implementation; no third-party code, assets, palettes or presets are kept in this repo.

Status: ✅ done · 🟡 started · ⬜ not started

## Input / output

| Feature | Status |
|---|---|
| Import PNG / JPG | ✅ |
| Export PNG | ✅ |
| Opacity per palette colour (100% solid, 0% removed): transparent PNG, PNG sequence and SVG; black in JPG and MP4; GIF keeps only the 0% colours transparent | ✅ |
| Export SVG (full colour, or darkest colour only for print/embroidery) | ✅ |
| Batch processing of a folder (PNG or SVG, with progress and cancel) | ✅ |
| Import video (MP4, MOV, MKV, WebM, AVI, GIF) via ffmpeg | ✅ |
| Export MP4 (H.264, yuv420/yuv444, audio kept) / GIF (exact palette) / PNG sequence | ✅ |
| Export ASCII as TXT | ✅ |
| Project file `.dforge` (media path, settings, timeline, still-image animation); Ctrl+S / Ctrl+Shift+S | ✅ |
| Import presets (`.preset`) and zipped projects (with their media and animation) from other dithering apps that use the common JSON layout; unsupported parts are listed after import | ✅ |

## Pre-processing

| Feature | Status |
|---|---|
| Brightness, contrast, gamma, invert | ✅ |
| Exposure (multiplies like CSS `brightness()`, used by imported brightness values) | ✅ |
| Pixel scale (chunky pixels) | ✅ |
| Saturation, blur, sharpen | ✅ |
| Highlights, hue rotation, denoise (median) | ✅ |
| Levels (black / white point) and tone curve editor (monotone, drag points) | ✅ |

## Dithering algorithms

| Family | Status |
|---|---|
| Error diffusion (Floyd–Steinberg, False FS, JJN, Stucki, Burkes, Sierra ×3, Atkinson, Fan, Shiau–Fan ×2, Stevenson–Arce, Riemersma (Hilbert curve), Ostromoukhov (variable coefficients), modulated diffuse X / Y / rings with any kernel) | ✅ 19 |
| Ordered (Bayer 2/4/8/16, cluster dot 4/8, blue noise, interleaved gradient, white noise) | ✅ 9 |
| Pattern (beehive/hexagonal, glitched bitmap = beehive with dotted Bayer lines, bricks, diamonds, crosses, waves, checker, rings, scales, weave) | ✅ 10 |
| Glitch (with custom sliders) | ✅ as effects: JPEG glitch (quality, corruption and 5 damage modes), waveform, VHS tracking, bit crush, CRT scanlines, pixel sort, row shift, RGB channel shift (channel split), chromatic aberration, photocopy, noise, glitched bitmap pattern |
| Special effects | ✅ CMYK halftone, medieval woodcut (5 styles), wave dither, ASCII Matrix look, shape dithering, ASCII tool, stacked with epsilon/neo glow, lens curve, tint, painted mixed media, light layers |
| Halftone (round/square/diamond/line dots, angle), CMYK halftone | ✅ |
| Modulation lines (thickness and wave modes), Atkinson line modulation, diffusion lines (Stucki, Floyd–Steinberg, Jarvis) | ✅ |
| Orb diffuse X / Y (diffusion drawn as lines, with orbs that bend and light them: count, size, intensity, randomness, offset to animate, direction) | ✅ |
| Glitch diffusions: contrast aware X / Y (after Li & Mould 2010, drawn as lines), artifact modulation (JPEG-like block patterns, shifted blocks) | ✅ |
| Medieval woodcut: Block, Contour, Crosshatch, Outline, Parallel, with spacing, angle, smoothing and palette-tinted paper | ✅ |

## Colour

| Feature | Status |
|---|---|
| Built-in palettes | ✅ (originals only) |
| Palette import/export JSON (same layout as downloadable palette packs; also hex lists) | ✅ |
| Automatic palette extraction from image (median cut) | ✅ |
| Shared palette library (stored on disk, grouped by category) | ✅ |
| Colour matching: Redmean (default), OKLab, RGB | ✅ |
| Palette editor: OKLCH and RGB wheels with channel sliders and hex, 5 harmonies, sort by lightness, shuffle, eyedropper on the image, extract from image, live preview, 4K gradient PNG export, import JSON/GPL/hex, export JSON/GPL/hex, save to library. To add: sampling from a single layer | ✅ |

## Effects pipeline

| Feature | Status |
|---|---|
| Stack / reorder / enable-disable effects, before or after dithering | ✅ |
| Glow | ✅ |
| JPEG glitch (real 8×8 DCT quantisation + corrupted blocks) | ✅ |
| Chromatic aberration (linear or radial) | ✅ |
| Pixel sort, row shift, noise | ✅ |
| Paper texture (procedural) | ✅ |
| Epsilon glow (elliptical, angle, falloff), Neo glow (light or dark streaks along an axis, stagger, offset) | ✅ |
| Tint with blend modes (normal, multiply, screen, overlay, soft light, add, colour) | ✅ |
| Lens curve (barrel/pincushion, one axis or both, centre, zoom), vignette, film grain with grain size | ✅ |
| Per-channel RGB shift with angle | ✅ |
| LUT colour grading before the dither: import `.cube`, `.3dl`, HALD `.png`; intensity; trilinear or tetrahedral; saved in presets/projects. File → export the palette mapping as `.cube` | ✅ |
| JPEG glitch modes: block shift, channel swap, scanline offset, block scramble, interlace corruption | ✅ |
| Subtexture (lines, dots, grid, diagonal, crosshatch, noise) and photocopy look | ✅ |
| Presets save/load (JSON, versioned, restores disabled effects) | ✅ |

## Animation and video

| Feature | Status |
|---|---|
| Timeline editor with live preview / live playback (play, loop, scrub, thumbnails) | ✅ |
| Memory preview: frames dithered ahead in the background, real-speed playback, memory limit | ✅ |
| ffmpeg/ffprobe bundled in the release archives (Windows and Linux) | ✅ |
| Keyframed (animatable) parameters: any number in the settings (algorithm, scale, adjustments, effects, ASCII, shapes), linear / smooth / step interpolation | ✅ |
| Temporal effects: pattern that moves every N frames, glitch seeds that change every N frames | ✅ |
| Temporal variation effect: blue noise / white noise / Bayer / gradient pattern that changes every frame (intensity, speed, scale) | ✅ |
| Snow layer: pixelated, dithered snowfall that falls over time (round flakes, crystals, hearts, stars, diamonds, squares or petals; up to 8 mixed colours; any direction, also upwards; amount, size, depth, softness, pixel size, pattern, speed, wind, sway, seamless loop), before or after the dither | ✅ |
| Animate a still image (duration and fps, keyframes, MP4/GIF/PNG-sequence export) | ✅ |
| Pre-made animations: 8 built-in templates (reveal, ASCII reveal, fade out, pixel focus, glitch pulse, scrolling text, flare sweep, living light); importing an external project brings its animation | ✅ |

## Built-in tools

| Feature | Status |
|---|---|
| ASCII renderer: standard, detailed, blocks, binary, dots, letters, Unicode symbols, geometric shapes, box lines, braille (2×4 dots per cell), arrows that follow the light, medieval, text/name mode (a phrase written over the lit cells) and custom charsets; mono (bundled), Gothic (bundled blackletter) or any TTF/OTF font; cell size and ratio; ink/background colours; animatable character offset (scrolling text) and flicker with timeline seeds; quick looks (Matrix, Braille, Arrows, Medieval, Your name); TXT and PNG/MP4/GIF export | ✅ |
| Custom shape dithering: 16 shapes plus custom shapes made from images (PNG alpha or dark-on-light); up to 12 bands, each with shape, size and colour; movable band stops; feathered band edges (ordered or random); tone curve; square or hexagonal grid; rotation and random rotation per cell; crisp (no anti-aliasing) mode; mono / palette / source / per-band colours; background colour; themes (Halftone, Honeycomb, Mosaic, Hearts, Stars) and shareable theme codes; band sizes and stops are animatable | ✅ |
| Light layers: lens flare (core, rays, anamorphic streak, halo, ghosts), sky (gradient, sun, haze, clouds), aurora, particles (dots, stars, sparkles with glow, drift and twinkle), picture layers; blend mode and opacity per layer; composited inside the dither or on top of it; ready-made looks; every value animatable (animate «Tempo» for motion) | ✅ |
| Clean render (no dither), blank canvas without a photo, JPG export | ✅ |

## App

| Feature | Status |
|---|---|
| Windows + Linux builds in CI | ✅ |
| Preview runs on a worker thread, low/medium/full preview quality | ✅ |
| Zoom / pan, before/after compare (toggle or hold Space) | ✅ |
| Open an image, video, project or external preset from the command line or by dropping it | ✅ |
| Optional log file (Settings, `--log`, `DITHER_FORGE_LOG`), crash reports with backtrace | ✅ |
| «Forgia» interface (English and Italian UI, dark theme, Inter / Space Grotesk / JetBrains Mono fonts, OFL) | ✅ |
| Processing chain panel (steps in order with on/off, drag to reorder effects, click to open) and look library with thumbnails (starting styles, saved looks, favourite algorithms) | ✅ |
| Compact parameter rows (typed values, default tick, ↺), algorithm browser with thumbnails, search, favourites and recents, grouped effect menu with search, File/Edit/View menus, Ctrl+K command palette, resizable inspector | ✅ |
| Accent colour selectable in Settings (6 presets + custom, ember orange by default) | ✅ |
| Undo / redo (Ctrl+Z, Ctrl+Shift+Z / Ctrl+Y), drag-and-drop to open, drag to reorder effects | ✅ |
| Export / Batch window with format cards and per-file batch status | ✅ |
