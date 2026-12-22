//! Android glue: start-up, the system file picker and the soft keyboard. The Java side
//! is `MainActivity` in `android/` (a `NativeActivity`); we call its methods over JNI.
//!
//! Files: opening goes through the system picker; the activity copies what was
//! picked into the app's private storage and answers with real paths, so the rest of the app
//! keeps working on paths. Saving needs no picker: files go to the shared folders
//! (Pictures, Movies or Documents, under «Dither Forge»), which Android 11+ lets an
//! app write without permissions (Android 8–10 ask for storage access at start).

use crate::files::{self, Dialog, Key, Kind};
use android_activity::AndroidApp;
use eframe::UserEvent;
use jni::objects::{JObject, JString, JValue};
use jni::{JNIEnv, JavaVM};
use std::ffi::{c_char, c_int, CString};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, DeviceId, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::platform::android::EventLoopBuilderExtAndroid as _;
use winit::window::WindowId;

static APP: OnceLock<AndroidApp> = OnceLock::new();
/// A picker is open: poll the activity for its answer.
static WAITING: AtomicBool = AtomicBool::new(false);
static KEYBOARD: AtomicBool = AtomicBool::new(false);

/// Folder name inside the shared Pictures/Movies/Documents folders.
const FOLDER: &str = "Dither Forge";

pub fn run(app: AndroidApp) {
    install_logcat_panic_hook();
    let _ = APP.set(app.clone());
    if let Some(dir) = app.internal_data_path() {
        crate::logging::set_base_dir(dir);
    }
    // std::env::temp_dir() reads TMPDIR; Android's default (/data/local/tmp) is not ours.
    if let Some(dir) = call_string("cacheDir", "()Ljava/lang/String;", &[]) {
        std::env::set_var("TMPDIR", dir);
    }
    if let Some(dir) = call_string("nativeLibDir", "()Ljava/lang/String;", &[]) {
        // ffmpeg/ffprobe ship as lib*.so executables in the APK (see video_io::tool).
        std::env::set_var("DITHER_FORGE_FFMPEG", dir);
    }
    let video = crate::video_io::available();
    logcat(4, &format!("start; ffmpeg available: {video}"));
    let options = eframe::NativeOptions {
        android_app: Some(app),
        ..Default::default()
    };
    match crate::run(options, None) {
        Ok(()) => logcat(5, "the event loop ended"),
        Err(e) => logcat(6, &format!("eframe: {e}")),
    }
}

/// `eframe::run_native`, but window events that come before the window are dropped: eframe
/// takes them as a sign that the app is closing and ends. winit sends one when the device
/// configuration changes while the app starts.
pub fn run_native(
    name: &str,
    mut options: eframe::NativeOptions,
    creator: eframe::AppCreator<'_>,
) -> eframe::Result {
    let mut builder = EventLoop::<UserEvent>::with_user_event();
    if let Some(app) = options.android_app.take() {
        builder.with_android_app(app);
    }
    let event_loop = builder.build()?;
    let mut app = AfterWindow {
        app: eframe::create_native(name, options, creator, &event_loop),
        window: false,
    };
    Ok(event_loop.run_app(&mut app)?)
}

struct AfterWindow<'a> {
    app: eframe::EframeWinitApplication<'a>,
    /// The first window has been created.
    window: bool,
}

impl ApplicationHandler<UserEvent> for AfterWindow<'_> {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        self.window = true;
        self.app.resumed(el);
    }

    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if self.window {
            self.app.window_event(el, id, event);
        } else {
            logcat(4, &format!("before the window, ignored: {event:?}"));
        }
    }

    fn new_events(&mut self, el: &ActiveEventLoop, cause: StartCause) {
        self.app.new_events(el, cause);
    }

    fn user_event(&mut self, el: &ActiveEventLoop, event: UserEvent) {
        self.app.user_event(el, event);
    }

    fn device_event(&mut self, el: &ActiveEventLoop, id: DeviceId, event: DeviceEvent) {
        self.app.device_event(el, id, event);
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        self.app.about_to_wait(el);
    }

    fn suspended(&mut self, el: &ActiveEventLoop) {
        self.app.suspended(el);
    }

    fn exiting(&mut self, el: &ActiveEventLoop) {
        self.app.exiting(el);
    }

    fn memory_warning(&mut self, el: &ActiveEventLoop) {
        self.app.memory_warning(el);
    }
}

