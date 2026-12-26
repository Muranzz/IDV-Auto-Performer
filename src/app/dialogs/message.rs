use crate::app::design::{draw_button, palette, t_primary, t_secondary};
use crate::app::settings::{p_text_title, themed_modal_card};
use crate::app::state::{AssistantApp, DialogAction, UpdateStatus};
use crate::services::update;
use eframe::egui;
use egui::{FontFamily, FontId, Rect};

impl AssistantApp {
    // ------------------------------------------------------------------
    // Message / update dialog
    // ------------------------------------------------------------------

    pub(in crate::app) fn ui_dialog(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.shell.dialog.clone() else {
            return;
        };
        let t = palette(self.preferences.ui_theme);
        let text_w = if dialog.text.chars().count() > 72 {
            440.0f32
        } else {
            352.0f32
        };
        let mut lines = 0usize;
        for l in dialog.text.lines() {
            if l.is_empty() {
                lines += 1;
                continue;
            }
            let est: f32 = l
                .chars()
                .map(|c| if c.is_ascii() { 7.8 } else { 14.6 })
                .sum();
            lines += ((est / text_w).ceil() as usize).max(1);
        }
        let card_h = 24.0 + 28.0 + 10.0 + lines as f32 * 22.5 + 18.0 + 36.0 + 22.0;
        let card_size = egui::vec2(
            text_w + 48.,
            card_h
                .max(168.0)
                .min((ctx.screen_rect().height() - 80.).max(168.)),
        );
        let primary_label = match &dialog.action {
            Some(DialogAction::RecycleSheet(_)) => "移到回收站",
            Some(DialogAction::RestartUpdater) => "立即重启",
            _ if dialog.yes_no => "立即下载",
            _ => "确定",
        };
        let mut primary_clicked = false;
        let mut secondary_clicked = false;
        themed_modal_card(ctx, "dialog_modal", card_size, &t, |ui| {
            let r = ui.max_rect();
            p_text_title(ui, &dialog.title, &t);
            let msg_rect = Rect::from_min_size(
                egui::pos2(r.left(), r.top() + 36.0),
                egui::vec2(r.width(), r.height() - 36.0 - 46.0),
            );
            ui.scope_builder(egui::UiBuilder::new().max_rect(msg_rect), |ui| {
                ui.style_mut().override_font_id = Some(FontId::new(14.0, FontFamily::Proportional));
                ui.style_mut().visuals.override_text_color = Some(t.body);
                ui.set_clip_rect(msg_rect);
                egui::ScrollArea::vertical()
                    .id_salt(("dialog_scroll", &dialog.title, &dialog.text))
                    .max_height(msg_rect.height())
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(&dialog.text).size(14.0).color(t.body),
                            )
                            .wrap(),
                        );
                    });
            });

            let by = r.bottom() - 36.0;
            let pw = 96.0f32;
            let primary_rect =
                Rect::from_min_size(egui::pos2(r.right() - pw, by), egui::vec2(pw, 36.0));
            if dialog.yes_no {
                let sw = 76.0f32;
                let secondary_rect = Rect::from_min_size(
                    egui::pos2(r.right() - pw - 10.0 - sw, by),
                    egui::vec2(sw, 36.0),
                );
                if draw_button(
                    ui,
                    egui::Id::new("dialog_secondary"),
                    secondary_rect,
                    if matches!(&dialog.action, Some(DialogAction::RecycleSheet(_))) {
                        "取消"
                    } else {
                        "暂不"
                    },
                    None,
                    t_secondary(&t),
                    true,
                    14.0,
                    8.0,
                )
                .clicked()
                {
                    secondary_clicked = true;
                }
            }
            if draw_button(
                ui,
                egui::Id::new("dialog_primary"),
                primary_rect,
                primary_label,
                None,
                t_primary(&t),
                true,
                14.0,
                8.0,
            )
            .clicked()
            {
                primary_clicked = true;
            }
        });
        if primary_clicked
            || (!dialog.yes_no
                && dialog.action.is_none()
                && ctx.input(|i| i.key_pressed(egui::Key::Enter)))
        {
            self.shell.dialog = None;
            if let Some(act) = dialog.action.clone() {
                match act {
                    DialogAction::DownloadUpdate { source } => {
                        self.shell.update_status = UpdateStatus::Downloading;
                        update::download_in_background(
                            source,
                            self.preferences.ini_path.clone(),
                            self.shell.update_tx.clone(),
                        );
                    }
                    DialogAction::RecycleSheet(target) => self.recycle_library_sheet(target, ctx),
                    DialogAction::RestartUpdater => {
                        self.shell.quitting = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            }
        } else if secondary_clicked || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.shell.dialog = None;
        }
    }
}
