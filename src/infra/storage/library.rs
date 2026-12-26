use std::path::{Path, PathBuf};

pub const LIBRARY_DIR: &str = "乐谱";
pub const MAX_SHEET_BYTES: u64 = crate::domain::document::format::MAX_SHEET_BYTES as u64;
const MAX_DEPTH: usize = 16;
pub fn normalize_rel(root: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path);
    let mut parts: Vec<String> = Vec::new();
    for c in rel.components() {
        if let std::path::Component::Normal(os) = c {
            parts.push(os.to_string_lossy().into_owned());
        }
    }
    parts.join("/")
}

pub(crate) fn is_sheet_file(path: &Path) -> bool {
    match path.extension().and_then(|e| e.to_str()) {
        Some(ext) => {
            let e = ext.to_ascii_lowercase();
            e == "txt" || e == "dms"
        }
        None => false,
    }
}

/// Iteratively collect every sheet file under `root` (recursive).
pub(crate) fn collect_sheet_files(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack: Vec<(PathBuf, usize)> = vec![(root.to_path_buf(), 0)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            let path = entry.path();
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            // Do not follow directory symlinks (avoids cycles).
            if ft.is_dir() {
                if depth < MAX_DEPTH {
                    stack.push((path, depth + 1));
                }
            } else if ft.is_file() && is_sheet_file(&path) {
                // Skip hidden/system files such as `.xxx.txt`.
                let hidden = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.starts_with('.'))
                    .unwrap_or(false);
                if !hidden {
                    out.push(path);
                }
            }
        }
    }
    out
}

/// Built-in sheet file written into the library folder on first run.
pub struct SeedSheet {
    pub file_name: &'static str,
    pub content: &'static str,
}

/// Create the library folder and release built-in sheets when the folder is
/// missing or empty. Returns true when files were written.
pub fn ensure_library_seeded(root: &Path, builtin: &[SeedSheet]) -> bool {
    let _ = std::fs::create_dir_all(root);
    let empty = std::fs::read_dir(root)
        .map(|mut it| it.next().is_none())
        .unwrap_or(true);
    if !empty {
        return false;
    }
    let mut wrote = false;
    for sheet in builtin {
        let path = root.join(sheet.file_name);
        if std::fs::write(&path, sheet.content).is_ok() {
            wrote = true;
        }
    }
    wrote
}

/// Copy an external sheet file into the library folder (keeping its name).
/// Returns the destination path, or an error message.
pub fn import_into_library(root: &Path, src: &Path) -> Result<PathBuf, String> {
    let Some(name) = src.file_name() else {
        return Err("文件没有文件名".to_string());
    };
    let name_str = name.to_string_lossy();
    let ext = src
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    if ext != "txt" && ext != "dms" {
        return Err(format!(
            "不支持的文件类型：{name_str}\n仅支持 .txt 和 .dms 谱面文件。"
        ));
    }
    let _ = std::fs::create_dir_all(root);
    let dest = root.join(name);
    let same = match (std::fs::canonicalize(&dest), std::fs::canonicalize(src)) {
        (Ok(a), Ok(b)) => a == b,
        _ => dest == src,
    };
    if same {
        return Ok(dest);
    }
    if dest.exists() {
        // Avoid silently overwriting an existing sheet with the same name.
        let stem = src
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "乐谱".to_string());
        let mut n = 2usize;
        loop {
            let candidate = root.join(format!("{stem} ({n}).{ext}"));
            if !candidate.exists() {
                std::fs::copy(src, &candidate).map_err(|e| format!("复制文件失败：{e}"))?;
                return Ok(candidate);
            }
            n += 1;
        }
    }
    std::fs::copy(src, &dest).map_err(|e| format!("复制文件失败：{e}"))?;
    Ok(dest)
}
