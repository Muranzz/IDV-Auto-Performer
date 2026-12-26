use super::bar::stage_mini_style;
use super::TransportFrame;
use crate::app::design::{draw_button, t_accent_outline, truncate_galley, Icon, Palette};
use crate::app::state::AssistantApp;
use crate::app::transport::format_speed_label;
use crate::domain::playback::SPEED_PRESETS;
use eframe::egui;
use egui::{Align2, Color32, FontFamily, FontId, Rect, Rounding, Stroke};

impl AssistantApp {
    pub(in crate::app::transport) fn ui_transport_controls(
        &mut self,
        ui: &mut egui::Ui,
        frame: TransportFrame,
        t: &Palette,
    ) {
        let TransportFrame {
            card,
            enabled,
            playing_game,
            playing_preview,
            pos_ms,
            total_ms,
            ..
        } = frame;
        let p = ui.painter().clone();
        let prop = FontFamily::Proportional;
        let mono = FontFamily::Monospace;
        let l = card.left() + 14.0;
        let rr = card.right() - 14.0;
        // ---- Bottom row: speed / loop / section beats + active keys ---------
        let row_b_y = card.top() + 40.0;
        let row_b_cy = row_b_y + 12.5;
        p.text(
            egui::pos2(l, row_b_cy),
            Align2::LEFT_CENTER,
            "倍速",
            FontId::new(11.0, prop.clone()),
            t.muted,
        );

        let cb_rect = Rect::from_min_size(egui::pos2(l + 30.0, row_b_y), egui::vec2(66.0, 25.0));
        let mut speed_changed = false;
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(cb_rect)
                .layout(egui::Layout::centered_and_justified(
                    egui::Direction::LeftToRight,
                )),
            |ui| {
                ui.style_mut().spacing.combo_width = 66.0;
                ui.style_mut().spacing.interact_size.y = 23.0;
                ui.style_mut().override_font_id = Some(FontId::new(11.5, prop.clone()));
                ui.style_mut().visuals.override_text_color = Some(t.body);
                ui.add_enabled_ui(enabled, |ui| {
                    egui::ComboBox::from_id_salt("practice_speed")
                        .width(66.0)
                        .selected_text(format_speed_label(self.playback.practice.speed))
                        .show_ui(ui, |ui| {
                            for &sp in &SPEED_PRESETS {
                                if ui
                                    .selectable_label(
                                        (self.playback.practice.speed - sp).abs() < 0.001,
                                        format_speed_label(sp),
                                    )
                                    .clicked()
                                {
                                    self.playback.practice.speed = sp;
                                    speed_changed = true;
                                }
                            }
                        });
                });
            },
        );
        if speed_changed {
            self.playback.sync_practice_options(&self.document.parsed);
        }

        let loop_rect = Rect::from_min_size(egui::pos2(l + 104.0, row_b_y), egui::vec2(66.0, 25.0));
        if draw_button(
            ui,
            egui::Id::new("practice_loop"),
            loop_rect,
            "循环",
            Some(Icon::Loop),
            if self.playback.practice.loop_enabled {
                t_accent_outline(t)
            } else {
                stage_mini_style(t)
            },
            enabled,
            11.5,
            6.0,
        )
        .on_hover_text("循环播放（开启段落练习时循环当前段落，否则循环全曲）")
        .clicked()
        {
            self.playback.practice.loop_enabled = !self.playback.practice.loop_enabled;
            self.playback.sync_practice_options(&self.document.parsed);
        }

        let sec_btn_rect =
            Rect::from_min_size(egui::pos2(l + 178.0, row_b_y), egui::vec2(88.0, 25.0));
        if draw_button(
            ui,
            egui::Id::new("practice_section_toggle"),
            sec_btn_rect,
            "段落练习",
            Some(Icon::Section),
            if self.playback.practice.section_enabled {
                t_accent_outline(t)
            } else {
                stage_mini_style(t)
            },
            enabled,
            11.5,
            6.0,
        )
        .on_hover_text("限定起始拍与结束拍范围练习（结束拍留空表示到曲尾）")
        .clicked()
        {
            self.playback.practice.section_enabled = !self.playback.practice.section_enabled;
            if self.playback.practice.section_enabled {
                if self.playback.practice.section_start_beat.trim().is_empty() && pos_ms > 0 {
                    let cur_beat =
                        self.document.parsed.score.beat_at(pos_ms).floor().max(0.0) as i64;
                    self.playback.practice.section_start_beat = cur_beat.to_string();
                }
                let (s, e) = self
                    .playback
                    .practice
                    .range_ms(total_ms.max(1), &self.document.parsed.score);
                if self.playback.practice.idle_cursor_ms < s
                    || self.playback.practice.idle_cursor_ms >= e
                {
                    self.seek_playback_to(s);
                }
            }
            self.playback.sync_practice_options(&self.document.parsed);
        }

