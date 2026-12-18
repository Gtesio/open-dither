//! Optional file logging and always-on crash reports.
//!
//! * Logging is off unless enabled in Settings, with `--log`, or with the
//!   `DITHER_FORGE_LOG` environment variable (`error`, `warn`, `info`, `debug`, `trace`).
//!   Logs go to `<data dir>/logs/dither-forge.log`, rotated at 5 MB (3 old files kept).
//! * A panic hook always writes `<data dir>/crashes/crash-<time>.txt` with the message,
//!   location, backtrace, version and OS, plus the tail of the log if logging was on.
//!   The app shows a notice on the next start.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024;
const KEEP_OLD: usize = 3;

/// Base folder set by the platform at start (Android: the app's private storage).
static BASE_DIR: OnceLock<PathBuf> = OnceLock::new();

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn set_base_dir(dir: PathBuf) {
    let _ = BASE_DIR.set(dir);
}

pub fn data_dir() -> Option<PathBuf> {
    match BASE_DIR.get() {
        Some(b) => Some(b.join("data")),
        None => system_dir(false),
    }
}

pub fn config_dir() -> Option<PathBuf> {
    match BASE_DIR.get() {
        Some(b) => Some(b.join("config")),
        None => system_dir(true),
    }
}

/// The platform's standard data or config folder.
#[cfg(not(target_os = "android"))]
fn system_dir(config: bool) -> Option<PathBuf> {
    let d = directories::ProjectDirs::from("", "", "dither-forge")?;
    Some(if config { d.config_dir() } else { d.data_dir() }.to_path_buf())
}

#[cfg(target_os = "android")]
fn system_dir(_config: bool) -> Option<PathBuf> {
    None
}

pub fn log_dir() -> Option<PathBuf> {
    data_dir().map(|d| d.join("logs"))
}

pub fn crash_dir() -> Option<PathBuf> {
    data_dir().map(|d| d.join("crashes"))
}

struct FileLogger {
    path: PathBuf,
    file: Mutex<Option<File>>,
}

static LOGGER: OnceLock<FileLogger> = OnceLock::new();

impl log::Log for FileLogger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::max_level()
    }

    fn log(&self, record: &log::Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        // Keep third-party crates quiet below warnings.
        let ours = record.target().starts_with("dither");
        if !ours && record.level() > log::Level::Warn {
            return;
        }
        let line = format!(
            "{} {:<5} [{}] {}\n",
            timestamp(),
            record.level(),
            std::thread::current().name().unwrap_or("?"),
            record.args()
        );
        let mut guard = self.file.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(f) = guard.as_mut() {
            let _ = f.write_all(line.as_bytes());
            if f.metadata().map(|m| m.len()).unwrap_or(0) > MAX_LOG_BYTES {
                *guard = None;
                rotate(&self.path);
                *guard = open_append(&self.path);
            }
        }
    }

    fn flush(&self) {
        if let Some(f) = self.file.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            let _ = f.flush();
        }
    }
}

fn open_append(path: &Path) -> Option<File> {
    OpenOptions::new().create(true).append(true).open(path).ok()
}

fn rotate(path: &Path) {
    for i in (1..KEEP_OLD).rev() {
        let _ = std::fs::rename(
            path.with_extension(format!("log.{i}")),
            path.with_extension(format!("log.{}", i + 1)),
        );
    }
    let _ = std::fs::rename(path, path.with_extension("log.1"));
}

/// Install the logger (once) and set the level. `None` turns logging off.
pub fn set_level(level: Option<log::LevelFilter>) -> Result<(), String> {
    let level = level.unwrap_or(log::LevelFilter::Off);
    if LOGGER.get().is_none() && level != log::LevelFilter::Off {
        let dir = log_dir().ok_or("no data folder on this system")?;
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join("dither-forge.log");
        let file = open_append(&path).ok_or_else(|| format!("cannot open {}", path.display()))?;
        let logger = LOGGER.get_or_init(|| FileLogger {
            path,
            file: Mutex::new(Some(file)),
        });
        log::set_logger(logger).map_err(|e| e.to_string())?;
    }
    log::set_max_level(level);
    if level != log::LevelFilter::Off {
        log::info!(
            "logging at {level} — dither-forge {} on {} {}",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH
        );
    }
    Ok(())
}

/// Level requested by `--log` / `--log=<level>` or `DITHER_FORGE_LOG`.
pub fn level_from_env_and_args() -> Option<log::LevelFilter> {
    let from_args = std::env::args().find_map(|a| {
        if a == "--log" {
            Some(log::LevelFilter::Debug)
        } else {
            a.strip_prefix("--log=").and_then(|l| l.parse().ok())
        }
    });
    from_args.or_else(|| {
        std::env::var("DITHER_FORGE_LOG")
            .ok()
            .and_then(|l| l.parse().ok())
    })
}

/// Write a crash report for every panic (any thread), then run the default hook.
pub fn install_panic_hook() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let backtrace = std::backtrace::Backtrace::force_capture();
        let msg = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "<non-string panic>".into());
        let location = info.location().map(|l| l.to_string()).unwrap_or_default();
        log::error!(
            "PANIC in thread {:?} at {location}: {msg}",
            std::thread::current().name()
        );
        log::logger().flush();
        let mut report = format!(
            "dither-forge crash report\n\
             time:    {}\n\
             version: {}\n\
             os:      {} {}\n\
             thread:  {}\n\
             at:      {location}\n\
             message: {msg}\n\nbacktrace:\n{backtrace}\n",
            timestamp(),
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
            std::thread::current().name().unwrap_or("?"),
        );
        if let Some(tail) =
            log_dir().and_then(|d| std::fs::read_to_string(d.join("dither-forge.log")).ok())
        {
            let lines: Vec<&str> = tail.lines().collect();
            report.push_str("\nlast log lines:\n");
            for l in &lines[lines.len().saturating_sub(50)..] {
                report.push_str(l);
                report.push('\n');
            }
        }
        if let Some(dir) = crash_dir() {
            let _ = std::fs::create_dir_all(&dir);
            // Millisecond suffix keeps reports from several panicking threads apart.
            let millis = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.subsec_millis())
                .unwrap_or(0);
            let name = format!(
                "crash-{}-{millis:03}.txt",
                timestamp().replace([':', ' '], "-")
            );
            let _ = std::fs::write(dir.join(&name), &report);
            let _ = std::fs::write(dir.join("UNSEEN"), name);
        }
        default(info);
    }));
}

/// If the previous run crashed, return the report path (and forget the notice).
pub fn take_unseen_crash() -> Option<PathBuf> {
    let dir = crash_dir()?;
    let marker = dir.join("UNSEEN");
    let name = std::fs::read_to_string(&marker).ok()?;
    let _ = std::fs::remove_file(&marker);
    Some(dir.join(name.trim()))
}

/// UTC time as `YYYY-MM-DD HH:MM:SS`, without extra dependencies.
pub fn timestamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (days, rem) = ((secs / 86_400) as i64, secs % 86_400);
    // Civil-from-days (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn timestamp_has_expected_shape() {
        let t = super::timestamp();
        assert_eq!(t.len(), 19, "{t}");
        assert!(t.starts_with("20"));
    }
}
