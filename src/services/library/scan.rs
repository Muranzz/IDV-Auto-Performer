use super::*;
pub(super) fn layout_sig(instrument: u8) -> u64 {
    instrument as u64 & 0xff
}

pub(super) fn extract_header(plain: &str) -> (String, String) {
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

pub(super) fn parse_sheet_meta(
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
        info: Default::default(),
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
    let loaded = match crate::domain::document::format::load_from_bytes(&data) {
        Ok(loaded) => loaded,
        Err(e) => {
            meta.error = Some(e);
            return (meta, Some(layout_sig(instrument)), modified);
        }
    };
    meta.encrypted = loaded.encrypted;
    meta.info = crate::domain::document::song_info::SongInfo::parse(&loaded.comment);
    if !meta.info.title().is_empty() {
        meta.title = meta.info.title().to_owned();
    }
    meta.search_key = format!(
        "{} {} {}",
        meta.title,
        meta.rel_path,
        meta.info.search_text()
    )
    .to_lowercase();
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
