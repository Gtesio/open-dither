//! File pickers. On desktop they are native dialogs that answer at once; on Android
//! the system picker answers a few frames later. So a caller asks with a key
//! ([`Dialog::open`] and friends) and collects the answer with [`take`] on the same
//! or a later frame: immediate-mode code that runs every frame needs no other change.

use eframe::egui;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock, PoisonError};

/// Picker answers by key: the hash of any value (a `&str` constant or a widget `Id`).
pub type Key = u64;

fn key_of(key: impl Hash) -> Key {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut h);
    h.finish()
}

static ANSWERS: Mutex<Option<HashMap<Key, Vec<PathBuf>>>> = Mutex::new(None);
static CTX: OnceLock<egui::Context> = OnceLock::new();

/// Lets an answer wake the UI so it is collected without waiting for input.
pub fn init(ctx: &egui::Context) {
    let _ = CTX.set(ctx.clone());
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Open,
    OpenMany,
    Save,
    Folder,
    OutputFolder,
}

/// What to ask: filters, suggested name and starting folder.
#[derive(Clone, Debug, Default)]
pub struct Dialog {
    pub filters: Vec<(String, Vec<String>)>,
    pub file_name: Option<String>,
    pub dir: Option<PathBuf>,
}

impl Dialog {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn filter(mut self, name: &str, exts: &[&str]) -> Self {
        self.filters
            .push((name.into(), exts.iter().map(|e| e.to_string()).collect()));
        self
    }

    pub fn file_name(mut self, name: impl Into<String>) -> Self {
        self.file_name = Some(name.into());
        self
    }

    pub fn directory(mut self, dir: Option<&PathBuf>) -> Self {
        self.dir = dir.cloned();
        self
    }

    /// Ask for one existing file.
    pub fn open(self, key: impl Hash) {
        platform::ask(key_of(key), Kind::Open, self);
    }

    /// Ask for one or more existing files.
    pub fn open_many(self, key: impl Hash) {
        platform::ask(key_of(key), Kind::OpenMany, self);
    }

    /// Ask where to write a new file.
    pub fn save(self, key: impl Hash) {
        platform::ask(key_of(key), Kind::Save, self);
    }

    /// Ask for a folder to read from.
    pub fn folder(self, key: impl Hash) {
        platform::ask(key_of(key), Kind::Folder, self);
    }

    /// Ask for a folder to write into (on Android, one named like `file_name` in
    /// the shared Pictures folder).
    pub fn output_folder(self, key: impl Hash) {
        platform::ask(key_of(key), Kind::OutputFolder, self);
    }
}

/// Store the answer to `key` (called by the platform backend).
pub(crate) fn answer(key: Key, paths: Vec<PathBuf>) {
    if paths.is_empty() {
        return;
    }
    let mut map = ANSWERS.lock().unwrap_or_else(PoisonError::into_inner);
    map.get_or_insert_with(HashMap::new).insert(key, paths);
    if let Some(ctx) = CTX.get() {
        ctx.request_repaint();
    }
}

/// The files picked for `key`, once the picker has answered.
pub fn take_all(key: impl Hash) -> Option<Vec<PathBuf>> {
    let mut map = ANSWERS.lock().unwrap_or_else(PoisonError::into_inner);
    map.as_mut()?.remove(&key_of(key))
}

/// The first file picked for `key`, once the picker has answered.
pub fn take(key: impl Hash) -> Option<PathBuf> {
    take_all(key)?.into_iter().next()
}

#[cfg(not(target_os = "android"))]
mod platform {
    use super::{answer, Dialog, Key, Kind};

    pub fn ask(key: Key, kind: Kind, d: Dialog) {
        let mut r = rfd::FileDialog::new();
        for (name, exts) in &d.filters {
            r = r.add_filter(name, exts);
        }
        if let Some(n) = &d.file_name {
            r = r.set_file_name(n);
        }
        if let Some(dir) = &d.dir {
            r = r.set_directory(dir);
        }
        let picked = match kind {
            Kind::Open => r.pick_file().into_iter().collect(),
            Kind::OpenMany => r.pick_files().unwrap_or_default(),
            Kind::Save => r.save_file().into_iter().collect(),
            Kind::Folder | Kind::OutputFolder => r.pick_folder().into_iter().collect(),
        };
        answer(key, picked);
    }
}

#[cfg(target_os = "android")]
mod platform {
    pub use crate::android::ask;
}