/// Space taken by the system bars and display cutout, in points.
/// (keyboard included, so fields stay above it).
pub fn insets(ctx: &eframe::egui::Context) -> [f32; 4] {
    let px = call_string("insets", "()Ljava/lang/String;", &[]).unwrap_or_default();
    let mut out = [0.0; 4];
    for (o, v) in out.iter_mut().zip(px.split(',')) {
        *o = v.trim().parse::<f32>().unwrap_or(0.0) / ctx.pixels_per_point();
    }
    out
}

/// Called every frame: collects picker answers and shows/hides the soft keyboard.
pub fn tick(ctx: &eframe::egui::Context) {
    if WAITING.load(Ordering::Relaxed) {
        if let Some(answer) = call_string("pollPicked", "()Ljava/lang/String;", &[]) {
            WAITING.store(false, Ordering::Relaxed);
            let mut lines = answer.lines();
            if let Some(key) = lines.next().and_then(|k| k.parse::<i64>().ok()) {
                files::answer(key as Key, lines.map(PathBuf::from).collect());
            }
        } else {
            // The picker answers from another thread: look again shortly.
            ctx.request_repaint_after(std::time::Duration::from_millis(150));
        }
    }
    let want = ctx.output(|o| o.ime.is_some());
    // Back hides the keyboard without leaving the field: a tap brings it back.
    let again = want && ctx.input(|i| i.pointer.any_click());
    if KEYBOARD.swap(want, Ordering::Relaxed) != want || again {
        if let Some(app) = APP.get() {
            if want {
                app.show_soft_input(true);
            } else {
                app.hide_soft_input(false);
            }
        }
    }
}

/// Leave the app without closing it (Back with nothing left to close).
pub fn to_background() {
    with_env(|env, activity| {
        env.call_method(activity, "toBackground", "()V", &[])?;
        Ok(())
    });
}

/// Open the system share sheet for an exported file.
pub fn share(path: &Path) {
    let path = path.display().to_string();
    with_env(|env, activity| {
        let p = env.new_string(path)?;
        env.call_method(
            activity,
            "shareFile",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&p)],
        )?;
        Ok(())
    });
}

/// The `files` backend: the system picker to open, shared folders to save.
pub fn ask(key: Key, kind: Kind, d: Dialog) {
    match kind {
        Kind::Open | Kind::OpenMany | Kind::Folder => {
            let mimes = mime_types(&d);
            let ok = with_env(|env, activity| {
                let mimes = env.new_string(mimes.join(","))?;
                env.call_method(
                    activity,
                    "pickFiles",
                    "(JLjava/lang/String;ZZ)V",
                    &[
                        JValue::Long(key as i64),
                        JValue::Object(&mimes),
                        JValue::Bool((kind == Kind::OpenMany).into()),
                        JValue::Bool((kind == Kind::Folder).into()),
                    ],
                )?;
                Ok(())
            });
            WAITING.store(ok.is_some(), Ordering::Relaxed);
        }
        Kind::Save => {
            let name = d.file_name.clone().unwrap_or_else(|| "dither-forge".into());
            let ext = Path::new(&name)
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .or_else(|| d.filters.first().and_then(|f| f.1.first().cloned()))
                .unwrap_or_default();
            if let Some(dir) = shared_folder(shared_kind(&ext)) {
                files::answer(key, vec![unique(&dir, &name)]);
            }
        }
        Kind::OutputFolder => {
            let name = d.file_name.clone().unwrap_or_else(|| "Batch".into());
            if let Some(dir) = shared_folder("Pictures") {
                let out = unique(&dir, &name);
                let _ = std::fs::create_dir_all(&out);
                files::answer(key, vec![out]);
            }
        }
    }
}

