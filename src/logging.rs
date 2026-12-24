//! File logger, ported from `log.ahk`.
//!
//! - `domiso.log` lives in the working directory.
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

pub fn init(log_level: i32) {
    LOG_LEVEL.store(log_level, Ordering::Relaxed);
    let path = std::path::Path::new("domiso.log");

    if let Ok(meta) = std::fs::metadata(path) {
        let size_kb = meta.len() / 1024;
        if size_kb > 512 {
            let _ = std::fs::remove_file(path);
        } else if size_kb > 128 {
            if let Ok(text) = std::fs::read_to_string(path) {
                let mut keep = String::from("Deleted old logs to keep log files smaller than 128kb\r\n");
                let half: String = text.chars().take(text.chars().count() / 2).collect();
                keep.push_str(&half);
                let _ = std::fs::write(path, keep);
            }
        }
    }

    let file = OpenOptions::new().create(true).append(true).open(path).ok();
    let _ = LOGGER.set(Mutex::new(Logger { file }));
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
    let (h, m, s, ms) = crate::win::local_clock();
    if let Ok(mut guard) = logger.lock() {
        if let Some(file) = guard.file.as_mut() {
            let _ = writeln!(file, "{h}:{m:02}:{s:02}.{ms:03}[L{level}]:{text}");
            let _ = file.flush();
        }
    }
}

pub fn flush() {
    if let Some(logger) = LOGGER.get() {
        if let Ok(mut guard) = logger.lock() {
            if let Some(file) = guard.file.as_mut() {
                let _ = file.flush();
            }
        }
    }
}