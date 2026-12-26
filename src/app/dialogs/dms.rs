//! 明文与加密 DMS 共用导出预览。只写新副本，保留当前选曲与编辑状态。

use crate::app::design::{
    draw_button, draw_window_button_themed, paint_icon_scaled, palette, t_primary, t_secondary,
    title_font, truncate_galley, Icon, Palette,
};
#[cfg(test)]
use crate::app::design::{setup_fonts, setup_style, UiTheme};
use crate::app::file_dialogs::Picker;
use crate::app::settings as ui_modals;
use crate::app::state::AssistantApp;
use crate::domain::document::format as sheet_io;
use crate::domain::document::song_info::Field;
use crate::services::document::SheetMode;
use eframe::egui;
#[cfg(test)]
use egui::Pos2;
use egui::{Align2, FontId, Rect, Rounding, Sense, Stroke};
use std::path::{Path, PathBuf};

#[cfg(test)]
use crate::services::library::builtin::BUILTIN_SHEETS;

pub(in crate::app) use crate::services::transfer::dms::Format;
use crate::services::transfer::dms::{checked_stem, write_copy};
pub(in crate::app) struct DmsExport {
    format: Format,
    source: String,
    summary: String,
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
        p.text(
            at(34., 15.),
            Align2::LEFT_CENTER,
            self.format.title(),
            title_font(22.),
            t.text,
        );
        let close = Rect::from_center_size(at(width - 14., 15.), egui::vec2(28., 28.));
        if draw_window_button_themed(ui, close, "dms_close", true, t).clicked() {
            action = Action::Cancel;
        }
        let info = Rect::from_min_size(at(0., 44.), egui::vec2(width, 100.));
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
        line(14., 93., &self.summary, 12.5, t.body, width - 28.);
        line(
            14.,
            120.,
            desc,
            12.,
            if encrypted { t.warn } else { t.muted },
            width - 28.,
        );
        ui.interact(info, ui.id().with("export_summary"), Sense::hover())
            .on_hover_text(format!("{}\n{}", self.source, self.summary));
        line(0., 176., "文件名", 12., t.text, 72.);
        let field = Rect::from_min_size(at(78., 160.), egui::vec2(width - 128., 32.));
        ui.scope_builder(egui::UiBuilder::new().max_rect(field), |ui| {
            ui.add_sized(
                field.size(),
                egui::TextEdit::singleline(&mut self.name)
                    .vertical_align(egui::Align::Center)
                    .id_salt("dms_name")
                    .font(FontId::proportional(13.)),
            );
        });
        line(width - 44., 176., ".dms", 12., t.body, 44.);
        line(0., 225., "保存位置", 12., t.text, 72.);
        let folder = self.dir.display().to_string();
        line(78., 225., &folder, 11.5, t.body, width - 178.);
        ui.interact(
            Rect::from_min_size(at(78., 209.), egui::vec2(width - 178., 32.)),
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
            209.,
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
            265.,
            valid.err().unwrap_or(note),
            11.5,
            if valid.is_err() { t.warn } else { t.muted },
            width,
        );
        p.line_segment(
            [at(0., 288.), at(width, 288.)],
            Stroke::new(1_f32, t.border_soft),
        );
        let in_library = self.dir.starts_with(root);
        if self.dir != root
            && button(
                "dms_root",
                0.,
                304.,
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
            304.,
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
            304.,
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
    pub(in crate::app) fn open_dms_export(&mut self, format: Format) {
        if self.document.sheet_mode == SheetMode::Cipher && format == Format::Encrypted {
            self.show_msg("无法重复加密", "当前乐谱已经加密，请选择可编辑的乐谱。");
            return;
        }
        let Some(source) = self.document.current_path.as_deref() else {
            self.show_msg("请选择乐谱", "请先在乐谱库中选择要导出的乐谱。");
            return;
        };
        let title = source
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("未命名乐谱");
        let bytes = match sheet_io::prepare_export(
            &self.document.plain_content,
            &self.document.comment_header,
            title,
        )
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
        self.shell.dms_export = Some(DmsExport {
            format,
            bytes,
            name,
            dirty: self.document.dirty,
            dir: self.catalog.library.root.clone(),
            summary: {
                let info = &self.document.song_info;
                [
                    if info.title().is_empty() {
                        title
                    } else {
                        info.title()
                    }
                    .to_owned(),
                    info.credits(),
                    if info.value(Field::Instrument).is_empty() {
                        String::new()
                    } else {
                        format!("试听音色 {}", info.value(Field::Instrument))
                    },
                ]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("   ·   ")
            },
            source: source
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
        });
    }

    pub(in crate::app) fn ui_dms_export(&mut self, ctx: &egui::Context) {
        let Some(export) = self.shell.dms_export.as_mut() else {
            return;
        };
        let root = &self.catalog.library.root;
        let t = palette(self.preferences.ui_theme);
        let action =
            ui_modals::themed_modal_card(ctx, "dms_export", egui::vec2(620., 382.), &t, |ui| {
                export.panel(ui, root, &t)
            });
        if self.shell.dialog.is_some() {
            return;
        }
        if action == Action::Cancel || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.shell.dms_export = None;
            return;
        }
        match action {
            Action::Library => export.dir = root.clone(),
            Action::Folder => match Picker::Export.pick(&self.preferences.ini_path) {
                Ok(mut paths) => {
                    if let Some(dir) = paths.pop() {
                        export.dir = dir;
                    }
                }
                Err(e) => self.show_msg("选择导出目录失败", &e.to_string()),
            },
            Action::Save => {
                let path = match write_copy(&export.dir, &export.name, &export.bytes) {
                    Ok(path) => path,
                    Err(e) => {
                        self.show_msg("导出失败", &e);
                        return;
                    }
                };
                self.shell.dms_export = None;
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
mod tests;