/// Where a new file of this type goes: pictures, videos or documents.
fn shared_kind(ext: &str) -> &'static str {
    match ext {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "tif" | "tiff" | "svg" => "Pictures",
        e if crate::video_io::VIDEO_EXTS.contains(&e) => "Movies",
        _ => "Documents",
    }
}

/// `<shared folder>/Dither Forge`, created if needed.
fn shared_folder(kind: &str) -> Option<PathBuf> {
    let kind_arg = kind.to_string();
    let root = with_env(|env, activity| {
        let k = env.new_string(kind_arg)?;
        let r = env
            .call_method(
                activity,
                "sharedDir",
                "(Ljava/lang/String;)Ljava/lang/String;",
                &[JValue::Object(&k)],
            )?
            .l()?;
        string(env, r)
    })
    .flatten()?;
    let dir = PathBuf::from(root).join(FOLDER);
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

/// `dir/name`, or `dir/name-2` and so on when it exists.
fn unique(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let p = Path::new(name);
    let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned());
    let stem = stem.unwrap_or_else(|| name.to_string());
    let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy()));
    let ext = ext.unwrap_or_default();
    (2..)
        .map(|n| dir.join(format!("{stem}-{n}{ext}")))
        .find(|p| !p.exists())
        .unwrap_or(first)
}

/// MIME types for the picker. Our own formats (.json, .dforge, .cube…) have none,
/// so any of them in the filters opens the picker on every file.
fn mime_types(d: &Dialog) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for ext in d.filters.iter().flat_map(|f| &f.1) {
        let m = match ext.as_str() {
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "tif" | "tiff" => "image/*",
            e if crate::video_io::VIDEO_EXTS.contains(&e) => "video/*",
            _ => return vec!["*/*".into()],
        };
        if !out.iter().any(|o| o == m) {
            out.push(m.into());
        }
    }
    if out.is_empty() {
        out.push("*/*".into());
    }
    out
}

// --- JNI ---------------------------------------------------------------------------

/// Run `f` with a JNI environment and the activity object.
fn with_env<R>(f: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<R>) -> Option<R> {
    let app = APP.get()?;
    // SAFETY: the pointers come from android-activity and live as long as the app.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) }.ok()?;
    let mut env = vm.attach_current_thread_permanently().ok()?;
    let activity = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
    let r = f(&mut env, &activity);
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_describe();
        let _ = env.exception_clear();
    }
    r.map_err(|e| log::warn!("JNI: {e}")).ok()
}

fn string(env: &mut JNIEnv, obj: JObject) -> jni::errors::Result<Option<String>> {
    if obj.is_null() {
        return Ok(None);
    }
    let s = JString::from(obj);
    let out: String = env.get_string(&s)?.into();
    Ok(Some(out))
}

fn call_string(name: &str, sig: &str, args: &[JValue]) -> Option<String> {
    with_env(|env, activity| {
        let r = env.call_method(activity, name, sig, args)?.l()?;
        string(env, r)
    })
    .flatten()
}

// --- logcat --------------------------------------------------------------------------

#[link(name = "log")]
extern "C" {
    fn __android_log_write(prio: c_int, tag: *const c_char, text: *const c_char) -> c_int;
}

/// Write to logcat (priority 4 = info, 6 = error), for `adb logcat -s DitherForge`.
pub fn logcat(prio: c_int, msg: &str) {
    let tag = c"DitherForge";
    if let Ok(text) = CString::new(msg.replace('\0', " ")) {
        // SAFETY: both strings are valid and NUL-terminated.
        unsafe { __android_log_write(prio, tag.as_ptr(), text.as_ptr()) };
    }
}

/// Panics also go to logcat (the crash report file is in the app's private folder).
fn install_logcat_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        logcat(6, &format!("panic: {info}"));
        previous(info);
    }));
}
