//! Preview frames dithered ahead of time and kept in memory, so playback runs at the
//! clip's real speed once each frame has been rendered. Export never uses them.

use crate::video_io::{Stream, VideoInfo};
use dither_core::timeline::Timeline;
use dither_core::{Image, Settings};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// One cached frame: the decoded source (for the Original/Split views) and its result.
#[derive(Clone)]
pub struct Entry {
    pub original: Arc<Image>,
    pub result: Arc<Image>,
}

/// What the frames are rendered from.
pub enum Input {
    /// A clip, decoded at `size` (the preview size).
    Video { path: PathBuf, size: (u32, u32) },
    /// An animated still: `preview` is shown, `render` is processed (the full image for
    /// ASCII, which needs real pixels, otherwise the preview).
    Still {
        preview: Arc<Image>,
        render: Arc<Image>,
    },
}

pub struct Job {
    pub input: Input,
    pub info: VideoInfo,
    /// Preview settings (already scaled for the reduced size).
    pub settings: Settings,
    pub timeline: Timeline,
    /// Rendering starts here, then wraps around to the start.
    pub first: u32,
    pub budget_bytes: usize,
}

#[derive(Default)]
struct Shared {
    frames: Vec<Option<Entry>>,
    ready: u32,
    /// The memory budget ran out before every frame was rendered.
    full: bool,
    finished: bool,
}

/// A cache being filled by a background thread. Dropping it stops the thread.
pub struct Cache {
    /// Identifies the inputs the frames were rendered with.
    pub key: u64,
    shared: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
}

impl Cache {
    pub fn start(key: u64, job: Job, ctx: eframe::egui::Context) -> Self {
        let shared = Arc::new(Mutex::new(Shared {
            frames: vec![None; job.info.frames as usize],
            ..Default::default()
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let (s, st) = (shared.clone(), stop.clone());
        std::thread::Builder::new()
            .name("preview-cache".into())
            .spawn(move || {
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    fill(&job, &s, &st, &ctx)
                }));
                if r.is_err() {
                    log::error!("preview cache thread panicked");
                }
                s.lock().unwrap().finished = true;
                ctx.request_repaint();
            })
            .expect("spawn preview cache thread");
        Self { key, shared, stop }
    }

    pub fn get(&self, frame: u32) -> Option<Entry> {
        self.shared
            .lock()
            .unwrap()
            .frames
            .get(frame as usize)
            .cloned()
            .flatten()
    }

    /// Which frames are ready, for the timeline strip.
    pub fn ready_mask(&self) -> Vec<bool> {
        let g = self.shared.lock().unwrap();
        g.frames.iter().map(Option::is_some).collect()
    }

    /// (ready, total, budget ran out, thread finished)
    pub fn status(&self) -> (u32, u32, bool, bool) {
        let g = self.shared.lock().unwrap();
        (g.ready, g.frames.len() as u32, g.full, g.finished)
    }
}

impl Drop for Cache {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn fill(job: &Job, shared: &Mutex<Shared>, stop: &AtomicBool, ctx: &eframe::egui::Context) {
    let n = job.info.frames;
    let first = job.first.min(n.saturating_sub(1));
    let mut used = 0usize;
    // Returns false to stop.
    let mut put = |i: u32, original: Arc<Image>, render: &Image, shared_original: bool| {
        if stop.load(Ordering::Relaxed) {
            return false;
        }
        let result = job.timeline.process_frame(render, &job.settings, i);
        let mut bytes = result.pixels().len() * 4;
        if !shared_original {
            bytes += original.pixels().len() * 4;
        }
        let mut g = shared.lock().unwrap();
        if used + bytes > job.budget_bytes {
            g.full = true;
            return false;
        }
        used += bytes;
        if let Some(slot) = g.frames.get_mut(i as usize) {
            if slot.is_none() {
                g.ready += 1;
            }
            g.frames[i as usize] = Some(Entry {
                original,
                result: Arc::new(result),
            });
        }
        drop(g);
        ctx.request_repaint();
        true
    };
    match &job.input {
        Input::Still { preview, render } => {
            for i in (first..n).chain(0..first) {
                if !put(i, preview.clone(), render, true) {
                    return;
                }
            }
        }
        Input::Video { path, size } => {
            for (from, to) in [(first, n), (0, first)] {
                if from >= to {
                    continue;
                }
                let Ok(stream) = Stream::start(path, &job.info, from, *size, 2) else {
                    return;
                };
                for (i, img) in stream.rx.iter() {
                    if i >= to {
                        break;
                    }
                    let img = Arc::new(img);
                    if !put(i, img.clone(), &img, false) {
                        return;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait(c: &Cache) -> (u32, u32, bool, bool) {
        for _ in 0..500 {
            let s = c.status();
            if s.3 {
                return s;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("cache did not finish");
    }

    fn job(input: Input, info: VideoInfo, budget_bytes: usize) -> Job {
        Job {
            input,
            info,
            settings: Settings::default(),
            timeline: Timeline::default(),
            first: 3,
            budget_bytes,
        }
    }

    #[test]
    fn caches_every_frame_matching_live_render() {
        let img = Arc::new(Image::new(20, 10, [120, 60, 200, 255]));
        let info = VideoInfo::still(20, 10, 1.0, 8.0);
        let input = Input::Still {
            preview: img.clone(),
            render: img.clone(),
        };
        let c = Cache::start(1, job(input, info, usize::MAX), Default::default());
        assert_eq!(wait(&c), (8, 8, false, true));
        let e = c.get(5).unwrap();
        let live = Timeline::default().process_frame(&img, &Settings::default(), 5);
        assert_eq!(e.result.pixels(), live.pixels());
        assert!(Arc::ptr_eq(&e.original, &img));
    }

    #[test]
    fn stops_at_the_memory_budget() {
        let img = Arc::new(Image::new(10, 10, [0, 0, 0, 255]));
        let info = VideoInfo::still(10, 10, 1.0, 10.0);
        let input = Input::Still {
            preview: img.clone(),
            render: img,
        };
        // Room for 4 results of 400 bytes; starts at frame 3.
        let c = Cache::start(1, job(input, info, 1700), Default::default());
        let (ready, total, full, _) = wait(&c);
        assert_eq!((ready, total, full), (4, 10, true));
        assert!(c.get(3).is_some() && c.get(6).is_some() && c.get(7).is_none());
    }

    #[test]
    fn caches_a_video_clip() {
        if !crate::video_io::available() {
            eprintln!("ffmpeg not available, skipping");
            return;
        }
        let dir = std::env::temp_dir().join(format!("dither-forge-cache-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let clip = dir.join("clip.mp4");
        let ok = std::process::Command::new(crate::video_io::tool("ffmpeg"))
            .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
            .args([
                "testsrc2=size=64x48:rate=10",
                "-t",
                "1",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(&clip)
            .status()
            .unwrap();
        assert!(ok.success());
        let info = crate::video_io::probe(&clip).unwrap();
        let input = Input::Video {
            path: clip,
            size: (32, 24),
        };
        let c = Cache::start(1, job(input, info.clone(), usize::MAX), Default::default());
        let (ready, total, full, _) = wait(&c);
        assert!(!full);
        assert_eq!(total, info.frames);
        assert!(ready + 1 >= total, "{ready}/{total}");
        assert_eq!(c.get(0).unwrap().result.width(), 32);
        std::fs::remove_dir_all(&dir).ok();
    }
}
