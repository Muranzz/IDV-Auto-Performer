use crate::app::design::palette;
use crate::app::state::AssistantApp;
use crate::domain::document::format as sheet_io;
use eframe::egui;
use egui::{Align2, Color32, FontFamily, FontId, Rect, Stroke};

impl AssistantApp {
    pub(in crate::app) fn ui_editor(
        &mut self,
        ui: &mut egui::Ui,
        content_rect: Rect,
        editable: bool,
        cipher: bool,
    ) -> bool {
        let t = palette(self.preferences.ui_theme);
        let p = ui.painter().clone();
        let prop = FontFamily::Proportional;
        let mono = FontFamily::Monospace;
        let mut content_changed = false;
        let mut editor_inner = content_rect.shrink2(egui::vec2(14.0, 10.0));
        if !self.document.editing {
            editor_inner.max.y -= 18.;
        }
        let editor_id = egui::Id::new((
            "sheet_editor",
            self.document.current_rel.clone().unwrap_or_default(),
        ));
        ui.scope_builder(egui::UiBuilder::new().max_rect(editor_inner), |ui| {
            ui.set_clip_rect(editor_inner);
            ui.style_mut().visuals.selection.bg_fill = Color32::from_rgb(0xE8, 0xB8, 0xC8);
            ui.style_mut().visuals.selection.stroke = Stroke::new(1.0_f32, t.paper_ink);
            egui::ScrollArea::vertical()
                .id_salt(("sheet_editor_scroll", &self.document.current_rel))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let te = egui::TextEdit::multiline(&mut self.document.plain_content)
                        .id(editor_id)
                        .font(FontId::new(14.0, mono.clone()))
                        .text_color(t.paper_ink)
                        .hint_text(
                            egui::RichText::new("此谱面为空，点击「编辑」后可在此输入简谱…")
                                .size(12.5)
                                .color(t.paper_muted),
                        )
                        .frame(false)
                        .desired_width(f32::INFINITY)
                        .interactive(editable);
                    if ui.add(te).changed() {
                        content_changed = true;
                    }
                });
        });
        if !self.document.editing {
            // 只读提示位于独立留白区域，保持正文可见。
            let hint = if cipher {
                "加密谱面 · 只读"
            } else if self.document.source_kind == sheet_io::SheetSourceKind::TextDms {
                "未加密 DMS · 点击上方「编辑」修改"
            } else {
                "原谱文本预览 · 点击上方「编辑」修改"
            };
            p.text(
                egui::pos2(content_rect.right() - 12.0, content_rect.bottom() - 6.0),
                Align2::RIGHT_BOTTOM,
                hint,
                FontId::new(10.0, prop.clone()),
                t.paper_muted,
            );
        }
        content_changed
    }
}
