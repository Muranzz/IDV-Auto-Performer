//! Recursive sheet library: scans `<exe dir>\乐谱\` for `.txt` (plain jianpu)
//! and `.dms` (unencrypted text sheet / encrypted binary sheet) sheets,
//! parses lightweight metadata once per file, caches the result by
//! (modified time, size, key-layout) and filters names entirely in memory.
//!
//! Nothing here touches the filesystem per frame: scanning runs on a
//! background thread, and the UI only reads the cached `SheetMeta` values.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::sheet::{ahk_num, parse_sheet};

pub const LIBRARY_DIR: &str = "乐谱";
pub const MAX_SHEET_BYTES: u64 = 256 * 1024;
const MAX_DEPTH: usize = 16;

/// One sheet file in the library, with everything the list / detail header
/// needs. Metadata is parsed once during scanning and reused afterwards.
#[derive(Debug, Clone)]
pub struct SheetMeta {
    /// Path relative to the library root, using `/` separators. Also used as
    /// the stable key for pinning and selection.
    pub rel_path: String,
    pub abs_path: PathBuf,
    pub title: String,
    pub key: String,
    pub bpm: String,
    pub beats: String,
    pub notes: String,
    pub fit_pct: String,
    pub fit_full: bool,
    pub parse_ok: bool,
    pub error: Option<String>,
    pub encrypted: bool,
    /// Lower-cased `title + rel_path`, precomputed for fast search.
    pub search_key: String,
}

/// Cached entry kept across rescans so unchanged files are not re-read.
#[derive(Debug, Clone)]
pub struct CachedMeta {
    pub modified: Option<SystemTime>,
    pub size: u64,
    pub layout_sig: u64,
    pub meta: SheetMeta,
}

pub struct ScanOutput {
    pub entries: Vec<SheetMeta>,
    pub cache: HashMap<PathBuf, CachedMeta>,
}

fn layout_sig(instrument: u8) -> u64 {
    instrument as u64 & 0xff
}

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

fn is_sheet_file(path: &Path) -> bool {
    match path.extension().and_then(|e| e.to_str()) {
        Some(ext) => {
            let e = ext.to_ascii_lowercase();
            e == "txt" || e == "dms"
        }
        None => false,
    }
}

/// Iteratively collect every sheet file under `root` (recursive).
pub fn collect_sheet_files(root: &Path) -> Vec<PathBuf> {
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

fn extract_header(plain: &str) -> (String, String) {
    let mut key = String::new();
    let mut bpm = String::new();
    for raw in plain.lines().take(200) {
        let line = raw.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((l, r)) = line.split_once('=') {
            let l = l.trim();
            if key.is_empty() && l == "1" {
                let v = r.trim();
                if !v.is_empty() {
                    key = format!("1={}", v);
                }
            } else if bpm.is_empty() && l.eq_ignore_ascii_case("bpm") {
                let v = r.split_whitespace().next().unwrap_or("");
                if let Ok(n) = v.parse::<f64>() {
                    bpm = format!("{} BPM", ahk_num(n, 2));
                }
            }
        }
        if !key.is_empty() && !bpm.is_empty() {
            break;
        }
    }
    (key, bpm)
}

fn parse_sheet_meta(
    root: &Path,
    path: &Path,
    instrument: u8,
) -> (SheetMeta, Option<u64>, Option<SystemTime>) {
    let rel_path = normalize_rel(root, path);
    let title = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| rel_path.clone());
    let fs_meta = std::fs::metadata(path).ok();
    let size = fs_meta.as_ref().map(|m| m.len()).unwrap_or(0);
    let modified = fs_meta.as_ref().and_then(|m| m.modified().ok());
    let mut meta = SheetMeta {
        search_key: format!("{} {}", title, rel_path).to_lowercase(),
        rel_path,
        abs_path: path.to_path_buf(),
        title,
        key: "—".to_string(),
        bpm: "—".to_string(),
        beats: "—".to_string(),
        notes: "—".to_string(),
        fit_pct: "—".to_string(),
        fit_full: false,
        parse_ok: false,
        error: None,
        encrypted: false,
    };

    if size >= MAX_SHEET_BYTES {
        meta.error = Some("文件超过 256 KB".to_string());
        return (meta, Some(layout_sig(instrument)), modified);
    }
    let data = match std::fs::read(path) {
        Ok(d) => d,
        Err(e) => {
            meta.error = Some(format!("无法读取：{e}"));
            return (meta, Some(layout_sig(instrument)), modified);
        }
    };
    // Plain `.txt`, unencrypted text `.dms` and encrypted binary `.dms` all go
    // through the shared format layer; only the binary magic-header sheet is
    // marked encrypted, and metadata is read from the single playable body it
    // returns (the section after the `======` divider for `.dms` files).
    let loaded = match crate::sheet_io::load_from_bytes(&data) {
        Ok(loaded) => loaded,
        Err(e) => {
            meta.error = Some(e);
            return (meta, Some(layout_sig(instrument)), modified);
        }
    };
    meta.encrypted = loaded.encrypted;
    let body = loaded.body;

    let (key, bpm) = extract_header(&body);
    if !key.is_empty() {
        meta.key = key;
    }
    if !bpm.is_empty() {
        meta.bpm = bpm;
    }
    let parsed = parse_sheet(&body, instrument);
    meta.parse_ok = true;
    meta.beats = format!("{} 拍", ahk_num(parsed.total_beats, 2));
    meta.notes = format!("{}/{}", parsed.fit_count, parsed.note_count);
    let pct = if parsed.note_count == 0 {
        0.0
    } else {
        100.0 * parsed.fit_count as f64 / parsed.note_count as f64
    };
    meta.fit_pct = format!("{}%", ahk_num(pct, 2));
    meta.fit_full = parsed.note_count > 0 && parsed.fit_count >= parsed.note_count;
    (meta, Some(layout_sig(instrument)), modified)
}

