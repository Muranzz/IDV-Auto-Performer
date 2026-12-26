use super::*;
use crate::domain::document::codec as encrypt;
use std::sync::atomic::{AtomicUsize, Ordering};

static SEQ: AtomicUsize = AtomicUsize::new(0);

#[test]
fn title_and_credits_are_searchable_without_changing_the_file_key() {
    let root = temp_root("credits");
    let path = root.join("a.dms");
    std::fs::write(
        &path,
        "演奏乐曲：试验曲\n作者：星\n作曲：Aki\n演奏者：海\n音色：小提琴\n===\n1=C\nbpm=100\n1 2",
    )
    .unwrap();
    let mut view = LibraryView::default();
    view.set_entries(scan_library(&root, &[], 0, Default::default()).entries);
    let entry = view.entry("a.dms").unwrap();
    assert_eq!(entry.title, "试验曲");
    assert_eq!(entry.info.program(), Some(40));
    for query in ["试验曲 海 AKI 星", "a.dms 小提琴"] {
        view.query = query.into();
        view.rebuild_visible();
        assert_eq!(view.visible, vec![0]);
    }
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(root).unwrap();
}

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
