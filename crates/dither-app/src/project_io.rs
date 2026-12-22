//! Project files (`.dforge`) and import of presets and projects from other apps.

use crate::i18n::t;
use crate::media::{IMPORT_EXTERNAL, LOAD_PRESET, OPEN_PROJECT, SAVE_PRESET, SAVE_PROJECT};
use crate::{logging, App};
use dither_core::compat::{self, Imported, PRESET_EXT, PROJECT_EXT};
use dither_core::preset::Preset;
use dither_core::project::{Project, SourceKind, StillAnimation, EXTENSION};
use eframe::egui;
use std::io::Read;
use std::path::{Path, PathBuf};

/// What an import could not bring over, shown in a small window.
pub struct ImportReport {
    pub name: String,
    pub notes: Vec<String>,
}

impl App {
    /// Save image/video path, settings and timeline. Asks for a file the first time.
    pub fn save_project(&mut self, ask: bool) {
        match (&self.project_path, ask) {
            (Some(p), false) => self.write_project(p.clone()),
            _ => crate::files::Dialog::new()
                .filter("Progetto Dither Forge", &[EXTENSION])
                .file_name(format!("{}.{EXTENSION}", self.project_name()))
                .directory(self.prefs.last_open_dir.as_ref())
                .save(SAVE_PROJECT),
        }
    }

    pub fn write_project(&mut self, path: PathBuf) {
        let project = self.to_project(&path);
        self.status = match std::fs::write(&path, project.to_json()) {
            Ok(()) => {
                self.project_path = Some(path.clone());
                crate::trf!(
                    "Progetto salvato in {}",
                    "Project saved to {}",
                    path.display()
                )
            }
            Err(e) => crate::trf!(
                "Impossibile salvare il progetto: {e}",
                "Can't save the project: {e}"
            ),
        };
    }

