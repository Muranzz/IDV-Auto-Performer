pub(crate) mod dms;
pub(crate) mod midi;
use crate::services::library;
use std::path::{Path, PathBuf};

/// 逐个导入，保留最后一次成功的选曲，以及每个失败的原因。
pub(crate) fn import_sheets(root: &Path, paths: &[PathBuf]) -> (Option<String>, Vec<String>) {
    let mut selected = None;
    let mut errors = Vec::new();
    for p in paths {
        match library::import_into_library(root, p) {
            Ok(dest) => selected = Some(library::normalize_rel(root, &dest)),
            Err(e) => errors.push(e),
        }
    }
    (selected, errors)
}
