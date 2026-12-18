//! Looks: complete settings shown as thumbnails of the open image in the left panel.
//! Built-in starting styles, the user's saved looks (presets in `<data dir>/looks`) and
//! the favourite algorithms applied to the current settings.

use crate::catalog;
use crate::i18n::t;
use dither_core::dither::{DotShape, Kernel, Matrix, WoodcutStyle};
use dither_core::preset::Preset;
use dither_core::{Algorithm, Effect, Image, Layer, Mode, Palette, Settings, Stage};
use eframe::egui;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

pub struct Look {
    pub name: String,
    pub settings: Settings,
    /// [`settings_hash`] of `settings`, the thumbnail's key.
    pub hash: u64,
    /// Saved look: its file (for deleting).
    pub file: Option<PathBuf>,
}

pub struct Looks {
    pub builtin: Vec<Look>,
    pub user: Vec<Look>,
    thumbs: Thumbs,
}

fn dir() -> Option<PathBuf> {
    crate::logging::data_dir().map(|d| d.join("looks"))
}

impl Looks {
    pub fn load() -> Self {
        Self {
            builtin: builtin(),
            user: load_user(),
            thumbs: Thumbs::default(),
        }
    }

    /// Save `settings` as a look named `name` (replacing one with the same name).
    pub fn save(&mut self, name: &str, settings: &Settings) -> Result<(), String> {
        let dir = dir().ok_or("no data folder available on this system")?;
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let file = dir.join(format!("{}.json", crate::library::sanitize(name)));
        let preset = Preset::new(name, settings.clone());
        std::fs::write(&file, preset.to_json()).map_err(|e| e.to_string())?;
        self.user.retain(|l| l.name != name);
        self.user
            .push(Look::new(name, settings.clone(), Some(file)));
        self.user.sort_by_key(|l| l.name.to_lowercase());
        Ok(())
    }

    pub fn delete(&mut self, i: usize) {
        if i < self.user.len() {
            let l = self.user.remove(i);
            if let Some(f) = l.file {
                if let Err(e) = std::fs::remove_file(&f) {
                    log::warn!("could not delete {}: {e}", f.display());
                }
            }
        }
    }

    /// Thumbnail for the settings with this [`settings_hash`], if it is ready.
    pub fn thumb(&self, hash: u64) -> Option<&egui::TextureHandle> {
        self.thumbs.tex.get(&hash)
    }

    /// Render the missing thumbnails of `wanted` (hash, settings) on `src`, a copy of
    /// the open image reduced by `factor`, in the background.
    pub fn render(
        &mut self,
        ctx: &egui::Context,
        src: &Arc<Image>,
        factor: u32,
        wanted: &[(u64, &Settings)],
    ) {
        self.thumbs.ensure(ctx, src, factor, wanted);
        self.thumbs.poll(ctx);
    }
}

impl Look {
    fn new(name: &str, settings: Settings, file: Option<PathBuf>) -> Self {
        Self {
            name: name.into(),
            hash: settings_hash(&settings),
            settings,
            file,
        }
    }
}

/// Identifies a look's settings (for thumbnails).
pub fn settings_hash(s: &Settings) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    format!("{s:?}").hash(&mut h);
    h.finish()
}

fn load_user() -> Vec<Look> {
    let Some(dir) = dir() else { return Vec::new() };
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out: Vec<Look> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("json"))
        })
        .filter_map(|p| {
            let preset = std::fs::read_to_string(&p)
                .map_err(|e| e.to_string())
                .and_then(|s| Preset::from_json(&s));
            match preset {
                Ok(pr) => Some(Look::new(&pr.name, pr.settings, Some(p))),
                Err(e) => {
                    log::warn!("skipping look {}: {e}", p.display());
                    None
                }
            }
        })
        .collect();
    out.sort_by_key(|l| l.name.to_lowercase());
    out
}

/// The catalogue algorithm matching `pred`, or the default.
fn alg(pred: impl Fn(&Algorithm) -> bool) -> Algorithm {
    catalog::entries()
        .into_iter()
        .map(|e| e.algorithm)
        .find(|a| pred(a))
        .unwrap_or_default()
}

/// A built-in palette by name, or black and white.
fn pal(name: &str) -> Palette {
    Palette::builtins()
        .into_iter()
        .find(|p| p.name == name)
        .unwrap_or_else(Palette::black_white)
}

/// The default effect of the same kind as `pred`'s match, before or after the dither.
fn fx(pred: impl Fn(&Effect) -> bool, stage: Stage) -> Option<Layer> {
    Effect::all().into_iter().find(|e| pred(e)).map(|e| {
        let mut l = Layer::new(e);
        l.stage = stage;
        l
    })
}