    fn project_name(&self) -> String {
        self.project_path
            .as_ref()
            .and_then(|p| p.file_stem())
            .or_else(|| self.source.as_ref().and_then(|s| s.path.file_stem()))
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "progetto".into())
    }

    /// The open image or video (known before a video shows its first frame).
    pub fn media_path(&self) -> Option<&Path> {
        let source = self.source.as_ref().map(|s| s.path.as_path());
        source.or(self.video.as_ref().map(|v| v.path.as_path()))
    }

    pub fn still_animation(&self) -> Option<StillAnimation> {
        let v = self.video.as_ref().filter(|v| v.still.is_some())?;
        Some(StillAnimation {
            duration: v.info.duration,
            fps: v.info.fps,
        })
    }

    pub fn to_project(&self, path: &Path) -> Project {
        let dir = path.parent().unwrap_or(Path::new(""));
        let source = self.media_path().map(|p| {
            // Relative when the media sits next to the project, so the pair can be moved.
            p.strip_prefix(dir)
                .unwrap_or(p)
                .to_string_lossy()
                .into_owned()
        });
        let video = self.video.as_ref();
        Project {
            name: self.project_name(),
            source,
            source_kind: match video {
                Some(v) if v.still.is_none() => SourceKind::Video,
                _ => SourceKind::Image,
            },
            settings: self.settings.clone(),
            timeline: video.map(|v| v.timeline.clone()).unwrap_or_default(),
            still_animation: self.still_animation(),
            ..Default::default()
        }
    }

    pub fn open_project_dialog(&mut self) {
        crate::files::Dialog::new()
            .filter("Progetto Dither Forge", &[EXTENSION])
            .directory(self.prefs.last_open_dir.as_ref())
            .open(OPEN_PROJECT);
    }

    pub fn open_project(&mut self, ctx: &egui::Context, path: &Path) {
        let project = match std::fs::read_to_string(path)
            .map_err(|e| e.to_string())
            .and_then(|s| Project::from_json(&s))
        {
            Ok(p) => p,
            Err(e) => {
                self.status = crate::trf!(
                    "Impossibile aprire il progetto {}: {e}",
                    "Can't open the project {}: {e}",
                    path.display()
                );
                return;
            }
        };
        log::info!("opening project {}", path.display());
        let name = project.name.clone();
        let missing = self.apply_project(ctx, project, path.parent().unwrap_or(Path::new("")));
        self.project_path = Some(path.to_path_buf());
        self.status = match missing {
            Some(m) => crate::trf!(
                "Progetto «{}» aperto, ma il file {} non si trova: aprilo di nuovo",
                "Project «{}» opened, but the file {} can't be found: open it again",
                name,
                m.display()
            ),
            None => crate::trf!("Progetto «{}» aperto", "Project «{}» opened", name),
        };
    }

    /// Load the media of `project` (paths relative to `dir`) with its settings and
    /// timeline. Returns the media file if it can't be found.
    pub fn apply_project(
        &mut self,
        ctx: &egui::Context,
        project: Project,
        dir: &Path,
    ) -> Option<PathBuf> {
        let media = project.source.as_deref().map(|s| resolve(dir, s));
        let missing = match &media {
            Some(m) if m.is_file() || crate::parse_canvas(m).is_some() => {
                self.load_image(ctx, m.clone());
                None
            }
            Some(m) => {
                // Don't leave the previous media under this project (a save would record it).
                self.close_media();
                Some(m.clone())
            }
            None => None,
        };
        self.apply_loaded(
            ctx,
            project.name,
            project.settings,
            project.timeline,
            project.still_animation,
        );
        missing
    }

    /// Settings and timeline from a project or an import, on the media already loaded.
    fn apply_loaded(
        &mut self,
        ctx: &egui::Context,
        name: String,
        settings: dither_core::Settings,
        timeline: dither_core::timeline::Timeline,
        still: Option<StillAnimation>,
    ) {
        self.settings = settings;
        self.preset_name = Some(name);
        self.selected_effect = None;
        let animated = still.is_some() || !timeline.tracks.is_empty();
        let is_clip = self.video.as_ref().is_some_and(|v| v.still.is_none());
        if animated && !is_clip && self.source.is_some() {
            let s = still.unwrap_or_default();
            self.animate_still(ctx, s.duration, s.fps);
        }
        if let Some(v) = self.video.as_mut() {
            if animated || v.still.is_none() {
                v.timeline = timeline;
            }
            v.seek_to = Some(0);
        }
        self.request();
    }

    pub fn import_external_dialog(&mut self) {
        crate::files::Dialog::new()
            .filter(
                t("Preset e progetti", "Presets and projects"),
                &[PRESET_EXT, PROJECT_EXT, "json"],
            )
            .filter("Preset", &[PRESET_EXT])
            .filter(
                t("Progetti (archivio zip)", "Projects (zip archive)"),
                &[PROJECT_EXT],
            )
            .directory(self.prefs.last_open_dir.as_ref())
            .open(IMPORT_EXTERNAL);
    }

    /// Import a preset (JSON) or a zipped project with its media from another app.
    pub fn import_external(&mut self, ctx: &egui::Context, path: &Path) {
        let result = if is_zip(path) {
            unpack_project(path)
                .and_then(|(json, root)| compat::import(&json).map(|imp| (imp, Some(root))))
        } else {
            std::fs::read_to_string(path)
                .map_err(|e| e.to_string())
                .and_then(|json| compat::import(&json))
                .map(|imp| (imp, None))
        };
        let (imported, root) = match result {
            Ok(r) => r,
            Err(e) => {
                self.status = crate::trf!(
                    "Impossibile importare {}: {e}",
                    "Can't import {}: {e}",
                    path.display()
                );
                return;
            }
        };
        log::info!(
            "imported external file {} ({} notes)",
            path.display(),
            imported.notes.len()
        );
        let Imported {
            name,
            settings,
            timeline,
            still_animation,
            media,
            notes,
        } = imported;
        let notes: Vec<String> = notes.iter().map(note_text).collect();
        if let (Some(root), Some(media)) = (&root, &media) {
            let m = root.join(media);
            if m.is_file() {
                self.load_image(ctx, m);
            }
        }
        self.apply_loaded(ctx, name.clone(), settings, timeline, still_animation);
        self.project_path = None;
        self.status = if notes.is_empty() {
            crate::trf!("Importato «{name}»", "Imported «{name}»")
        } else {
            crate::trf!(
                "Importato «{name}» ({} elementi adattati o non ancora disponibili)",
                "Imported «{name}» ({} items adapted or not available yet)",
                notes.len()
            )
        };
        if !notes.is_empty() {
            self.import_report = Some(ImportReport { name, notes });
        }
    }
}

fn resolve(dir: &Path, s: &str) -> PathBuf {
    let p = PathBuf::from(s);
    if p.is_absolute() {
        if !p.is_file() {
            // Moved together with the project: look next to it.
            if let Some(f) = p.file_name() {
                let near = dir.join(f);
                if near.is_file() {
                    return near;
                }
            }
        }
        p
    } else {
        dir.join(p)
    }
}

fn is_zip(path: &Path) -> bool {
    let mut magic = [0u8; 4];
    std::fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut magic))
        .is_ok()
        && magic == *b"PK\x03\x04"
}