/// Full scan of `root` (recursive). Uses `cache` to skip unchanged files.
pub fn scan_library(
    root: &Path,
    pinned: &[String],
    instrument: u8,
    mut cache: HashMap<PathBuf, CachedMeta>,
) -> ScanOutput {
    let mut files = collect_sheet_files(root);
    files.sort();
    let sig = layout_sig(instrument);
    let mut entries: Vec<SheetMeta> = Vec::with_capacity(files.len());
    let mut new_cache: HashMap<PathBuf, CachedMeta> = HashMap::with_capacity(files.len());
    for path in files {
        let fs_meta = std::fs::metadata(&path).ok();
        let size = fs_meta.as_ref().map(|m| m.len()).unwrap_or(0);
        let modified = fs_meta.as_ref().and_then(|m| m.modified().ok());
        if let Some(hit) = cache.remove(&path) {
            if hit.size == size && hit.modified == modified && hit.layout_sig == sig {
                new_cache.insert(path, hit.clone());
                entries.push(hit.meta);
                continue;
            }
        }
        let (meta, lsig, _) = parse_sheet_meta(root, &path, instrument);
        new_cache.insert(
            path,
            CachedMeta {
                modified,
                size,
                layout_sig: lsig.unwrap_or(sig),
                meta: meta.clone(),
            },
        );
        entries.push(meta);
    }

    // Pinned items first (in the order they were pinned), then by title.
    let pin_rank: HashMap<&str, usize> = pinned
        .iter()
        .enumerate()
        .map(|(i, p)| (p.as_str(), i))
        .collect();
    entries.sort_by(|a, b| {
        let ra = pin_rank
            .get(a.rel_path.as_str())
            .copied()
            .unwrap_or(usize::MAX);
        let rb = pin_rank
            .get(b.rel_path.as_str())
            .copied()
            .unwrap_or(usize::MAX);
        ra.cmp(&rb).then_with(|| a.search_key.cmp(&b.search_key))
    });

    ScanOutput {
        entries,
        cache: new_cache,
    }
}

/// Filter cached entries in memory. Multiple space-separated tokens are
/// AND-ed; matching is case-insensitive over title and relative path.
pub fn filter_indices(
    entries: &[SheetMeta],
    pinned_set: &HashSet<String>,
    query: &str,
    only_pinned: bool,
) -> Vec<usize> {
    let tokens: Vec<String> = query
        .split_whitespace()
        .map(|t| t.to_lowercase())
        .filter(|t| !t.is_empty())
        .collect();
    let mut out = Vec::new();
    for (i, e) in entries.iter().enumerate() {
        if only_pinned && !pinned_set.contains(&e.rel_path) {
            continue;
        }
        if tokens.iter().all(|t| e.search_key.contains(t)) {
            out.push(i);
        }
    }
    out
}