        p.text(
            egui::pos2(l + 274.0, row_b_cy),
            Align2::LEFT_CENTER,
            "从",
            FontId::new(10.5, prop.clone()),
            t.muted,
        );
        let in1_rect = Rect::from_min_size(egui::pos2(l + 290.0, row_b_y), egui::vec2(40.0, 25.0));
        p.text(
            egui::pos2(l + 338.0, row_b_cy),
            Align2::LEFT_CENTER,
            "至",
            FontId::new(10.5, prop.clone()),
            t.muted,
        );
        let in2_rect = Rect::from_min_size(egui::pos2(l + 354.0, row_b_y), egui::vec2(44.0, 25.0));
        p.text(
            egui::pos2(l + 406.0, row_b_cy),
            Align2::LEFT_CENTER,
            "拍",
            FontId::new(10.5, prop.clone()),
            t.muted,
        );

        for idx in 0..2usize {
            let (r, val, hint) = if idx == 0 {
                (
                    in1_rect,
                    &mut self.playback.practice.section_start_beat,
                    "0",
                )
            } else {
                (
                    in2_rect,
                    &mut self.playback.practice.section_end_beat,
                    "曲尾",
                )
            };
            let sec_on = self.playback.practice.section_enabled;
            p.rect_filled(
                r,
                Rounding::same(6.0),
                if enabled && sec_on {
                    t.inset
                } else {
                    t.disabled_bg
                },
            );
            p.rect_stroke(
                r,
                Rounding::same(6.0),
                Stroke::new(
                    1.0_f32,
                    if sec_on {
                        t.accent_soft_border
                    } else {
                        t.border_soft
                    },
                ),
            );
            let mut beat_text_changed = false;
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(r.shrink2(egui::vec2(4.0, 0.0)))
                    .layout(egui::Layout::centered_and_justified(
                        egui::Direction::LeftToRight,
                    )),
                |ui| {
                    ui.style_mut().visuals.override_text_color = Some(t.text);
                    ui.style_mut().visuals.extreme_bg_color = Color32::TRANSPARENT;
                    ui.add_enabled_ui(enabled && sec_on, |ui| {
                        ui.style_mut().visuals.widgets.inactive.bg_fill = Color32::TRANSPARENT;
                        ui.style_mut().visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
                        ui.style_mut().visuals.widgets.hovered.bg_fill = t.inset;
                        ui.style_mut().visuals.widgets.hovered.weak_bg_fill = t.inset;
                        ui.style_mut().visuals.widgets.active.bg_fill = Color32::TRANSPARENT;
                        ui.style_mut().visuals.widgets.active.weak_bg_fill = Color32::TRANSPARENT;
                        ui.style_mut().visuals.widgets.inactive.bg_stroke = Stroke::NONE;
                        ui.style_mut().visuals.widgets.hovered.bg_stroke = Stroke::NONE;
                        ui.style_mut().visuals.widgets.active.bg_stroke = Stroke::NONE;
                        let te = egui::TextEdit::singleline(val)
                            .id(egui::Id::new(("practice_beat_input", idx)))
                            .font(FontId::new(11.5, prop.clone()))
                            .frame(false)
                            .horizontal_align(egui::Align::Center)
                            .vertical_align(egui::Align::Center)
                            .hint_text(egui::RichText::new(hint).size(11.0).color(t.muted))
                            .desired_width(f32::INFINITY);
                        if ui.add(te).changed() {
                            beat_text_changed = true;
                        }
                    });
                },
            );
            if beat_text_changed && sec_on {
                self.playback.sync_practice_options(&self.document.parsed);
            }
        }

        let note_label_x = l + 428.0;
        let avail = (rr - note_label_x).max(0.0);
        if avail > 40.0 {
            let transport_live = playing_game || playing_preview;
            let active = if transport_live {
                self.playback.keys.active(pos_ms)
            } else {
                Vec::new()
            };
            let keys_txt = if active.is_empty() {
                "—".to_string()
            } else {
                active
                    .iter()
                    .map(|c| c.to_ascii_uppercase().to_string())
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            let kg = truncate_galley(
                &p,
                &keys_txt,
                FontId::new(11.5, mono),
                if active.is_empty() { t.muted } else { t.accent },
                (avail - 34.0).max(16.0),
            );
            p.text(
                egui::pos2(note_label_x, row_b_cy),
                Align2::LEFT_CENTER,
                "当前:",
                FontId::new(10.5, prop.clone()),
                t.muted,
            );
            p.galley(
                egui::pos2(note_label_x + 32.0, row_b_cy - kg.size().y / 2.0),
                kg,
                t.text,
            );
        }
    }
}
