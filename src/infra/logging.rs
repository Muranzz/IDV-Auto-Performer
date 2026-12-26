//! File logger, ported from `log.ahk`.
//!
//! - `idv_assistant.log` lives in the working directory.
//! - On init: > 512 KiB is deleted; > 128 KiB is cut in half.
//! - Writes `H:MM:SS.mmm[L<level>]:<text>` lines when `level <= log_level`.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Mutex, OnceLock};

struct Logger {
    file: Option<File>,
}

static LOGGER: OnceLock<Mutex<Logger>> = OnceLock::new();
static LOG_LEVEL: AtomicI32 = AtomicI32::new(0);
static ERROR: OnceLock<Mutex<Option<String>>> = OnceLock::new();

fn error_slot() -> &'static Mutex<Option<String>> {
    ERROR.get_or_init(|| Mutex::new(None))
}

fn report_error(message: String) {
    if let Ok(mut guard) = error_slot().lock() {
        if guard.is_none() {
            *guard = Some(message);
        }
    }
}

/// Take the most recent logging failure (if any) so the UI can tell the user
/// instead of silently losing logs.
pub fn take_error() -> Option<String> {
    error_slot().lock().ok().and_then(|mut guard| guard.take())
}

pub fn init(log_level: i32) {
    LOG_LEVEL.store(log_level, Ordering::Relaxed);
    let path = std::path::Path::new("idv_assistant.log");

    if let Ok(meta) = std::fs::metadata(path) {
        let size_kb = meta.len() / 1024;
        if size_kb > 512 {
            if let Err(e) = std::fs::remove_file(path) {
                report_error(format!("无法轮转旧日志：{e}"));
            }
        } else if size_kb > 128 {
            if let Ok(text) = std::fs::read_to_string(path) {
                let mut keep =
                    String::from("Deleted old logs to keep log files smaller than 128kb\r\n");
                let half: String = text.chars().take(text.chars().count() / 2).collect();
                keep.push_str(&half);
                if let Err(e) = std::fs::write(path, keep) {
                    report_error(format!("无法截断旧日志：{e}"));
                }
            }
        }
    }

    match OpenOptions::new().create(true).append(true).open(path) {
        Ok(file) => {
            let _ = LOGGER.set(Mutex::new(Logger { file: Some(file) }));
        }
        Err(e) => {
            report_error(format!("无法打开 idv_assistant.log：{e}"));
            let _ = LOGGER.set(Mutex::new(Logger { file: None }));
        }
    }
}

pub fn set_level(level: i32) {
    LOG_LEVEL.store(level, Ordering::Relaxed);
}

pub fn write(text: &str, level: i32) {
    if LOG_LEVEL.load(Ordering::Relaxed) < level {
        return;
    }
    let Some(logger) = LOGGER.get() else {
        return;
    };
    let (h, m, s, ms) = crate::infra::windows::local_clock();
    if let Ok(mut guard) = logger.lock() {
        if let Some(file) = guard.file.as_mut() {
            if let Err(e) = writeln!(file, "{h}:{m:02}:{s:02}.{ms:03}[L{level}]:{text}") {
                report_error(format!("写入 idv_assistant.log 失败：{e}"));
                return;
            }
            if let Err(e) = file.flush() {
                report_error(format!("刷新 idv_assistant.log 失败：{e}"));
            }
        }
    }
}

pub fn flush() {
    if let Some(logger) = LOGGER.get() {
        if let Ok(mut guard) = logger.lock() {
            if let Some(file) = guard.file.as_mut() {
                if let Err(e) = file.flush() {
                    report_error(format!("刷新 idv_assistant.log 失败：{e}"));
                }
            }
        }
    }
}
