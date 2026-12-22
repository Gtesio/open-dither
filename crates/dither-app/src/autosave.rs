//! The work in progress, saved on its own shortly after each change and reopened at the
//! next start (Android can end the app at any time). One JSON file in the app's data
//! folder; the photo or video is referenced by path, as in a project.

use crate::i18n::t;
use crate::{logging, App};
use dither_core::project::Project;
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Wait this long after a change, so a burst of edits is one write.
const DELAY: Duration = Duration::from_millis(500);
/// Starts that may fail while reopening the same work before giving up on it.
const MAX_ATTEMPTS: u32 = 3;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
struct Session {
    project: Project,
    /// Where the project was last saved by hand.
    project_path: Option<PathBuf>,
    preset_name: Option<String>,
    light_tool: bool,
    /// Starts that tried to reopen this and have not shown it yet.
    attempts: u32,
}

#[derive(Default)]
pub struct Autosave {
    /// What the file holds, to notice changes.
    saved: Option<Session>,
    /// When the change waiting to be written was noticed.
    changed: Option<Instant>,
    /// Work was reopened and has not been rendered yet: keep its file as it is.
    unproven: bool,
}

/// `MainActivity.cleanPicked` reads this file too, to keep the photo it names.
fn path() -> Option<PathBuf> {
    logging::data_dir().map(|d| d.join("session.json"))
}

fn read(path: &Path) -> Option<Session> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text)
        .map_err(|e| log::warn!("unreadable session {}: {e}", path.display()))
        .ok()
}

/// Through a temporary file, so ending the app halfway leaves the previous one.
fn write(path: &Path, s: &Session) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_string(s)?)?;
    std::fs::rename(&tmp, path)
}

/// The session to reopen, with this start counted as an attempt on disk.
fn begin(path: &Path) -> Option<Session> {
    let mut s = read(path)?;
    s.attempts += 1;
    if s.attempts > MAX_ATTEMPTS {
        log::warn!("the last work never finished reopening: starting empty");
        let _ = std::fs::remove_file(path);
        return None;
    }
    if let Err(e) = write(path, &s) {
        log::warn!("could not update the session: {e}");
    }
    Some(s)
}

impl App {
    fn session(&self) -> Session {
        Session {
            project: self.to_project(Path::new("")),
            project_path: self.project_path.clone(),
            preset_name: self.preset_name.clone(),
            light_tool: self.light_focus,
            attempts: 0,
        }
    }

    /// Reopen the work of the last run, if any.
    pub fn restore_session(&mut self, ctx: &egui::Context) {
        if !self.prefs.reopen_last {
            return;
        }
        let Some(s) = path().and_then(|p| begin(&p)) else {
            return;
        };
        log::info!("reopening the last work");
        let missing = self.apply_project(ctx, s.project, Path::new(""));
        self.project_path = s.project_path;
        self.preset_name = s.preset_name;
        self.light_focus = s.light_tool;
        self.history.reset_to(&self.settings);
        self.autosave.unproven = self.media_path().is_some();
        self.status = match missing {
            Some(m) => crate::trf!(
                "Il file dell'ultimo lavoro non si trova più: {}",
                "The file of your last work can't be found: {}",
                m.display()
            ),
            None if self.media_path().is_some() => {
                t("Ripreso l'ultimo lavoro", "Picked up where you left off").into()
            }
            None => return,
        };
    }

    /// Called every frame: writes the session once a change has settled.
    pub fn autosave(&mut self, ctx: &egui::Context) {
        if self.autosave.unproven {
            if self.shown_generation == 0 {
                return;
            }
            self.autosave.unproven = false;
        }
        // A thumbnail preview in the algorithm browser is not a change yet.
        if ctx.input(|i| i.pointer.any_down()) || self.algo.hover_restore.is_some() {
            return;
        }
        if self
            .autosave
            .saved
            .as_ref()
            .is_some_and(|s| self.matches(s))
        {
            self.autosave.changed = None;
            return;
        }
        let since = *self.autosave.changed.get_or_insert_with(Instant::now);
        if let Some(wait) = DELAY.checked_sub(since.elapsed()) {
            ctx.request_repaint_after(wait);
            return;
        }
        self.autosave.changed = None;
        let session = self.session();
        if let Some(p) = path() {
            if let Err(e) = write(&p, &session) {
                log::warn!("could not save the session to {}: {e}", p.display());
            }
        }
        self.autosave.saved = Some(session);
    }

    /// Nothing changed since `s` (checked every frame, so without copying anything).
    fn matches(&self, s: &Session) -> bool {
        let p = &s.project;
        let source = self.media_path().map(Path::to_string_lossy);
        let timeline = match &self.video {
            Some(v) => v.timeline == p.timeline,
            None => p.timeline.tracks.is_empty(),
        };
        self.settings == p.settings
            && timeline
            && source.as_deref() == p.source.as_deref()
            && self.still_animation() == p.still_animation
            && self.project_path == s.project_path
            && self.preset_name == s.preset_name
            && self.light_focus == s.light_tool
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_work_and_gives_up_on_one_that_never_opens() {
        let dir = std::env::temp_dir().join(format!("df-session-{}", std::process::id()));
        let file = dir.join("session.json");
        let mut s = Session {
            light_tool: true,
            ..Default::default()
        };
        s.project.source = Some("/foto/uno.png".into());
        s.project.settings.scale = 3;
        write(&file, &s).unwrap();
        for n in 1..=MAX_ATTEMPTS {
            let back = begin(&file).unwrap();
            assert_eq!(back.attempts, n);
            assert_eq!(back.project.source, s.project.source);
            assert_eq!(back.project.settings.scale, 3);
            assert!(back.light_tool);
        }
        assert!(begin(&file).is_none());
        assert!(!file.exists());
        std::fs::write(&file, "{\"project\":").unwrap();
        assert!(begin(&file).is_none());
        std::fs::remove_dir_all(&dir).ok();
    }
}
