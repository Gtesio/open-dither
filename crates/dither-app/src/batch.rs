//! Batch processing of a folder on a background thread.

use dither_core::io::{batch, list_images, BatchFormat};
use dither_core::Settings;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
    pub current: String,
    pub finished: bool,
    pub ok: usize,
    pub errors: Vec<String>,
    /// One entry per input file: (name, status).
    pub files: Vec<(String, FileState)>,
}

#[derive(Clone, PartialEq)]
pub enum FileState {
    Waiting,
    Running,
    Done,
    Failed(String),
    Skipped,
}

pub struct BatchJob {
    pub progress: Arc<Mutex<Progress>>,
    cancel: Arc<AtomicBool>,
}

impl BatchJob {
    pub fn start(
        ctx: eframe::egui::Context,
        input_dir: PathBuf,
        output_dir: PathBuf,
        settings: Settings,
        format: BatchFormat,
    ) -> Result<Self, String> {
        let inputs = list_images(&input_dir).map_err(|e| e.to_string())?;
        if inputs.is_empty() {
            return Err(format!("no PNG or JPG files in {}", input_dir.display()));
        }
        log::info!(
            "batch: {} files from {} to {}",
            inputs.len(),
            input_dir.display(),
            output_dir.display()
        );
        let progress = Arc::new(Mutex::new(Progress {
            total: inputs.len(),
            files: inputs
                .iter()
                .map(|p| (file_name(p), FileState::Waiting))
                .collect(),
            ..Default::default()
        }));
        let cancel = Arc::new(AtomicBool::new(false));
        let (p, c) = (progress.clone(), cancel.clone());
        std::thread::Builder::new()
            .name("dither-batch".into())
            .spawn(move || {
                let results = batch(
                    &inputs,
                    &output_dir,
                    &settings,
                    format,
                    |done, total, path| {
                        let mut g = p.lock().unwrap_or_else(|e| e.into_inner());
                        g.done = done;
                        g.total = total;
                        g.current = file_name(path);
                        if let Some(f) = g.files.get_mut(done) {
                            f.1 = FileState::Running;
                        }
                        ctx.request_repaint();
                        !c.load(Ordering::Relaxed)
                    },
                );
                let mut g = p.lock().unwrap_or_else(|e| e.into_inner());
                g.ok = results.iter().filter(|r| r.1.is_ok()).count();
                g.errors = results
                    .iter()
                    .filter_map(|(path, r)| {
                        r.as_ref().err().map(|e| format!("{}: {e}", path.display()))
                    })
                    .collect();
                let mut states = results.iter().map(|(_, r)| match r {
                    Ok(_) => FileState::Done,
                    Err(e) => FileState::Failed(e.clone()),
                });
                for f in &mut g.files {
                    f.1 = states.next().unwrap_or(FileState::Skipped);
                }
                g.finished = true;
                ctx.request_repaint();
            })
            .map_err(|e| e.to_string())?;
        Ok(Self { progress, cancel })
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

fn file_name(path: &std::path::Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}