/// 右键菜单打开后列表可能刷新，用相对路径和文件信息再次核对目标。
#[derive(Clone, Debug, PartialEq)]
pub struct DeleteTarget {
    pub rel: String,
    pub path: PathBuf,
    size: u64,
    modified: SystemTime,
}

impl DeleteTarget {
    pub fn checked(root: &Path, entry: &SheetMeta) -> Result<Self, String> {
        let path = &entry.abs_path;
        let info = std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
        let resolved = path.canonicalize().map_err(|e| e.to_string())?;
        let base = root.canonicalize().map_err(|e| e.to_string())?;
        if !info.is_file()
            || !is_sheet_file(path)
            || !resolved.starts_with(&base)
            || !path.starts_with(root)
            || normalize_rel(root, path) != entry.rel_path
        {
            return Err("只能移除乐谱库内的普通 .txt 或 .dms 文件。".into());
        }
        Ok(Self {
            rel: entry.rel_path.clone(),
            path: path.clone(),
            size: info.len(),
            modified: info.modified().map_err(|e| e.to_string())?,
        })
    }
}

/// In-memory view state for the left list. Rebuilt only when entries, the
/// query, the pinned set or the "only pinned" toggle changes.
#[derive(Debug, Default)]
pub struct LibraryView {
    /// Absolute path of the library root folder (`<exe dir>\乐谱`).
    pub root: PathBuf,
    pub entries: Vec<SheetMeta>,
    pub visible: Vec<usize>,
    pub pinned: Vec<String>,
    pub pinned_set: HashSet<String>,
    pub query: String,
    pub only_pinned: bool,
    /// When true, recently opened sheets are listed first in the filtered view.
    pub recent_first: bool,
    /// Most recently opened relative paths first (session-local).
    pub recent_order: Vec<String>,
    pub scanning: bool,
    pub scanned_once: bool,
}

impl LibraryView {
    pub fn new(pinned: Vec<String>) -> Self {
        let pinned_set = pinned.iter().cloned().collect();
        LibraryView {
            pinned,
            pinned_set,
            ..Default::default()
        }
    }

    pub fn rebuild_visible(&mut self) {
        self.visible = filter_indices(
            &self.entries,
            &self.pinned_set,
            &self.query,
            self.only_pinned,
        );
        if self.recent_first && !self.recent_order.is_empty() {
            let rank: HashMap<&str, usize> = self
                .recent_order
                .iter()
                .enumerate()
                .map(|(i, r)| (r.as_str(), i))
                .collect();
            self.visible.sort_by_key(|&i| {
                rank.get(self.entries[i].rel_path.as_str())
                    .copied()
                    .unwrap_or(usize::MAX)
            });
        }
    }

    /// Record a successfully opened sheet for the "最近演奏" ordering chip.
    pub fn record_recent(&mut self, rel: &str) {
        self.recent_order.retain(|r| r != rel);
        self.recent_order.insert(0, rel.to_string());
        if self.recent_first {
            self.rebuild_visible();
        }
    }

    pub fn set_entries(&mut self, entries: Vec<SheetMeta>) {
        self.entries = entries;
        self.scanned_once = true;
        self.rebuild_visible();
    }

    pub fn entry(&self, rel: &str) -> Option<&SheetMeta> {
        self.entries.iter().find(|e| e.rel_path == rel)
    }

    /// 优先选中当前筛选结果的下一项，删除末项时退回上一项。
    pub fn forget(&mut self, rel: &str) -> Option<String> {
        let pos = self
            .visible
            .iter()
            .position(|&i| self.entries[i].rel_path == rel)
            .unwrap_or(0);
        self.pinned_set.remove(rel);
        self.pinned.retain(|s| s != rel);
        self.recent_order.retain(|s| s != rel);
        self.entries.retain(|e| e.rel_path != rel);
        self.rebuild_visible();
        self.visible
            .get(pos)
            .or_else(|| self.visible.last())
            .map(|&i| self.entries[i].rel_path.clone())
    }

    pub fn is_pinned(&self, rel: &str) -> bool {
        self.pinned_set.contains(rel)
    }

