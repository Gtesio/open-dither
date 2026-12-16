//! Background processing so the UI never blocks on a slow dither.

use dither_core::timeline::Timeline;
use dither_core::{Image, Settings};
use std::panic::AssertUnwindSafe;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

pub struct Job {
    pub generation: u64,
    pub source: Arc<Image>,
    pub settings: Settings,
    /// Video only: temporal effects for this frame number.
    pub temporal: Option<(Arc<Timeline>, u32)>,
}

pub struct Done {
    pub generation: u64,
    /// Err if processing panicked (a crash report has been written by the panic hook).
    pub image: Result<Image, String>,
    pub millis: u128,
}

/// One worker thread. Requests are coalesced: if several arrive while it is busy,
/// only the newest is processed. A panic while processing is caught and reported, so
/// the worker keeps running.
pub struct Worker {
    tx: Sender<Job>,
    rx: Receiver<Done>,
}

impl Worker {
    pub fn spawn(ctx: eframe::egui::Context) -> Self {
        let (job_tx, job_rx) = channel::<Job>();
        let (done_tx, done_rx) = channel::<Done>();
        std::thread::Builder::new()
            .name("dither-worker".into())
            .spawn(move || {
                while let Ok(mut job) = job_rx.recv() {
                    while let Ok(newer) = job_rx.try_recv() {
                        job = newer;
                    }
                    let start = std::time::Instant::now();
                    let result =
                        std::panic::catch_unwind(AssertUnwindSafe(|| match &job.temporal {
                            Some((tl, frame)) => {
                                tl.process_frame(&job.source, &job.settings, *frame)
                            }
                            None => dither_core::process(&job.source, &job.settings),
                        }));
                    let image = result.map_err(|_| {
                        log::error!("rendering panicked with settings: {:?}", job.settings);
                        "rendering crashed (a crash report was saved)".to_string()
                    });
                    let done = Done {
                        generation: job.generation,
                        image,
                        millis: start.elapsed().as_millis(),
                    };
                    if done_tx.send(done).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            })
            .expect("spawn worker thread");
        Self {
            tx: job_tx,
            rx: done_rx,
        }
    }

    pub fn submit(&self, job: Job) {
        let _ = self.tx.send(job);
    }

    /// The newest finished result, if any.
    pub fn poll(&self) -> Option<Done> {
        self.rx.try_iter().last()
    }
}
