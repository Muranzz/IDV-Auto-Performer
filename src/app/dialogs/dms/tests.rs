use super::*;

#[test]
fn both_formats_reopen_with_editor_body_and_metadata() {
    let mut sources = vec![
        ("无分隔线", "1=C\r\nbpm=93\r\n1 3 5\r\n"),
        ("新标题", "新备注\n======\n1=F\nbpm=104\n3 2 1"),
    ];
    sources.extend(
        BUILTIN_SHEETS
            .iter()
            .map(|(title, _, source)| (*title, *source)),
    );
    for (title, source) in sources {
        let original = sheet_io::load_from_bytes(source.as_bytes()).unwrap();
        let text = sheet_io::prepare_export(source, "", title).unwrap();
        for format in [Format::Editable, Format::Encrypted] {
            let bytes = format.render(text.clone()).unwrap();
            let copy = sheet_io::load_from_bytes(&bytes).unwrap();
            assert_eq!(copy.encrypted, format == Format::Encrypted);
            assert_eq!(
                copy.body,
                original.body.trim_matches('\n'),
                "{title} {format:?}"
            );
            if original.comment.is_empty() {
                assert!(copy.comment.contains(title));
            } else {
                assert_eq!(copy.comment, original.comment, "{title} {format:?}");
            }
        }
    }
    let edited =
        sheet_io::prepare_export("改过的标题\n======\n1=G\nbpm=95\n3 1", "旧标题", "源文件")
            .unwrap();
    assert!(edited.starts_with("改过的标题\n"));
    assert!(!edited.contains("旧标题"));
    assert!(sheet_io::prepare_export("1 2 3", "原备注", "文件")
        .unwrap()
        .starts_with("原备注\n"));
}

#[test]
fn export_limits_and_filename_validation() {
    for input in ["", "  \n", "仅标题\n======\r\n "] {
        assert!(sheet_io::prepare_export(input, "", "乐谱").is_err());
    }
    let long = sheet_io::prepare_export(&"1 ".repeat(18000), "", "乐谱").unwrap();
    assert!(Format::Encrypted.render(long.clone()).is_err());
    assert!(Format::Editable.render(long).is_ok());
    assert!(Format::Editable
        .render("1".repeat(sheet_io::MAX_SHEET_BYTES))
        .is_err());
    for name in [
        "", ".dms", "../a", r"..\x", "C:foo", "COM1", "AUX.txt", "b?", "a.", ".hidden",
    ] {
        assert!(checked_stem(name).is_err(), "{name}");
    }
    assert_eq!(checked_stem("  练习曲.2.DMS  "), Ok("练习曲.2"));
}

#[test]
fn copies_do_not_overwrite_the_source_or_each_other() {
    let dir = std::env::temp_dir().join(format!(
        "idv-copy-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&dir).unwrap();
    let source = dir.join("原谱.dms");
    std::fs::write(&source, b"original").unwrap();
    let text = sheet_io::prepare_export("1=C\nbpm=90\n1 2 3", "", "原谱").unwrap();
    for (format, n) in [(Format::Encrypted, 2), (Format::Editable, 3)] {
        let data = format.render(text.clone()).unwrap();
        let dest = write_copy(&dir, "原谱.dms", &data).unwrap();
        assert_eq!(dest, dir.join(format!("原谱_{n}.dms")));
        assert_eq!(std::fs::read(&dest).unwrap(), data);
    }
    assert_eq!(std::fs::read(&source).unwrap(), b"original");
    for name in ["原谱.dms", "原谱_2.dms", "原谱_3.dms"] {
        std::fs::remove_file(dir.join(name)).unwrap();
    }
    std::fs::remove_dir(&dir).unwrap();
}

#[test]
fn export_preview_rejects_invalid_names_and_routes_buttons() {
    for (theme, format) in [
        (UiTheme::ManorDark, Format::Encrypted),
        (UiTheme::WarmPaper, Format::Editable),
    ] {
        let ctx = egui::Context::default();
        setup_style(&ctx, theme);
        setup_fonts(&ctx);
        let t = palette(theme);
        let root = Path::new("library");
        let mut export = DmsExport {
            format,
            source: "当前.dms".into(),
            summary: "示例   ·   作者 测试".into(),
            name: "副本".into(),
            dir: root.to_path_buf(),
            dirty: true,
            bytes: vec![0; 100],
        };
        let frame = |form: &mut DmsExport, events| {
            let mut action = Action::None;
            let out = ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(920., 680.))),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    action = ui_modals::themed_modal_card(
                        ctx,
                        "dms_export",
                        egui::vec2(620., 382.),
                        &t,
                        |ui| form.panel(ui, root, &t),
                    );
                },
            );
            (action, out.shapes)
        };
        let click = |form: &mut DmsExport, label: &str| {
            let (_, shapes) = frame(form, vec![]);
            let pos = shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(text) if text.galley.text() == label => {
                        Some(text.pos + text.galley.size() * 0.5)
                    }
                    _ => None,
                })
                .unwrap();
            let mut action = Action::None;
            for pressed in [true, false] {
                action = frame(
                    form,
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: Default::default(),
                        },
                    ],
                )
                .0;
            }
            action
        };
        frame(&mut export, vec![]);
        assert_eq!(click(&mut export, "导出到乐谱库"), Action::Save);
        assert_eq!(click(&mut export, "更换目录…"), Action::Folder);
        export.dir = "other".into();
        assert_eq!(click(&mut export, "改存到乐谱库"), Action::Library);
        assert_eq!(click(&mut export, "导出副本"), Action::Save);
        export.name = "不能/写入".into();
        assert_eq!(click(&mut export, "导出副本"), Action::None);
        assert_eq!(click(&mut export, "取消"), Action::Cancel);
    }
}