/// Extract a zipped project archive into the app's data folder. Returns `project.json`
/// and the folder its media paths are relative to.
fn unpack_project(path: &Path) -> Result<(String, PathBuf), String> {
    const MAX_ENTRY: u64 = 1 << 30;
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file)
        .map_err(|e| crate::trf!("archivio non valido: {e}", "invalid archive: {e}"))?;
    let stem: String = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "progetto".into())
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let root = logging::data_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("imports")
        .join(stem);
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let mut json = None;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = entry.enclosed_name() else {
            continue;
        };
        if entry.is_dir() || entry.size() > MAX_ENTRY {
            continue;
        }
        if rel == Path::new("project.json") {
            let mut s = String::new();
            entry.read_to_string(&mut s).map_err(|e| e.to_string())?;
            json = Some(s);
        } else if rel.starts_with("media") {
            let out = root.join(&rel);
            if let Some(parent) = out.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let mut f = std::fs::File::create(&out).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut f).map_err(|e| e.to_string())?;
        }
    }
    json.map(|j| (j, root)).ok_or_else(|| {
        t(
            "project.json mancante nell'archivio",
            "project.json missing from the archive",
        )
        .into()
    })
}

/// An import note in the interface language.
fn note_text(n: &compat::Note) -> String {
    use compat::Note as N;
    if crate::i18n::is_en() {
        return n.to_string();
    }
    match n {
        N::SimpleModulation(s) => format!("«{s}» importato come modulazione di linee semplice"),
        N::UnknownAlgorithm(s) => {
            format!("algoritmo «{s}» non ancora disponibile: uso Floyd–Steinberg")
        }
        N::CustomShapes => "forme personalizzate: ricreale da immagine in Forme".into(),
        N::Subtexture => {
            "«Subtexture» usa una tessera immagine: scegli un motivo in Effetti → Sottotrama".into()
        }
        N::UnknownEffect(s) => format!("effetto «{s}» non ancora disponibile"),
        N::UnknownAnimation(s) => format!("animazione di «{s}» non ancora disponibile"),
        N::MultipleLayers => "scena con più livelli: uso solo il primo".into(),
    }
}

impl App {
    pub fn save_preset(&mut self) {
        crate::files::Dialog::new()
            .filter("Preset Dither Forge", &["json"])
            .file_name(format!(
                "{}.json",
                self.preset_name.as_deref().unwrap_or("preset")
            ))
            .save(SAVE_PRESET);
    }

    pub fn write_preset(&mut self, path: PathBuf) {
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let preset = Preset::new(name.clone(), self.settings.clone());
        self.status = match std::fs::write(&path, preset.to_json()) {
            Ok(()) => {
                self.preset_name = Some(name);
                crate::trf!("Preset salvato in {}", "Preset saved to {}", path.display())
            }
            Err(e) => crate::trf!(
                "Impossibile salvare il preset: {e}",
                "Can't save the preset: {e}"
            ),
        };
    }

    pub fn load_preset(&mut self) {
        crate::files::Dialog::new()
            .filter("Preset Dither Forge", &["json"])
            .open(LOAD_PRESET);
    }

    pub fn read_preset(&mut self, path: PathBuf) {
        let loaded = std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|s| Preset::from_json(&s));
        match loaded {
            Ok(p) => {
                self.status = crate::trf!("Preset «{}» caricato", "Preset «{}» loaded", p.name);
                self.settings = p.settings;
                self.preset_name = Some(p.name);
                self.selected_effect = None;
                self.request();
            }
            Err(e) => {
                self.status = crate::trf!(
                    "Impossibile caricare il preset {}: {e}",
                    "Can't load the preset {}: {e}",
                    path.display()
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn unpacks_a_project_archive() {
        let dir = std::env::temp_dir().join(format!("df-unpack-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("Prova Uno.{PROJECT_EXT}"));
        {
            let f = std::fs::File::create(&path).unwrap();
            let mut z = zip::ZipWriter::new(f);
            let o = zip::write::SimpleFileOptions::default();
            z.start_file("project.json", o).unwrap();
            z.write_all(b"{\"name\":\"x\"}").unwrap();
            z.start_file("media/a.png", o).unwrap();
            z.write_all(b"png").unwrap();
            z.start_file("../evil.txt", o).unwrap();
            z.write_all(b"no").unwrap();
            z.finish().unwrap();
        }
        assert!(is_zip(&path));
        let (json, root) = unpack_project(&path).unwrap();
        assert_eq!(json, "{\"name\":\"x\"}");
        assert_eq!(std::fs::read(root.join("media/a.png")).unwrap(), b"png");
        assert!(!root.parent().unwrap().join("evil.txt").exists());
        std::fs::remove_dir_all(&root).ok();
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn resolves_relative_and_moved_media() {
        let dir = std::env::temp_dir().join(format!("df-resolve-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("foto.png"), b"x").unwrap();
        assert_eq!(resolve(&dir, "foto.png"), dir.join("foto.png"));
        if cfg!(unix) {
            assert_eq!(resolve(&dir, "/non/esiste/foto.png"), dir.join("foto.png"));
        }
        std::fs::remove_dir_all(&dir).ok();
    }
}
