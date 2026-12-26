//! Experimental MIDI import modal and conversion workflow:
//! pick `.mid` -> adjust track/key/BPM/mode options -> preview conversion stats
//! -> write an unencrypted UTF-8 `.dms` text sheet into the library -> audition,
//! proofread and publish (encrypted DoMiSo export remains optional).

#[cfg(test)]
use crate::app::design::{setup_fonts, UiTheme};
use crate::app::file_dialogs::Picker;
use crate::app::settings as ui_modals;
use crate::app::state::AssistantApp;
use crate::domain::document::format as sheet_io;
use crate::domain::midi_import::KEY_NAMES;
use crate::domain::score::ahk_num;
use crate::infra::logging;
use crate::services::library;
use crate::services::transfer::midi;
use eframe::egui;
use egui::{Align2, Color32, FontFamily, FontId, Rect, Rounding, Sense, Stroke};
use std::path::{Path, PathBuf};
use std::sync::Arc;

mod form;
pub(in crate::app) use form::MidiImportForm;

use crate::app::design::{
    draw_button, draw_window_button_themed, paint_icon_scaled, palette, t_primary, t_secondary,
    t_teal_outline, title_font, truncate_galley, Icon, Palette,
};

/// True for `.mid` / `.midi` file paths (case-insensitive).
pub(in crate::app) fn is_midi_path(p: &Path) -> bool {
    p.extension()
        .map(|ext| {
            let e = ext.to_string_lossy().to_ascii_lowercase();
            e == "mid" || e == "midi"
        })
        .unwrap_or(false)
}