    /// Toggle pin state and keep the pinned-first ordering stable.
    pub fn toggle_pin(&mut self, rel: &str) {
        if self.pinned_set.remove(rel) {
            self.pinned.retain(|p| p != rel);
        } else {
            self.pinned_set.insert(rel.to_string());
            self.pinned.push(rel.to_string());
        }
        let pin_rank: HashMap<&str, usize> = self
            .pinned
            .iter()
            .enumerate()
            .map(|(i, p)| (p.as_str(), i))
            .collect();
        self.entries.sort_by(|a, b| {
            let ra = pin_rank
                .get(a.rel_path.as_str())
                .copied()
                .unwrap_or(usize::MAX);
            let rb = pin_rank
                .get(b.rel_path.as_str())
                .copied()
                .unwrap_or(usize::MAX);
            ra.cmp(&rb).then_with(|| a.search_key.cmp(&b.search_key))
        });
        self.rebuild_visible();
    }

    /// Serialise the pinned keys for `setting.ini` (`|` separated).
    pub fn pinned_ini_value(&self) -> String {
        self.pinned.join("|")
    }

    pub fn parse_pinned(value: &str) -> Vec<String> {
        value
            .split('|')
            .map(|s| s.trim().replace('\\', "/"))
            .filter(|s| !s.is_empty())
            .collect()
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encrypt;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static SEQ: AtomicUsize = AtomicUsize::new(0);

    fn temp_root(tag: &str) -> PathBuf {
        let n = SEQ.fetch_add(1, Ordering::SeqCst);
        let dir =
            std::env::temp_dir().join(format!("idv_lib_test_{}_{}_{}", tag, std::process::id(), n));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn delete_checks_identity_and_preserves_filter_and_neighbor() {
        let root = temp_root("remove");
        for file in ["one.txt", "two.dms", "other.txt"] {
            std::fs::write(root.join(file), "1").unwrap();
        }
        let mut v = LibraryView::new(vec!["one.txt".into(), "two.dms".into()]);
        v.only_pinned = true;
        v.set_entries(scan_library(&root, &v.pinned, 0, HashMap::new()).entries);
        v.record_recent("one.txt");
        let mut entry = v.entry("one.txt").unwrap().clone();
        let target = DeleteTarget::checked(&root, &entry).unwrap();
        std::fs::write(&entry.abs_path, "1 2").unwrap();
        assert_ne!(target, DeleteTarget::checked(&root, &entry).unwrap());
        assert!(DeleteTarget::checked(&root.join("one.txt"), v.entry("two.dms").unwrap()).is_err());
        entry.abs_path = root.clone();
        assert!(DeleteTarget::checked(&root, &entry).is_err());
        assert_eq!(v.forget("one.txt").as_deref(), Some("two.dms"));
        assert_eq!(v.pinned_ini_value(), "two.dms");
        assert!(v.recent_order.is_empty());
        assert_eq!(v.forget("two.dms"), None);
        assert_eq!(v.entries.len(), 1);
        assert!(v.visible.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn recursive_scan_finds_nested_sheets_and_ignores_other_files() {
        let root = temp_root("rec");
        std::fs::create_dir_all(root.join("古典").join("贝多芬")).unwrap();
        std::fs::write(root.join("a.txt"), "1=C\nbpm=100\n1// 2//\n").unwrap();
        std::fs::write(
            root.join("古典").join("贝多芬").join("b.txt"),
            "1=G\nbpm=72\n3// 4//\n",
        )
        .unwrap();
        std::fs::write(root.join("古典").join("note.md"), "not a sheet").unwrap();
        std::fs::write(root.join("skip.bin"), "x").unwrap();
        let out = scan_library(&root, &[], 0, HashMap::new());
        let rels: Vec<&str> = out.entries.iter().map(|e| e.rel_path.as_str()).collect();
        assert_eq!(rels.len(), 2);
        assert!(rels.contains(&"a.txt"));
        assert!(rels.contains(&"古典/贝多芬/b.txt"));
        let nested = out
            .entries
            .iter()
            .find(|e| e.rel_path.contains("b.txt"))
            .unwrap();
        assert_eq!(nested.title, "b");
        assert_eq!(nested.key, "1=G");
        assert_eq!(nested.bpm, "72 BPM");
        assert!(nested.parse_ok);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn search_filter_and_pin_order_and_cache() {
        let root = temp_root("search");
        std::fs::write(root.join("欢乐颂.txt"), "1=G\nbpm=100\n1// 2//\n").unwrap();
        std::fs::write(root.join("致爱丽丝.txt"), "1=C\nbpm=72\n3// 4//\n").unwrap();
        std::fs::write(root.join("小步舞曲.txt"), "1=G\nbpm=140\n1// 5//\n").unwrap();
        let mut out = scan_library(&root, &[], 0, HashMap::new());
        let mut view = LibraryView::new(Vec::new());
        view.set_entries(out.entries.clone());
        assert_eq!(view.entries.len(), 3);

        // search: multiple tokens AND, case-insensitive path match
        view.query = "爱丽丝".to_string();
        view.rebuild_visible();
        assert_eq!(view.visible.len(), 1);
        assert_eq!(view.entries[view.visible[0]].title, "致爱丽丝");
        view.query = "txt 舞曲".to_string();
        view.rebuild_visible();
        assert_eq!(view.visible.len(), 1);
        assert_eq!(view.entries[view.visible[0]].title, "小步舞曲");

        // pinning puts the item first and only_pinned filters
        view.query.clear();
        view.rebuild_visible();
        view.toggle_pin("欢乐颂.txt");
        assert_eq!(view.entries[0].rel_path, "欢乐颂.txt");
        view.only_pinned = true;
        view.rebuild_visible();
        assert_eq!(view.visible.len(), 1);
        assert_eq!(view.entries[view.visible[0]].rel_path, "欢乐颂.txt");

        // second scan with the cache keeps entries identical
        out = scan_library(&root, &view.pinned, 0, out.cache);
        assert_eq!(out.entries.len(), 3);
        assert_eq!(out.entries[0].rel_path, "欢乐颂.txt");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn recent_first_orders_recently_opened_sheets_and_combines_with_filters() {
        let root = temp_root("recent_order");
        std::fs::write(root.join("a.txt"), "1=C\n1 2 |\n").unwrap();
        std::fs::write(root.join("b.txt"), "1=C\n2 3 |\n").unwrap();
        std::fs::write(root.join("c.txt"), "1=C\n3 4 |\n").unwrap();
        let out = scan_library(&root, &[], 0, HashMap::new());
        let mut view = LibraryView::new(Vec::new());
        view.set_entries(out.entries);
        view.recent_first = true;
        view.record_recent("b.txt");
        view.record_recent("a.txt");
        let ordered: Vec<&str> = view
            .visible
            .iter()
            .map(|&i| view.entries[i].rel_path.as_str())
            .collect();
        assert_eq!(ordered, vec!["a.txt", "b.txt", "c.txt"]);

        view.query = "c".to_string();
        view.rebuild_visible();
        assert_eq!(
            view.visible.len(),
            1,
            "query filter still applies in recent mode"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn seeded_builtin_sheets_only_when_empty() {
        let root = temp_root("seed");
        let builtin = [
            SeedSheet {
                file_name: "a.txt",
                content: "1=C\n1//",
            },
            SeedSheet {
                file_name: "b.txt",
                content: "1=G\n2//",
            },
        ];
        assert!(ensure_library_seeded(&root, &builtin));
        assert_eq!(collect_sheet_files(&root).len(), 2);
        // folder no longer empty -> no overwrite / no reseed
        std::fs::write(root.join("a.txt"), "changed").unwrap();
        assert!(!ensure_library_seeded(&root, &builtin));
        assert_eq!(
            std::fs::read_to_string(root.join("a.txt")).unwrap(),
            "changed"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn scan_reads_encrypted_dms_metadata_from_sheet_section() {
        let root = temp_root("dms_meta");
        let src = "曲名：测试\n=======================\n1=C\nbpm=70\n1 2 3 4 | 5 6 7 1 |\n";
        let bytes = encrypt::encrypt_dms(src, [0x11, 0x22, 0x33, 0x44]).unwrap();
        std::fs::write(root.join("加密谱.dms"), &bytes).unwrap();
        // Plain .txt with a comment divider must also be measured on the
        // section after `======` (not on the Chinese comment lines).
        std::fs::write(
            root.join("带注释.txt"),
            "曲名：测试\n=======================\n1=G\nbpm=100\n3 4 5 6 |\n",
        )
        .unwrap();

        let out = scan_library(&root, &[], 0, HashMap::new());
        assert_eq!(out.entries.len(), 2);
        let dms = out
            .entries
            .iter()
            .find(|e| e.rel_path.ends_with(".dms"))
            .unwrap();
        assert!(dms.encrypted);
        assert!(dms.parse_ok);
        assert_eq!(dms.key, "1=C");
        assert_eq!(dms.bpm, "70 BPM");
        assert_eq!(dms.notes, "8/8");
        assert!(dms.fit_full);
        assert_eq!(dms.fit_pct, "100%");

        let txt = out
            .entries
            .iter()
            .find(|e| e.rel_path.ends_with(".txt"))
            .unwrap();
        assert!(!txt.encrypted);
        assert_eq!(txt.key, "1=G");
        assert_eq!(txt.bpm, "100 BPM");
        assert_eq!(txt.notes, "4/4");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn scan_reads_plaintext_text_dms_as_unencrypted() {
        let root = temp_root("plain_dms");
        std::fs::write(
            root.join("明文谱.dms"),
            "曲名：明文测试\n==============================\n1=G\nbpm=100\n1 2 3 4 | 5 6 7 1 |\n",
        )
        .unwrap();
        // No magic header, UTF-16LE text: the shared decoder must pick it up.
        let utf16_text = "曲名：UTF16\n==============================\n1=C\nbpm=88\n3 4 5 6 |\n";
        let utf16_raw: Vec<u8> = utf16_text
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        std::fs::write(root.join("utf16.dms"), &utf16_raw).unwrap();

        let out = scan_library(&root, &[], 0, HashMap::new());
        assert_eq!(out.entries.len(), 2);
        let plain = out
            .entries
            .iter()
            .find(|e| e.rel_path.starts_with("明文"))
            .unwrap();
        assert!(!plain.encrypted);
        assert!(plain.parse_ok);
        assert_eq!(plain.key, "1=G");
        assert_eq!(plain.bpm, "100 BPM");
        assert_eq!(plain.notes, "8/8");
        assert!(plain.fit_full);

        let u16 = out
            .entries
            .iter()
            .find(|e| e.rel_path.ends_with("utf16.dms"))
            .unwrap();
        assert!(!u16.encrypted);
        assert!(u16.parse_ok);
        assert_eq!(u16.key, "1=C");
        assert_eq!(u16.bpm, "88 BPM");
        assert_eq!(u16.notes, "4/4");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn seeded_text_dms_is_scanned_on_second_pass() {
        let root = temp_root("seed_dms");
        let builtin = [SeedSheet {
            file_name: "种子谱.dms",
            content:
                "标题：种子谱\n格式版本：1\n==============================\n1=C\nbpm=90\n1// 2//\n",
        }];
        assert!(ensure_library_seeded(&root, &builtin));
        let out = scan_library(&root, &[], 0, HashMap::new());
        let entry = out
            .entries
            .iter()
            .find(|e| e.rel_path.ends_with(".dms"))
            .unwrap();
        assert!(!entry.encrypted);
        assert!(entry.parse_ok);
        assert_eq!(entry.key, "1=C");
        assert_eq!(entry.bpm, "90 BPM");
        assert_eq!(entry.notes, "2/2");
        // Second scan (cache hit) keeps the unencrypted text `.dms` entry.
        let out2 = scan_library(&root, &[], 0, out.cache);
        assert_eq!(out2.entries.len(), 1);
        let again = &out2.entries[0];
        assert!(!again.encrypted);
        assert_eq!(again.key, "1=C");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn import_copies_into_library_and_renames_duplicates() {
        let root = temp_root("import");
        let src_dir = temp_root("import_src");
        let src = src_dir.join("新谱.txt");
        std::fs::write(&src, "1=C\n1// 2//\n").unwrap();

        let first = import_into_library(&root, &src).unwrap();
        assert_eq!(first, root.join("新谱.txt"));
        assert_eq!(normalize_rel(&root, &first), "新谱.txt");

        // Importing the same source again keeps both files.
        let second = import_into_library(&root, &src).unwrap();
        assert_eq!(second, root.join("新谱 (2).txt"));
        assert_eq!(collect_sheet_files(&root).len(), 2);

        // Unsupported extensions are rejected.
        let bad = src_dir.join("bad.md");
        std::fs::write(&bad, "x").unwrap();
        assert!(import_into_library(&root, &bad).is_err());

        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&src_dir);
    }
}
