//! Recursive sheet library: scans `<exe dir>\乐谱\` for `.txt` (plain jianpu)
//! and `.dms` (unencrypted text sheet / encrypted binary sheet) sheets,
//! parses lightweight metadata once per file, caches the result by
//! (modified time, size, key-layout) and filters names entirely in memory.
//!
//! Nothing here touches the filesystem per frame: scanning runs on a
//! background thread, and the UI only reads the cached `SheetMeta` values.

use super::preferences::ViewOptions;
use crate::domain::score::{ahk_num, parse_sheet};
use crate::infra::storage::ini::IniFile;
use crate::infra::windows as win;
use builtin::BUILTIN_SHEETS;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::SystemTime;

pub(crate) use crate::infra::storage::library::*;
mod scan;
pub(crate) use scan::*;

/// One sheet file in the library, with everything the list / detail header
/// needs. Metadata is parsed once during scanning and reused afterwards.
#[derive(Debug, Clone)]
pub struct SheetMeta {
    /// Path relative to the library root, using `/` separators. Also used as
    /// the stable key for pinning and selection.
    pub rel_path: String,
    pub abs_path: PathBuf,
    pub title: String,
    pub info: crate::domain::document::song_info::SongInfo,
    pub key: String,
    pub bpm: String,
    pub beats: String,
    pub notes: String,
    pub fit_pct: String,
    pub fit_full: bool,
    pub parse_ok: bool,
    pub error: Option<String>,
    pub encrypted: bool,
    /// Lower-cased title, path and song information, precomputed for fast search.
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

/// Filter cached entries in memory. Multiple space-separated tokens are
/// AND-ed; matching is case-insensitive over title, relative path and song information.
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

#[cfg(test)]
mod tests;

pub(crate) mod builtin;
pub(crate) struct LibraryState {
    /// Left-pane recursive sheet library (in-memory index + search state).
    pub(crate) library: LibraryView,
    /// Metadata cache shared with the background scanner.
    pub(crate) library_cache: HashMap<PathBuf, CachedMeta>,
    pub(crate) library_rx: Option<Receiver<ScanOutput>>,
    pub(crate) rescan_after_scan: bool,
    pub(crate) pending_select: Option<String>,
    pub(crate) library_collapsed: bool,
}
impl LibraryState {
    pub(crate) fn load(ini_path: &Path, view: &ViewOptions) -> Self {
        // Library root: `<exe dir>\乐谱` (the process cwd is set to the exe
        // directory in `bootstrap`). Seeding happens once; afterwards the folder is
        // the single source of truth.
        let root = std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(LIBRARY_DIR);
        let ini0 = IniFile::load(ini_path);
        let seeded = ini0.get_bool("library", "seeded", false);
        if !seeded {
            let seeds: Vec<SeedSheet> = BUILTIN_SHEETS
                .iter()
                .map(|(_, file, content)| SeedSheet {
                    file_name: file,
                    content,
                })
                .collect();
            let _ = ensure_library_seeded(&root, &seeds);
            let mut ini = ini0.clone();
            ini.set("library", "seeded", "1");
            let _ = ini.save(ini_path);
        } else {
            let _ = std::fs::create_dir_all(&root);
        }
        let pinned = LibraryView::parse_pinned(ini0.get("library", "pinned").unwrap_or(""));
        let last_rel = ini0.get_string("library", "last", "");
        let mut library = LibraryView::new(pinned);
        library.root = root;
        library.only_pinned = view.library_filter == 1;
        library.recent_first = view.library_filter == 2;

        LibraryState {
            library,
            library_cache: HashMap::new(),
            library_rx: None,
            rescan_after_scan: false,
            pending_select: if !view.remember_last || last_rel.is_empty() {
                None
            } else {
                Some(last_rel)
            },
            library_collapsed: false,
        }
    }
    /// 选曲优先级依次为新导入的曲目、当前曲目和筛选后第一项。
    pub(crate) fn apply_scan(
        &mut self,
        out: ScanOutput,
        current: Option<String>,
    ) -> (Option<String>, bool) {
        self.library_rx = None;
        self.library.scanning = false;
        self.library_cache = out.cache;
        let keep_rel = current.filter(|r| out.entries.iter().any(|e| &e.rel_path == r));
        let had_pending = self.pending_select.is_some();
        let pending = self
            .pending_select
            .take()
            .filter(|r| out.entries.iter().any(|e| &e.rel_path == r));
        self.library.set_entries(out.entries);
        // A freshly imported / published sheet takes precedence over
        // the previously open one; otherwise keep the current choice.
        let target = pending.or(keep_rel).or_else(|| {
            self.library
                .visible
                .first()
                .map(|&i| self.library.entries[i].rel_path.clone())
        });
        (target, had_pending)
    }
    /// Spawn the recursive folder scan on a background thread. Parsing happens
    /// once per changed file; unchanged files come from `library_cache`.
    pub(crate) fn start_scan(&mut self, instrument: u8, wake: impl FnOnce() + Send + 'static) {
        if self.library.scanning {
            self.rescan_after_scan = true;
            return;
        }
        let root = self.library.root.clone();
        let pinned = self.library.pinned.clone();
        let instrument = instrument.min(127);
        let cache = std::mem::take(&mut self.library_cache);
        let (tx, rx) = mpsc::channel();
        self.library.scanning = true;
        self.library_rx = Some(rx);

        std::thread::spawn(move || {
            let out = scan_library(&root, &pinned, instrument, cache);
            let _ = tx.send(out);
            wake();
        });
    }
}

impl LibraryState {
    /// 文件管理器的启动、目录检查和 Shell 扩展都可能需要等待，避免阻塞播放界面。
    pub(crate) fn open_folder(
        &self,
        sheet: Option<&Path>,
        on_error: impl FnOnce(String) + Send + 'static,
    ) {
        let root = self.library.root.clone();
        let sheet = sheet.map(Path::to_owned);
        std::thread::spawn(move || {
            let result = match sheet.as_deref().and_then(Path::parent) {
                Some(parent) => win::open_folder(parent, sheet.as_deref()),
                None => std::fs::create_dir_all(&root)
                    .map_err(|e| format!("{}\n{e}", root.display()))
                    .and_then(|()| win::open_folder(&root, None)),
            };
            if let Err(error) = result {
                on_error(error);
            }
        });
    }
}
