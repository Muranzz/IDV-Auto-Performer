//! 明文与加密 DMS 共用导出预览。只写新副本，保留当前选曲与编辑状态。

use super::*;
use std::io::{self, Write};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Format {
    Editable,
    Encrypted,
}

impl Format {
    fn title(self) -> &'static str {
        match self {
            Self::Editable => "导出未加密 DMS",
            Self::Encrypted => "导出加密 DMS",
        }
    }

    fn render(self, text: String) -> Result<Vec<u8>, String> {
        let bytes = match self {
            Self::Editable => text.into_bytes(),
            Self::Encrypted => encrypt::encrypt_dms(&text, encrypt::random_key())?,
        };
        if bytes.len() >= sheet_io::MAX_SHEET_BYTES {
            return Err("文件达到乐谱库的 256 KiB 上限，请精简或分段后导出。".into());
        }
        Ok(bytes)
    }
}

/// 只接受文件名。目录由文件夹选择器指定，避免名称改变写入位置。
fn checked_stem(name: &str) -> Result<&str, &'static str> {
    let name = name.trim();
    let stem = match name.rsplit_once('.') {
        Some((stem, ext)) if ext.eq_ignore_ascii_case("dms") => stem.trim(),
        _ => name,
    };
    if stem.is_empty() || stem.starts_with('.') || stem.ends_with('.') {
        return Err("请输入有效的文件名，开头和结尾不能是点。");
    }
    if stem
        .chars()
        .any(|c| c.is_control() || r#"<>:"/\|?*"#.contains(c))
    {
        return Err("文件名不能包含路径分隔符、冒号、引号或其他特殊符号。");
    }
    if stem.encode_utf16().count() > 240 {
        return Err("文件名过长，请缩短后重试。");
    }
    let first = stem
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    if matches!(
        first.as_str(),
        "CON" | "AUX" | "PRN" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|prefix| {
        first.strip_prefix(*prefix).is_some_and(|n| {
            matches!(
                n,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    }) {
        return Err("这是 Windows 保留名称，请换一个文件名。");
    }
    Ok(stem)
}

/// 预选的路径也可能被其他进程抢先创建。新文件独占创建，冲突时自动编号。
pub(super) fn write_copy(dir: &Path, name: &str, data: &[u8]) -> Result<PathBuf, String> {
    let stem = checked_stem(name)?;
    std::fs::create_dir_all(dir).map_err(|e| format!("无法创建目录\n{}\n{e}", dir.display()))?;
    for _ in 0..16 {
        let path = encrypt::unique_publish_path(dir, stem);
        let mut file = match std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)
        {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("无法创建文件\n{}\n{e}", path.display())),
        };
        if let Err(e) = file.write_all(data).and_then(|_| file.flush()) {
            drop(file);
            let _ = std::fs::remove_file(&path);
            return Err(format!("写入失败\n{}\n{e}", path.display()));
        }
        return Ok(path);
    }
    Err("同名文件过多，请更换文件名。".into())
}

pub(super) struct DmsExport {
    format: Format,
    source: String,
    name: String,
    dir: PathBuf,
    dirty: bool,
    bytes: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
enum Action {
    None,
    Cancel,
    Folder,
    Library,
    Save,
}

impl DmsExport {
    fn panel(&mut self, ui: &mut egui::Ui, root: &Path, t: &Palette) -> Action {
        let mut action = Action::None;
        let r = ui.max_rect();
        let p = ui.painter().clone();
        let at = |x, y| r.min + egui::vec2(x, y);
        let width = r.width();
        let encrypted = self.format == Format::Encrypted;
        let line = |x, y, text: &str, size, color, max_w| {
            let g = truncate_galley(&p, text, FontId::proportional(size), color, max_w);
            p.galley(at(x, y - g.size().y * 0.5), g, color);
        };
        paint_icon_scaled(
            &p,
            if encrypted { Icon::Lock } else { Icon::Export },
            at(12., 15.),
            1.,
            t.accent,
        );
        line(34., 15., self.format.title(), 17., t.text, width - 78.);
        let close = Rect::from_center_size(at(width - 14., 15.), egui::vec2(28., 28.));
        if draw_window_button_themed(ui, close, "dms_close", true, t).clicked() {
            action = Action::Cancel;
        }
        let info = Rect::from_min_size(at(0., 44.), egui::vec2(width, 74.));
        p.rect_filled(info, Rounding::same(10.), t.inset);
        line(14., 66., &self.source, 13., t.text, width - 140.);
        p.text(
            at(width - 14., 66.),
            Align2::RIGHT_CENTER,
            format!("{:.2} KiB", self.bytes.len() as f64 / 1024.),
            FontId::monospace(12.),
            t.accent,
        );
        let desc = if encrypted {
            "DoMiSo 二进制格式 · 正谱加密，标题和备注仍为明文"
        } else {
            "UTF-8 纯文本 · 可直接查看、编辑和再次导入"
        };
        line(14., 93., desc, 11.5, t.body, width - 28.);
        line(0., 150., "文件名", 12., t.text, 72.);
        let field = Rect::from_min_size(at(78., 134.), egui::vec2(width - 128., 32.));
        ui.scope_builder(egui::UiBuilder::new().max_rect(field), |ui| {
            ui.add_sized(
                field.size(),
                egui::TextEdit::singleline(&mut self.name)
                    .id_salt("dms_name")
                    .font(FontId::proportional(13.)),
            );
        });
        line(width - 44., 150., ".dms", 12., t.body, 44.);
        line(0., 199., "保存位置", 12., t.text, 72.);
        let folder = self.dir.display().to_string();
        line(78., 199., &folder, 11.5, t.body, width - 178.);
        ui.interact(
            Rect::from_min_size(at(78., 183.), egui::vec2(width - 178., 32.)),
            ui.id().with("dms_path"),
            Sense::hover(),
        )
        .on_hover_text(&folder);
        let button = |id: &str, x, y, w, label, style, enabled| {
            draw_button(
                ui,
                egui::Id::new(id),
                Rect::from_min_size(at(x, y), egui::vec2(w, 32.)),
                label,
                None,
                style,
                enabled,
                12.,
                8.,
            )
            .clicked()
        };
        if button(
            "dms_folder",
            width - 90.,
            183.,
            90.,
            "更换目录…",
            t_secondary(t),
            true,
        ) {
            action = Action::Folder;
        }
        let valid = checked_stem(&self.name);
        let note = if self.dirty {
            "副本包含尚未保存的编辑。原文件保持不变，同名时自动编号。"
        } else {
            "保留原文件和当前选曲。同名副本将自动添加编号。"
        };
        line(
            0.,
            239.,
            valid.err().unwrap_or(note),
            11.5,
            if valid.is_err() { t.warn } else { t.muted },
            width,
        );
        p.line_segment(
            [at(0., 262.), at(width, 262.)],
            Stroke::new(1_f32, t.border_soft),
        );
        let in_library = self.dir.starts_with(root);
        if self.dir != root
            && button(
                "dms_root",
                0.,
                278.,
                118.,
                "改存到乐谱库",
                t_secondary(t),
                true,
            )
        {
            action = Action::Library;
        }
        if button(
            "dms_cancel",
            width - 218.,
            278.,
            80.,
            "取消",
            t_secondary(t),
            true,
        ) {
            action = Action::Cancel;
        }
        if button(
            "dms_write",
            width - 128.,
            278.,
            128.,
            if in_library {
                "导出到乐谱库"
            } else {
                "导出副本"
            },
            t_primary(t),
            valid.is_ok(),
        ) && valid.is_ok()
        {
            action = Action::Save;
        }
        action
    }
}

impl AssistantApp {
    pub(super) fn open_dms_export(&mut self, format: Format) {
        if self.sheet_mode == SheetMode::Cipher && format == Format::Encrypted {
            self.show_msg("无法重复加密", "当前乐谱已经加密，请选择可编辑的乐谱。");
            return;
        }
        let Some(source) = self.current_path.as_deref() else {
            self.show_msg("请选择乐谱", "请先在乐谱库中选择要导出的乐谱。");
            return;
        };
        let title = source
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("未命名乐谱");
        let bytes = match sheet_io::prepare_export(&self.plain_content, &self.comment_header, title)
            .and_then(|text| format.render(text))
        {
            Ok(bytes) => bytes,
            Err(e) => {
                self.show_msg("无法导出", &e);
                return;
            }
        };
        let suffix = match format {
            Format::Encrypted => "（加密）",
            Format::Editable => "（可编辑）",
        };
        let name = format!("{}{suffix}", title.chars().take(100).collect::<String>());
        self.dms_export = Some(DmsExport {
            format,
            bytes,
            name,
            dirty: self.dirty,
            dir: self.library.root.clone(),
            source: source
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
        });
    }

    pub(super) fn ui_dms_export(&mut self, ctx: &egui::Context) {
        let Some(export) = self.dms_export.as_mut() else {
            return;
        };
        let root = &self.library.root;
        let t = palette(self.ui_theme);
        let action =
            ui_modals::themed_modal_card(ctx, "dms_export", egui::vec2(588., 356.), &t, |ui| {
                export.panel(ui, root, &t)
            });
        if self.dialog.is_some() {
            return;
        }
        if action == Action::Cancel || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.dms_export = None;
            return;
        }
        match action {
            Action::Library => export.dir = root.clone(),
            Action::Folder => {
                if let Some(dir) = rfd::FileDialog::new()
                    .set_title("选择 DMS 导出目录")
                    .set_directory(&export.dir)
                    .pick_folder()
                {
                    export.dir = dir;
                }
            }
            Action::Save => {
                let path = match write_copy(&export.dir, &export.name, &export.bytes) {
                    Ok(path) => path,
                    Err(e) => {
                        self.show_msg("导出失败", &e);
                        return;
                    }
                };
                self.dms_export = None;
                let info = if path.starts_with(root) {
                    // 仅刷新列表，切换到副本会触发 open_sheet 自动保存原文件。
                    self.request_rescan(ctx);
                    "已写入乐谱库，当前选曲保持不变。"
                } else {
                    "已保存副本。"
                };
                self.show_msg("导出成功", &format!("{info}\n\n{}", path.display()));
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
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
                            egui::vec2(588., 356.),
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
}