fn midi_file_area(ui: &mut egui::Ui, rect: Rect, error: Option<&str>, t: &Palette) -> bool {
    let response = ui
        .interact(rect, egui::Id::new("midi_file_area"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    let color = if error.is_some() { t.warn } else { t.accent };
    let center = rect.center();
    p.rect_filled(
        rect,
        Rounding::same(12.),
        if response.hovered() {
            t.accent_soft
        } else {
            t.surface
        },
    );
    p.rect_stroke(
        rect,
        Rounding::same(12.),
        Stroke::new(
            1.0_f32,
            if response.hovered() {
                color
            } else {
                t.border_soft
            },
        ),
    );
    paint_icon_scaled(p, Icon::Import, center - egui::vec2(0., 65.), 1.55, color);
    p.text(
        center - egui::vec2(0., 21.),
        Align2::CENTER_CENTER,
        if error.is_some() {
            "无法导入这个文件，点击重新选择"
        } else {
            "点击选择文件，或将 MIDI 拖到这里"
        },
        FontId::proportional(15.),
        t.text,
    );
    let detail = error.unwrap_or("支持 .mid 和 .midi 文件，最大 64 MB");
    let g = truncate_galley(
        p,
        detail,
        FontId::proportional(12.),
        if error.is_some() { t.warn } else { t.muted },
        rect.width() - 40.,
    );
    p.galley(center + egui::vec2(-g.size().x * 0.5, 3.), g, t.muted);
    let button = Rect::from_center_size(center + egui::vec2(0., 61.), egui::vec2(142., 34.));
    p.rect_filled(button, Rounding::same(8.), t.accent);
    p.text(
        button.center(),
        Align2::CENTER_CENTER,
        "选择 MIDI 文件…",
        FontId::proportional(12.5),
        Color32::WHITE,
    );
    let clicked = response.clicked();
    if let Some(e) = error {
        response.on_hover_text(e);
    }
    clicked
}

#[cfg(test)]
mod tests;
impl AssistantApp {
    /// Open the MIDI import modal (optionally loading a specific `.mid` file).
    pub(in crate::app) fn open_midi_import_dialog(&mut self, path: Option<PathBuf>) {
        self.shell.midi_form = MidiImportForm::with_defaults(&self.preferences.settings.import);
        if let Some(p) = path {
            self.load_midi_into_form(p);
        }
    }

    pub(in crate::app) fn btn_midi_import_clicked(&mut self) {
        self.open_midi_import_dialog(None);
    }

    fn pick_midi_file_for_form(&mut self) {
        match Picker::Midi.pick(&self.preferences.ini_path) {
            Ok(mut paths) => {
                if let Some(path) = paths.pop() {
                    self.load_midi_into_form(path);
                }
            }
            Err(e) => self.show_msg("选择 MIDI 文件失败", &e.to_string()),
        }
    }

    pub(in crate::app) fn load_midi_into_form(&mut self, path: PathBuf) {
        let form = &mut self.shell.midi_form;
        if form.track_choice >= 2 {
            form.track_choice = usize::from(self.preferences.settings.import.all_tracks);
        }
        form.preview = None;
        form.title = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        form.author.clear();
        form.error = None;
        form.parsed = None;
        match midi::read(&path) {
            Ok(parsed) => {
                form.source_path = Some(path);
                form.parsed = Some(Arc::new(parsed));
                form.preview_dirty = true;
                form.refresh_preview();
            }
            Err(e) => {
                form.source_path = Some(path);
                logging::write(&format!("MIDI 导入失败：{e}"), 0);
                form.error = Some(e);
            }
        }
    }

    /// Persist the converted jianpu into the library and open it in the editor
    /// so the user can immediately audition, edit and publish it.
    fn commit_midi_import(&mut self, ctx: &egui::Context) {
        if self.shell.midi_form.preview_dirty {
            self.shell.midi_form.refresh_preview();
        }
        let Some(Ok(res)) = self.shell.midi_form.preview.clone() else {
            return;
        };
        let Some(stem) = self
            .shell
            .midi_form
            .source_path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().to_string())
        else {
            return;
        };
        let form = &self.shell.midi_form;
        let document = match midi::prepare(&res, &form.title, &form.author) {
            Ok(doc) => doc,
            Err(e) => {
                self.show_msg("无法保存曲目信息", e);
                return;
            }
        };
        if let Err(e) = sheet_io::load_from_bytes(document.as_bytes()) {
            self.show_msg("导入失败", &e);
            return;
        }
        if self.document.dirty && !self.save_current_sheet() {
            return;
        }
        let root = self.catalog.library.root.clone();
        let dest = match midi::store(&root, &stem, &document) {
            Ok(path) => path,
            Err(e) => {
                self.show_msg("导入失败", &e);
                return;
            }
        };
        let rel = library::normalize_rel(&root, &dest);
        logging::write(
            &format!(
                "MIDI 导入简谱：{} -> {}（保留 {}/{} 音符）",
                self.shell
                    .midi_form
                    .source_path
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default(),
                rel,
                res.kept_notes,
                res.original_notes
            ),
            0,
        );
        self.shell.midi_form.open = false;
        if !self.switch_sheet(&dest, &rel) {
            return;
        }
        self.catalog.pending_select = Some(rel);
        self.request_rescan(ctx);
        self.show_msg(
            "MIDI 转换完成（实验版）",
            &format!(
                "已生成未加密 DMS 简谱并加入乐谱库（保留 {} / {} 个音符）。\n\n请先点击「试听」确认效果，点击「编辑」人工校对节奏、调号与和弦后可直接保存；含 & 延音的谱面在旧版 DoMiSo 中可能重复起音。",
                res.kept_notes, res.original_notes
            ),
        );
    }

    pub(in crate::app) fn ui_midi_import(&mut self, ctx: &egui::Context) {
        if !self.shell.midi_form.open {
            return;
        }
        if self.shell.midi_form.preview_dirty {
            self.shell.midi_form.refresh_preview();
        }
        let icon_id = self.shell.icon_tex.as_ref().map(|t| t.id());
        let outer_t = palette(self.preferences.ui_theme);
        let form_theme = self.preferences.ui_theme;
        let (close, pick, commit, changed) = ui_modals::themed_modal_card(
            ctx,
            "midi_import_modal",
            egui::vec2(
                720.0,
                if self.shell.midi_form.parsed.is_some() {
                    608.
                } else {
                    444.
                },
            ),
            &outer_t,
            |ui| {
                let form = &mut self.shell.midi_form;
                let t = palette(form_theme);
                let r = ui.max_rect();
                let p = ui.painter().clone();
                let prop = FontFamily::Proportional;
                let l = r.left();
                let rr = r.right();
                let cw = r.width();

                // Header
                if let Some(id) = icon_id {
                    p.image(
                        id,
                        Rect::from_min_size(egui::pos2(l, r.top()), egui::vec2(34.0, 34.0)),
                        Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
                p.text(
                    egui::pos2(l + 44.0, r.top() - 1.0),
                    Align2::LEFT_TOP,
                    "导入 MIDI（实验版）",
                    title_font(20.),
                    t.text,
                );
                p.text(
                    egui::pos2(l + 44.0, r.top() + 24.0),
                    Align2::LEFT_TOP,
                    if form.parsed.is_some() {
                        "调整选轨和量化参数，确认保留音符及越界处理结果"
                    } else {
                        "选择文件后可预览 36 键适配效果"
                    },
                    FontId::new(11.0, prop.clone()),
                    t.muted,
                );
                let close_x = draw_window_button_themed(
                    ui,
                    Rect::from_center_size(
                        egui::pos2(rr - 12.0, r.top() + 13.0),
                        egui::vec2(26.0, 26.0),
                    ),
                    "midi_import_close_x",
                    true,
                    &t,
                )
                .clicked();
                let hdr_line = r.top() + 44.0;
                p.line_segment(
                    [egui::pos2(l, hdr_line), egui::pos2(rr, hdr_line)],
                    Stroke::new(1.0_f32, t.border_soft),
                );

                let mut y = hdr_line + 12.0;
                let mut pick = false;
                let mut changed = false;

                if let Some(path) = form.source_path.as_ref() {
                    p.text(
                        egui::pos2(l, y + 15.0),
                        Align2::LEFT_CENTER,
                        "MIDI 文件",
                        FontId::new(12.0, prop.clone()),
                        t.body,
                    );
                    let pick_rect =
                        Rect::from_min_size(egui::pos2(rr - 110.0, y), egui::vec2(110.0, 30.0));
                    let file_label = path
                        .file_name()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| path.display().to_string());
                    let fg_g = truncate_galley(
                        &p,
                        &file_label,
                        FontId::new(12.0, prop.clone()),
                        t.text,
                        pick_rect.left() - 116.0 - (l + 68.0),
                    );
                    p.galley(
                        egui::pos2(l + 68.0, y + 15.0 - fg_g.size().y / 2.0),
                        fg_g,
                        t.text,
                    );
                    ui.interact(
                        Rect::from_min_size(egui::pos2(l + 68., y), egui::vec2(cw - 296., 30.)),
                        ui.id().with("midi_filename"),
                        Sense::hover(),
                    )
                    .on_hover_text(path.display().to_string());
                    if draw_button(
                        ui,
                        egui::Id::new("midi_import_pick"),
                        pick_rect,
                        "更换文件…",
                        None,
                        t_teal_outline(&t),
                        true,
                        12.0,
                        8.0,
                    )
                    .clicked()
                    {
                        pick = true;
                    }
                    y += 40.0;
                }

                if let Some(file) = form.parsed.clone() {
                    (y, changed) = options::draw(ui, form, &file, y, &t);
                    // 标题和署名只在写入时合并，输入文字无需重新转换整首 MIDI。
                    for (i, (label, value, hint)) in [
                        ("曲名", &mut form.title, "默认使用文件名"),
                        ("作者", &mut form.author, "制谱者（选填）"),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let x = l + if i == 0 { 0. } else { 284. };
                        let width = if i == 0 { 222. } else { cw - 320. };
                        p.text(
                            egui::pos2(x, y + 15.),
                            Align2::LEFT_CENTER,
                            label,
                            FontId::proportional(12.),
                            t.body,
                        );
                        let field =
                            Rect::from_min_size(egui::pos2(x + 36., y), egui::vec2(width, 30.));
                        ui.scope_builder(egui::UiBuilder::new().max_rect(field), |ui| {
                            ui.add_sized(
                                field.size(),
                                egui::TextEdit::singleline(value)
                                    .vertical_align(egui::Align::Center)
                                    .id_salt(("midi_meta", i, &form.source_path))
                                    .hint_text(hint)
                                    .font(FontId::proportional(12.5)),
                            );
                        });
                    }
                    y += 42.;
                    preview::draw(ui, form, y, &t);
                } else {
                    pick |= midi_file_area(
                        ui,
                        Rect::from_min_size(egui::pos2(l, y), egui::vec2(cw, r.bottom() - y - 72.)),
                        form.error.as_deref(),
                        &t,
                    );
                }

                // Footer
                let foot_line = r.bottom() - 54.0;
                p.line_segment(
                    [egui::pos2(l, foot_line), egui::pos2(rr, foot_line)],
                    Stroke::new(1.0_f32, t.border_soft),
                );
                p.text(
                    egui::pos2(l, r.bottom() - 27.0),
                    Align2::LEFT_CENTER,
                    "生成可编辑的 DMS 副本，原 MIDI 文件保持不变",
                    FontId::new(11.0, prop.clone()),
                    t.muted,
                );
                let ok_rect = Rect::from_min_size(
                    egui::pos2(rr - 124.0, r.bottom() - 44.0),
                    egui::vec2(124.0, 34.0),
                );
                let cancel_rect = Rect::from_min_size(
                    egui::pos2(ok_rect.left() - 10.0 - 76.0, r.bottom() - 44.0),
                    egui::vec2(76.0, 34.0),
                );
                let can_commit = matches!(form.preview, Some(Ok(_)));
                let commit = draw_button(
                    ui,
                    egui::Id::new("midi_import_commit"),
                    ok_rect,
                    "生成并载入简谱",
                    None,
                    t_primary(&t),
                    can_commit,
                    12.5,
                    8.0,
                )
                .clicked()
                    && can_commit;
                let cancel = draw_button(
                    ui,
                    egui::Id::new("midi_import_cancel"),
                    cancel_rect,
                    "取消",
                    None,
                    t_secondary(&t),
                    true,
                    12.5,
                    8.0,
                )
                .clicked();

                (close_x || cancel, pick, commit, changed)
            },
        );

        if changed {
            self.shell.midi_form.refresh_preview();
        }
        if close || (self.shell.dialog.is_none() && ctx.input(|i| i.key_pressed(egui::Key::Escape)))
        {
            self.shell.midi_form.open = false;
            return;
        }
        if pick {
            self.pick_midi_file_for_form();
        } else if commit {
            self.commit_midi_import(ctx);
        }
    }
}

mod options;
mod preview;