fn builtin() -> Vec<Look> {
    let look = |name: &str, f: &dyn Fn(&mut Settings)| {
        let mut s = Settings::default();
        f(&mut s);
        Look::new(name, s, None)
    };
    let diffusion = |k: Kernel| {
        alg(move |a| matches!(a, Algorithm::ErrorDiffusion { kernel, .. } if *kernel == k))
    };
    let ordered =
        |m: Matrix| alg(move |a| matches!(a, Algorithm::Ordered { matrix, .. } if *matrix == m));
    vec![
        look(t("Stampa 1 bit", "1-bit print"), &|s| {
            s.algorithm = diffusion(Kernel::Atkinson);
            s.adjustments.contrast = 0.2;
        }),
        look(t("Console portatile", "Handheld"), &|s| {
            s.algorithm = ordered(Matrix::Bayer4);
            s.palette = pal("Handheld green");
            s.scale = 3;
        }),
        look("CGA", &|s| {
            s.algorithm = ordered(Matrix::Bayer8);
            s.palette = pal("CGA 1");
            s.scale = 2;
        }),
        look(t("Monitor ambra", "Amber monitor"), &|s| {
            s.algorithm = ordered(Matrix::Bayer4);
            s.palette = pal("Amber");
            s.scale = 2;
            s.effects
                .extend(fx(|e| matches!(e, Effect::Scanlines { .. }), Stage::After));
            s.effects
                .extend(fx(|e| matches!(e, Effect::Glow { .. }), Stage::After));
        }),
        look(t("Cianografia", "Blueprint"), &|s| {
            s.algorithm = diffusion(Kernel::FloydSteinberg);
            s.palette = pal("Blueprint");
        }),
        look(t("Giornale", "Newspaper"), &|s| {
            s.algorithm = alg(|a| {
                matches!(
                    a,
                    Algorithm::Halftone {
                        shape: DotShape::Round,
                        ..
                    }
                )
            });
            s.effects
                .extend(fx(|e| matches!(e, Effect::Paper { .. }), Stage::After));
        }),
        look(t("Quadricromia", "Four-colour print"), &|s| {
            s.algorithm = alg(|a| matches!(a, Algorithm::CmykHalftone { .. }));
        }),
        look(t("Tramonto", "Sunset"), &|s| {
            s.algorithm = ordered(Matrix::BlueNoise);
            s.palette = pal("Sunset");
            s.adjustments.saturation = 0.2;
        }),
        look(t("Pellicola sgranata", "Grainy film"), &|s| {
            s.algorithm = diffusion(Kernel::Stucki);
            s.palette = Palette::greyscale(4);
            s.effects
                .extend(fx(|e| matches!(e, Effect::Grain { .. }), Stage::Before));
            s.effects
                .extend(fx(|e| matches!(e, Effect::Vignette { .. }), Stage::After));
        }),
        look(t("Incisione", "Engraving"), &|s| {
            s.algorithm = catalog::woodcut(WoodcutStyle::Parallel);
        }),
        look("ASCII", &|s| {
            s.mode = Mode::Ascii;
        }),
        look(t("ASCII fosfori", "Phosphor ASCII"), &|s| {
            s.mode = Mode::Ascii;
            s.palette = pal("Handheld green");
            s.effects
                .extend(fx(|e| matches!(e, Effect::Glow { .. }), Stage::After));
        }),
        look(t("Forme", "Shapes"), &|s| {
            s.mode = Mode::Shapes;
        }),
        look(t("Glitch RGB", "RGB glitch"), &|s| {
            s.algorithm = ordered(Matrix::Bayer2);
            s.palette = pal("RGB primaries");
            s.effects.extend(fx(
                |e| matches!(e, Effect::ChromaticAberration { .. }),
                Stage::After,
            ));
        }),
    ]
}

/// Thumbnails rendered on a worker thread, cached by settings hash for one image.
#[derive(Default)]
struct Thumbs {
    /// The image the cache belongs to.
    src: usize,
    tex: HashMap<u64, egui::TextureHandle>,
    queued: Vec<u64>,
    rx: Option<Receiver<(u64, Image)>>,
    /// Bumped to stop a running thread whose work is stale.
    run: Arc<AtomicU64>,
}

impl Thumbs {
    fn ensure(
        &mut self,
        ctx: &egui::Context,
        src: &Arc<Image>,
        factor: u32,
        wanted: &[(u64, &Settings)],
    ) {
        let ptr = Arc::as_ptr(src) as usize;
        if ptr != self.src {
            self.src = ptr;
            self.tex.clear();
            self.queued.clear();
        }
        // Thumbnails of earlier settings pile up while editing: keep the cache bounded.
        if self.tex.len() > 3 * wanted.len() + 32 {
            self.tex.retain(|k, _| wanted.iter().any(|(w, _)| w == k));
        }
        let keys: Vec<u64> = wanted
            .iter()
            .map(|w| w.0)
            .filter(|k| !self.tex.contains_key(k))
            .collect();
        // Nothing new, or the same work is already running; don't restart mid-drag.
        if keys.is_empty()
            || keys.iter().all(|k| self.queued.contains(k))
            || ctx.input(|i| i.pointer.any_down())
        {
            return;
        }
        let jobs: Vec<(u64, Settings)> = wanted
            .iter()
            .filter(|(k, _)| keys.contains(k))
            .map(|(k, s)| (*k, (*s).clone()))
            .collect();
        self.queued = keys;
        let run = self.run.fetch_add(1, Ordering::Relaxed) + 1;
        let current = self.run.clone();
        let (tx, rx) = channel();
        self.rx = Some(rx);
        let src = src.clone();
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("look-thumbnails".into())
            .spawn(move || {
                let small = crate::ui_algo::thumb_source(&src);
                let f = factor as f32 * (src.width() as f32 / crate::ui_algo::THUMB_W as f32);
                for (key, s) in jobs {
                    if current.load(Ordering::Relaxed) != run {
                        return;
                    }
                    let s = crate::app::scaled_settings(&s, f);
                    let img = std::panic::catch_unwind(|| dither_core::process(&small, &s));
                    if let Ok(img) = img {
                        if tx.send((key, img)).is_err() {
                            return;
                        }
                        ctx.request_repaint();
                    }
                }
            });
        if let Err(e) = spawned {
            log::warn!("could not start the look thumbnail thread: {e}");
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.rx else { return };
        while let Ok((key, img)) = rx.try_recv() {
            self.tex
                .insert(key, crate::to_texture(ctx, "look-thumb", &img));
        }
    }
}
