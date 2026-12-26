/// Bundled sheets in unencrypted UTF-8 text `.dms` format. On first run they
/// are released into the `乐谱` folder so every sheet (including these) has a
/// single source of truth: the folder on disk. Legacy `.txt` files already on
/// disk are never overwritten or migrated. Source MIDIs, licenses and per-piece
/// conversion recipes live under `tools/midi_sources/` and `tools/builtin_recipes.py`.
pub const BUILTIN_SHEETS: [(&str, &str, &str); 7] = [
    (
        "致爱丽丝",
        "致爱丽丝.dms",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/builtin_sheets/fur_elise.dms"
        )),
    ),
    (
        "G大调小步舞曲",
        "G大调小步舞曲.dms",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/builtin_sheets/minuet_g.dms"
        )),
    ),
    (
        "欢乐颂",
        "欢乐颂.dms",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/builtin_sheets/ode_to_joy.dms"
        )),
    ),
    (
        "C大调前奏曲（BWV 846）",
        "C大调前奏曲（BWV 846）.dms",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/builtin_sheets/prelude_c.dms"
        )),
    ),
    (
        "月光奏鸣曲第一乐章（Op.27 No.2）",
        "月光奏鸣曲第一乐章（Op.27 No.2）.dms",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/builtin_sheets/moonlight_1.dms"
        )),
    ),
    (
        "悲怆奏鸣曲第二乐章（Op.13）",
        "悲怆奏鸣曲第二乐章（Op.13）.dms",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/builtin_sheets/pathetique_2.dms"
        )),
    ),
    (
        "圣母颂（巴赫／古诺）",
        "圣母颂（巴赫／古诺）.dms",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/builtin_sheets/ave_maria.dms"
        )),
    ),
];

#[cfg(test)]
mod builtin_dms_tests {
    use super::*;
    use crate::domain::{
        document::{codec as encrypt, format as sheet_io},
        score::parse_sheet,
    };

    #[test]
    fn builtin_dms_seeds_are_plain_text_dms_and_match_legacy_txt_timeline() {
        let legacy: [&str; 7] = [
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/assets/builtin_sheets/fur_elise.txt"
            )),
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/assets/builtin_sheets/minuet_g.txt"
            )),
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/assets/builtin_sheets/ode_to_joy.txt"
            )),
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/assets/builtin_sheets/prelude_c.txt"
            )),
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/assets/builtin_sheets/moonlight_1.txt"
            )),
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/assets/builtin_sheets/pathetique_2.txt"
            )),
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/assets/builtin_sheets/ave_maria.txt"
            )),
        ];
        for (i, (title, file_name, content)) in BUILTIN_SHEETS.iter().enumerate() {
            assert!(
                file_name.ends_with(".dms"),
                "{file_name} should default to .dms"
            );
            let bytes = content.as_bytes();
            assert!(!encrypt::is_dms_bytes(bytes));
            assert!(encrypt::has_publish_mark(content));
            let loaded = sheet_io::load_from_bytes(bytes)
                .unwrap_or_else(|e| panic!("{title} failed to load as text dms: {e}"));
            assert!(!loaded.encrypted);
            assert_eq!(loaded.kind, sheet_io::SheetSourceKind::TextDms);

            let from_dms = parse_sheet(&loaded.body, 0);
            let from_txt = parse_sheet(&sheet_io::playable_body(legacy[i]), 0);
            assert_eq!(
                from_dms.note_count, from_txt.note_count,
                "{title} note count changed"
            );
            assert_eq!(
                from_dms.fit_count, from_txt.fit_count,
                "{title} fit count changed"
            );
            assert_eq!(from_dms.total_beats, from_txt.total_beats);
            assert_eq!(
                from_dms.notes, from_txt.notes,
                "{title} PlayNote timeline changed"
            );
            assert_eq!(
                from_dms.timeline.map, from_txt.timeline.map,
                "{title} MIDI timeline changed"
            );
        }
    }
}
