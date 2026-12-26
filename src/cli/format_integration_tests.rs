use super::*;
use crate::domain::notation as score_view;

#[test]
fn cli_keeps_input_and_report_distinct_and_fails_on_read_or_write_errors() {
    let dir = std::env::temp_dir().join(format!(
        "idv-cli-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&dir).unwrap();
    let input = dir.join("source.mid");
    let output = dir.join("output.dms");
    let report = dir.join("report.json");
    assert!(dump_file(&input, &report).is_err());
    assert!(!report.exists());
    std::fs::write(&input, b"original").unwrap();
    assert_ne!(
        import_midi_cli(&input, &output, &dir.join("./source.mid"), &[]),
        0
    );
    assert_ne!(import_midi_cli(&input, &output, &output, &[]), 0);
    assert!(!output.exists());
    assert_ne!(import_midi_cli(&input, &input, &report, &[]), 0);
    assert!(dump_file(&input, &input).is_err());
    assert!(dump_file(&input, &dir).is_err());
    assert_eq!(std::fs::read(&input).unwrap(), b"original");
    for path in [input, report] {
        std::fs::remove_file(path).unwrap();
    }
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn zero_token_playback_semantics_remain_unchanged_and_detectable() {
    // Deliberate baseline guard: `0` keeps the inherited AHK playback rule
    // (sounds at the key base pitch and emits a key press) rather than being
    // silently turned into a pure rest. Callers can detect it via
    // `sheet_io::has_zero_tokens` and warn the user.
    let body = "1=C\nbpm=120\n0-\n";
    let parsed = parse_sheet(body, 0);
    assert_eq!(parsed.note_count, 1);
    assert_eq!(parsed.fit_count, 1);
    assert_eq!(parsed.notes.len(), 1);
    assert_eq!(parsed.notes[0].note, sheet::idv_key(60));
    assert_eq!(parsed.notes[0].delay, 0);
    assert_eq!(
        parsed.notes[0].time, 1000,
        "`0-` lasts two beats (1000ms at 120bpm)"
    );
    assert!(sheet_io::has_zero_tokens(body));
    assert!(sheet_io::has_zero_tokens("1=C\n( 0 3 ) { ~0 2 }"));
    assert!(!sheet_io::has_zero_tokens("1=C\nbpm=120\n1 2 3 -------1"));
}

#[test]
fn text_dms_unified_body_drives_parser_follow_and_roundtrip() {
    // `bpm=` / `1=` above the divider must NOT leak into playback or staff
    // key signature; only the post-divider body is canonical.
    let raw = "标题：测试曲\r\nbpm=999\r\n1=G\r\n==============================\r\n1=C\r\nbpm=120\r\n1 2 ( 3 5 ) | -1 / 4# |\r\n";
    let loaded = sheet_io::load_from_bytes(raw.as_bytes()).unwrap();
    assert!(!loaded.encrypted);
    assert_eq!(loaded.kind, sheet_io::SheetSourceKind::TextDms);
    assert!(
        !loaded.body.contains("bpm=999"),
        "comment header bpm leaked into body"
    );

    let p_body = parse_sheet(&loaded.body, 0);
    let p_playable = parse_sheet(&sheet_io::playable_body(&loaded.full_text), 0);
    assert_eq!(p_body.notes, p_playable.notes);
    assert_eq!(p_body.timeline.map, p_playable.timeline.map);

    // Follow preview built from the same body must use body key signature
    // and produce no comment-header noise cards.
    let prev = score_view::build_score_preview(&loaded.body, score_view::FollowTextMode::Staff, 50);
    assert!(!prev.measures.is_empty());
    assert!(prev.measures.iter().all(|m| m.staff_key_label == "1=C"));
    assert!(prev.measures.iter().all(|m| !m.raw_source.contains("标题")));

    // Edit-save roundtrip preserves body timeline and comment header.
    let saved = sheet_io::serialize_edited_document(
        sheet_io::SheetSourceKind::TextDms,
        &loaded.full_text,
        &loaded.comment,
    );
    let reloaded = sheet_io::load_from_bytes(saved.as_bytes()).unwrap();
    assert_eq!(reloaded.comment, loaded.comment);
    assert_eq!(reloaded.body, loaded.body);
    let p_re = parse_sheet(&reloaded.body, 0);
    assert_eq!(p_body.notes, p_re.notes);
    assert_eq!(
        sheet_io::serialize_text_dms(&reloaded.comment, &reloaded.body),
        saved
    );
}

#[test]
fn binary_dms_and_plain_dms_coexist_by_content_sniffing() {
    let src = "曲名：加密测试\n==============================\n1=G\nbpm=90\n1 2 3 4 |\n";
    let bin = encrypt::encrypt_dms(src, [0x11, 0x22, 0x33, 0x44]).unwrap();
    let l_bin = sheet_io::load_from_bytes(&bin).unwrap();
    assert!(l_bin.encrypted);
    assert_eq!(l_bin.kind, sheet_io::SheetSourceKind::BinaryDms);

    let l_txt = sheet_io::load_from_bytes(src.as_bytes()).unwrap();
    assert!(!l_txt.encrypted);
    assert_eq!(l_txt.kind, sheet_io::SheetSourceKind::TextDms);

    // Identical playable body -> identical timeline across containers.
    assert_eq!(
        parse_sheet(&l_bin.body, 0).notes,
        parse_sheet(&l_txt.body, 0).notes
    );
}
