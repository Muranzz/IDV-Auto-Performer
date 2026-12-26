use super::menu::ScoreCommands;
use crate::app::design::{
    draw_button, paint_card, palette, t_accent_outline, t_primary, t_secondary, t_teal_outline,
    Palette,
};
use crate::app::dialogs::song as song_ui;
use crate::app::state::AssistantApp;
use crate::services::document::SheetMode;
use crate::services::library::SheetMeta;
use eframe::egui;
use egui::{Align2, Color32, FontFamily, FontId, Rect, Rounding, Sense, Stroke};

fn draw_stage_tab(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    id: &str,
    rect: Rect,
    label: &str,
    active: bool,
    t: &Palette,
) -> egui::Response {
    let resp = ui
        .interact(rect, egui::Id::new(id), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.hovered() && !active {
        p.rect_filled(
            rect.shrink2(egui::vec2(2.0, 6.0)),
            Rounding::same(5.0),
            t.surface,
        );
    }
    let col = if active {
        t.accent
    } else if resp.hovered() {
        t.text
    } else {
        t.muted
    };
    p.text(
        egui::pos2(rect.center().x, rect.center().y - 1.0),
        Align2::CENTER_CENTER,
        label,
        FontId::new(13.0, FontFamily::Proportional),
        col,
    );
    if active {
        p.rect_filled(
            Rect::from_min_max(
                egui::pos2(rect.left() + 8.0, rect.bottom() - 2.0),
                egui::pos2(rect.right() - 8.0, rect.bottom()),
            ),
            Rounding::same(2.0),
            t.accent,
        );
    }
    resp
}

impl AssistantApp {
    pub(in crate::app) fn ui_score_panel(
        &mut self,
        ui: &mut egui::Ui,
        ed_rect: Rect,
        blocked: bool,
        cur: Option<&SheetMeta>,
    ) -> ScoreCommands {
        let t = palette(self.preferences.ui_theme);
        let p = ui.painter().clone();
        let prop = FontFamily::Proportional;
        let ctx = ui.ctx().clone();
        let icon_id = self.shell.icon_tex.as_ref().map(|t| t.id());
        let has_selection = self.document.current_rel.is_some();
        let mut commands = ScoreCommands::default();
        // ---- Score card (design underline tabs + right compact actions) ----
        paint_card(&p, ed_rect, 10.0, t.card, Some((t.border_soft, 1.0)), false);
        p.line_segment(
            [
                egui::pos2(ed_rect.left(), ed_rect.top() + 41.0),
                egui::pos2(ed_rect.right(), ed_rect.top() + 41.0),
            ],
            Stroke::new(1.0_f32, t.border_soft),
        );
        let l_hdr = ed_rect.left() + 12.0;
        let r_hdr = ed_rect.right() - 12.0;
        let l_ed = ed_rect.left() + 10.0;
        let r_ed = ed_rect.right() - 10.0;

        let tab1_rect =
            Rect::from_min_size(egui::pos2(l_hdr, ed_rect.top()), egui::vec2(68.0, 41.0));
        let tab2_rect = Rect::from_min_size(
            egui::pos2(tab1_rect.right() + 2.0, ed_rect.top()),
            egui::vec2(68.0, 41.0),
        );
        if draw_stage_tab(
            ui,
            &p,
            "score_tab_follow",
            tab1_rect,
            "演奏跟谱",
            self.follow.score_follow_view,
            &t,
        )
        .clicked()
            && !blocked
        {
            self.document.editing = false;
            self.follow.score_follow_view = true;
            self.follow.score_more_open = false;
        }
        if draw_stage_tab(
            ui,
            &p,
            "score_tab_raw",
            tab2_rect,
            "原谱文本",
            !self.follow.score_follow_view,
            &t,
        )
        .clicked()
            && !blocked
        {
            self.follow.score_follow_view = false;
            self.follow.score_more_open = false;
        }

        let mut edit_toggle = false;
        let mut save_clicked = false;
        // 只读乐谱保留曲目信息及更多操作。
        let head_btn_y = ed_rect.top() + 7.5;
        let more_btn =
            Rect::from_min_size(egui::pos2(r_hdr - 27.0, head_btn_y), egui::vec2(27.0, 26.0));
        if has_selection {
            let offset = if self.document.sheet_mode == SheetMode::Normal {
                118.
            } else {
                6.
            };
            let info_btn = Rect::from_min_size(
                egui::pos2(more_btn.left() - offset - 82., head_btn_y),
                egui::vec2(82., 26.),
            );
            if draw_button(
                ui,
                ui.id().with("song_details"),
                info_btn,
                "曲目信息",
                None,
                t_secondary(&t),
                !blocked,
                12.,
                6.,
            )
            .on_hover_text("查看署名、来源和试听音色")
            .clicked()
            {
                self.follow.score_more_open = false;
                self.shell.song_form = Some(song_ui::SongForm {
                    info: self.document.song_info.clone(),
                    error: None,
                });
            }
        }
        if has_selection && self.document.sheet_mode == SheetMode::Normal {
            let save_btn = Rect::from_min_size(
                egui::pos2(more_btn.left() - 6.0 - 48.0, head_btn_y),
                egui::vec2(48.0, 26.0),
            );
            let edit_btn = Rect::from_min_size(
                egui::pos2(save_btn.left() - 6.0 - 52.0, head_btn_y),
                egui::vec2(52.0, 26.0),
            );
            if draw_button(
                ui,
                egui::Id::new("sheet_save"),
                save_btn,
                "保存",
                None,
                if self.document.dirty {
                    t_primary(&t)
                } else {
                    t_secondary(&t)
                },
                !blocked && self.document.dirty,
                11.0,
                6.0,
            )
            .clicked()
            {
                save_clicked = true;
            }
            if draw_button(
                ui,
                egui::Id::new("sheet_edit_toggle"),
                edit_btn,
                if self.document.editing {
                    "完成"
                } else {
                    "编辑"
                },
                None,
                if self.document.editing {
                    t_accent_outline(&t)
                } else {
                    t_secondary(&t)
                },
                !blocked,
                11.0,
                6.0,
            )
            .clicked()
            {
                edit_toggle = true;
            }
        }

        let more_btn_resp = draw_button(
            ui,
            egui::Id::new("sheet_more_btn"),
            more_btn,
            "",
            None,
            if self.follow.score_more_open {
                t_accent_outline(&t)
            } else {
                t_secondary(&t)
            },
            !blocked,
            13.0,
            6.0,
        )
        .on_hover_text("更多操作：导出加密或未加密 DMS / 导入 MIDI / 导入其他乐谱");
        let mc = more_btn_resp.rect.center();
        let dot_col = if self.follow.score_more_open {
            t.accent
        } else if more_btn_resp.hovered() && !blocked {
            t.text
        } else {
            t.muted
        };
        for dx in [-5.0_f32, 0.0, 5.0] {
            p.circle_filled(egui::pos2(mc.x + dx, mc.y), 1.7, dot_col);
        }
        if more_btn_resp.clicked() {
            self.follow.score_more_open = !self.follow.score_more_open;
        }

        // Content surface.
        let content_rect = Rect::from_min_max(
            egui::pos2(l_ed, ed_rect.top() + 50.0),
            egui::pos2(r_ed, ed_rect.bottom() - 10.0),
        );
        let cipher = self.document.sheet_mode == SheetMode::Cipher;
        let editable = !blocked
            && !cipher
            && self.document.editing
            && !self.follow.score_follow_view
            && !self.playback.player.is_playing()
            && !self.playback.preview_active;
        let mut content_changed = false;
        let mut score_seek = None;

        if !has_selection {
            p.rect_filled(content_rect, Rounding::same(10.0), t.inset);
            p.rect_stroke(
                content_rect,
                Rounding::same(10.0),
                Stroke::new(1.0_f32, t.border_soft),
            );
            let cx = content_rect.center().x;
            let cy = content_rect.center().y;
            if let Some(id) = icon_id {
                p.image(
                    id,
                    Rect::from_center_size(egui::pos2(cx, cy - 52.0), egui::vec2(44.0, 44.0)),
                    Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            } else {
                p.text(
                    egui::pos2(cx, cy - 50.0),
                    Align2::CENTER_CENTER,
                    "♪",
                    FontId::new(30.0, prop.clone()),
                    t.accent,
                );
            }
            p.text(
                egui::pos2(cx, cy - 18.0),
                Align2::CENTER_CENTER,
                "选择或导入一份乐谱开始练习",
                FontId::new(14.0, prop.clone()),
                t.text,
            );
            p.text(
                egui::pos2(cx, cy + 4.0),
                Align2::CENTER_CENTER,
                "支持拖入 .txt / .dms 简谱，或拖入 MIDI 预览转换效果",
                FontId::new(11.0, prop.clone()),
                t.muted,
            );
            let empty_import =
                Rect::from_center_size(egui::pos2(cx - 66.0, cy + 36.0), egui::vec2(120.0, 30.0));
            let empty_midi =
                Rect::from_center_size(egui::pos2(cx + 66.0, cy + 36.0), egui::vec2(120.0, 30.0));
            if draw_button(
                ui,
                egui::Id::new("empty_import"),
                empty_import,
                "导入乐谱文件",
                None,
                t_accent_outline(&t),
                !blocked,
                11.5,
                8.0,
            )
            .clicked()
            {
                commands.open_file = true;
            }
            if draw_button(
                ui,
                egui::Id::new("empty_midi_import"),
                empty_midi,
                "导入 MIDI",
                None,
                t_teal_outline(&t),
                !blocked,
                11.5,
                8.0,
            )
            .clicked()
            {
                commands.midi_import = true;
            }
        } else {
            // Parchment paper sheet in both themes.
            p.rect_filled(content_rect, Rounding::same(8.0), t.paper);
            p.rect_stroke(
                content_rect,
                Rounding::same(8.0),
                Stroke::new(
                    1.0_f32,
                    if self.document.editing {
                        t.accent
                    } else {
                        t.paper_line
                    },
                ),
            );

            let show_editor = !self.follow.score_follow_view;
            if show_editor {
                content_changed = self.ui_editor(ui, content_rect, editable, cipher);
            } else {
                score_seek = self.ui_follow(ui, content_rect, blocked, cur);
            }
        }

        if let Some(ms) = score_seek {
            self.seek_playback_to(ms);
            ctx.request_repaint();
        }
        if content_changed {
            self.document.dirty = true;
            self.resolve();
        }
        if edit_toggle {
            if self.document.editing {
                self.document.editing = false;
            } else if has_selection && self.document.sheet_mode == SheetMode::Normal {
                self.playback.stop();
                self.document.editing = true;
                self.follow.score_follow_view = false;
            }
        }
        if save_clicked && self.save_current_sheet() {
            self.request_rescan(&ctx);
        }

        self.ui_score_menu(&ctx, ed_rect, more_btn, blocked, &mut commands);
        commands
    }
}
