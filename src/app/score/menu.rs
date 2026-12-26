use crate::app::design::{palette, stage_menu_item, Icon};
use crate::app::state::AssistantApp;
use crate::services::document::SheetMode;
use eframe::egui;
use egui::{Rect, Stroke};

#[derive(Default)]
pub(in crate::app) struct ScoreCommands {
    pub(in crate::app) open_file: bool,
    pub(in crate::app) midi_import: bool,
    pub(in crate::app) export_dms: bool,
    pub(in crate::app) publish: bool,
}
impl AssistantApp {
    pub(in crate::app) fn ui_score_menu(
        &mut self,
        ctx: &egui::Context,
        ed_rect: Rect,
        more_btn: Rect,
        blocked: bool,
        commands: &mut ScoreCommands,
    ) {
        let t = palette(self.preferences.ui_theme);
        let has_selection = self.document.current_rel.is_some();
        // ---- `⋯` sheet action popup menu ----------------------------------
        if self.follow.score_more_open && !blocked {
            let menu_w = 212.0_f32;
            let menu_pos = egui::pos2(
                (more_btn.right() - menu_w).max(ed_rect.left() + 8.0),
                ed_rect.top() + 43.0,
            );
            let mut close_menu = false;
            let area_out = egui::Area::new(egui::Id::new("sheet_more_menu"))
                .order(egui::Order::Foreground)
                .fixed_pos(menu_pos)
                .show(ctx, |ui| {
                    egui::Frame::none()
                        .fill(t.surface)
                        .stroke(Stroke::new(1.0_f32, t.border))
                        .rounding(9.0)
                        .inner_margin(egui::Margin::same(5.0))
                        .show(ui, |ui| {
                            ui.set_min_width(196.0);
                            ui.set_max_width(196.0);
                            let can_pub =
                                has_selection && self.document.sheet_mode == SheetMode::Normal;
                            if stage_menu_item(ui, "导出加密 DMS…", Some(Icon::Lock), can_pub, &t)
                                .on_hover_text(if !has_selection {
                                    "请先选择乐谱"
                                } else if !can_pub {
                                    "当前乐谱已经加密"
                                } else {
                                    "生成 DoMiSo 二进制副本，保留原文件"
                                })
                                .clicked()
                                && can_pub
                            {
                                commands.publish = true;
                                close_menu = true;
                            }
                            ui.add_space(2.0);
                            if stage_menu_item(
                                ui,
                                "导出未加密 DMS…",
                                Some(Icon::Export),
                                has_selection,
                                &t,
                            )
                            .on_hover_text("生成可编辑的 UTF-8 文本副本，保留原文件")
                            .clicked()
                                && has_selection
                            {
                                commands.export_dms = true;
                                close_menu = true;
                            }
                            ui.add_space(2.0);
                            if stage_menu_item(ui, "导入 MIDI 谱面…", Some(Icon::Import), true, &t)
                                .clicked()
                            {
                                commands.midi_import = true;
                                close_menu = true;
                            }
                            ui.add_space(2.0);
                            if stage_menu_item(ui, "导入其他乐谱…", Some(Icon::Folder), true, &t)
                                .clicked()
                            {
                                commands.open_file = true;
                                close_menu = true;
                            }
                            ui.separator();
                            if stage_menu_item(ui, "打开乐谱目录", Some(Icon::Folder), true, &t)
                                .clicked()
                            {
                                self.open_library_folder(None);
                                close_menu = true;
                            }
                        });
                });
            if close_menu || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.follow.score_more_open = false;
            } else if ctx.input(|i| i.pointer.any_pressed()) {
                // Close when clicking outside the popup and its toggle button.
                let menu_rect = area_out.response.rect;
                let inside = ctx.input(|i| {
                    i.pointer
                        .interact_pos()
                        .map(|pos| {
                            menu_rect.expand(6.0).contains(pos)
                                || more_btn.expand(4.0).contains(pos)
                        })
                        .unwrap_or(true)
                });
                if !inside {
                    self.follow.score_more_open = false;
                }
            }
        } else {
            self.follow.score_more_open = false;
        }
    }
}
