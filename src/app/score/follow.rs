use super::{draw_jianpu_measure_card, draw_staff_measure_card, ScoreTargets};
use crate::app::design::{
    bpm_value_only, draw_button, draw_segmented_themed, lerp_color, paint_runs, palette,
    t_accent_outline, total_note_count, truncate_galley,
};
use crate::app::score::grid as follow_grid;
use crate::app::state::AssistantApp;
use crate::domain::playback as practice;
use crate::services::library::SheetMeta;
use eframe::egui;
use egui::{Align2, FontFamily, FontId, Rect, Sense, Stroke};
use std::sync::Arc;

impl AssistantApp {
    pub(in crate::app) fn ui_follow(
        &mut self,
        ui: &mut egui::Ui,
        content_rect: Rect,
        blocked: bool,
        cur: Option<&SheetMeta>,
    ) -> Option<i64> {
        let t = palette(self.preferences.ui_theme);
        let p = ui.painter().clone();
        let prop = FontFamily::Proportional;
        let mono = FontFamily::Monospace;
        let mut score_seek = None;
        // 跟谱标尺与可滚动谱面。
        let ruler_rect = Rect::from_min_max(
            content_rect.left_top(),
            egui::pos2(content_rect.right(), content_rect.top() + 31.0),
        );
        let paper_rule = lerp_color(t.paper, t.paper_ink, 0.12);
        p.line_segment(
            [
                egui::pos2(ruler_rect.left(), ruler_rect.bottom()),
                egui::pos2(ruler_rect.right(), ruler_rect.bottom()),
            ],
            Stroke::new(1.0_f32, paper_rule),
        );

        let playing_game = self.playback.player.is_playing();
        let playing_preview = !playing_game && self.playback.midi.is_playing();
        let pos_ms = if playing_game {
            self.playback.player.position_ms()
        } else if playing_preview {
            self.playback.midi.position_ms()
        } else {
            self.playback.practice.idle_cursor_ms.max(0)
        };
        let transport_live = playing_game || playing_preview;
        let range = self.playback.practice.range_ms(
            self.document.parsed.duration_ms,
            &self.document.parsed.score,
        );
        let options = self.preferences.settings.cues;
        let cues = if transport_live {
            self.playback.keys.configured_cues(
                pos_ms,
                range,
                self.playback.practice.loop_enabled,
                self.playback.practice.speed,
                options,
            )
        } else {
            practice::KeyCues::default()
        };
        let mode_rect = Rect::from_min_size(
            egui::pos2(ruler_rect.right() - 115., ruler_rect.top() + 4.),
            egui::vec2(106., 23.),
        );
        if !blocked {
            if let Some(idx) = draw_segmented_themed(
                ui,
                &p,
                "follow_notation",
                mode_rect,
                &crate::domain::notation::FOLLOW_MODE_LABELS,
                Some(self.follow.follow_text_mode.index()),
                &t,
            ) {
                let new_mode = crate::domain::notation::FollowTextMode::from_index(idx);
                if self.follow.follow_text_mode != new_mode {
                    self.follow.follow_text_mode = new_mode;
                    self.follow.follow_last_row = None;
                }
            }
        }
        let right_ruler_txt = if !options.ruler {
            String::new()
        } else if transport_live {
            let keys = |v: &[char]| {
                if v.is_empty() {
                    "—".to_owned()
                } else {
                    v.iter()
                        .map(|c| c.to_ascii_uppercase().to_string())
                        .collect::<Vec<_>>()
                        .join(" ")
                }
            };
            let mut label = if options.split_held {
                format!("新按 {}  ·  持续 {}", keys(&cues.fresh), keys(&cues.held))
            } else {
                format!("当前 {}", keys(&cues.fresh))
            };
            if options.predict {
                label.push_str(&format!("  ·  下一组 {}", keys(&cues.next)));
            }
            label
        } else if self.preferences.settings.view.click_seek {
            "点击音符定位".to_owned()
        } else {
            String::new()
        };
        let button_w = 112.
            + if self.follow.follow_text_mode == crate::domain::notation::FollowTextMode::ScoreStyle
            {
                let button = Rect::from_min_size(
                    egui::pos2(mode_rect.left() - 86., ruler_rect.top() + 4.),
                    egui::vec2(80., 23.),
                );
                if draw_button(
                    ui,
                    egui::Id::new("jp_stack"),
                    button,
                    if self.follow.stack_chords {
                        "和弦 · 纵排"
                    } else {
                        "和弦 · 横排"
                    },
                    None,
                    t_accent_outline(&t),
                    !blocked,
                    10.5,
                    6.,
                )
                .on_hover_text("切换简谱和弦横排或纵排")
                .clicked()
                {
                    self.follow.stack_chords = !self.follow.stack_chords;
                    self.follow.follow_last_row = None;
                }
                86.
            } else {
                0.
            };
        let rg = truncate_galley(
            &p,
            &right_ruler_txt,
            FontId::new(10.0, prop.clone()),
            t.paper_muted,
            (ruler_rect.width() - button_w - 135.).max(65.),
        );
        let label_pos = egui::pos2(
            ruler_rect.right() - 16.0 - rg.size().x - button_w,
            ruler_rect.center().y - rg.size().y / 2.0,
        );
        p.galley(label_pos, rg.clone(), t.paper_muted);
        if transport_live && options.ruler {
            ui.interact(
                Rect::from_min_size(label_pos, rg.size()),
                ui.id().with("follow_keys_detail"),
                Sense::hover(),
            )
            .on_hover_text(right_ruler_txt);
        }

        if let Some(e) = cur {
            let key_txt = if e.key.is_empty() {
                "1=C".to_string()
            } else {
                e.key.clone()
            };
            let mid = format!(
                "   BPM {}   ·   {}   ·   共 {} 音符",
                bpm_value_only(&e.bpm),
                e.beats,
                total_note_count(&e.notes)
            );
            let left_max_w = (ruler_rect.width() - rg.size().x - 52.0 - button_w).max(80.0);
            paint_runs(
                &p,
                ruler_rect.left() + 16.0,
                ruler_rect.center().y,
                left_max_w,
                &[
                    (key_txt, FontId::new(10.5, mono.clone()), t.paper_ink),
                    (mid, FontId::new(10.5, prop.clone()), t.paper_muted),
                ],
            );
        }

        let grid_rect = Rect::from_min_max(
            egui::pos2(content_rect.left() + 14.0, content_rect.top() + 41.0),
            egui::pos2(content_rect.right() - 14.0, content_rect.bottom() - 10.0),
        );
        let mode = self.follow.follow_text_mode;
        let width = grid_rect.width().floor() as u32;
        let slot = &mut self.follow.previews[mode.index()];
        let stacked =
            self.follow.stack_chords && mode == crate::domain::notation::FollowTextMode::ScoreStyle;
        if slot.as_ref().map(|s| (s.0, s.1)) != Some((width, stacked)) {
            *slot = Some((
                width,
                stacked,
                Arc::new(crate::domain::notation::layout(
                    &self.document.parsed.score,
                    mode,
                    width as f32,
                    usize::MAX,
                    stacked,
                )),
            ));
            self.follow.follow_last_row = None;
            self.follow.follow_grid = None;
        }
        let score_preview = Arc::clone(&slot.as_ref().unwrap().2);
        let measures = &score_preview.measures;
        let has_cursor = transport_live
            || self.playback.cursor_selected
            || self.playback.practice.idle_cursor_ms > 0;
        let (cur_mi, hl_span_cur, _) = if has_cursor {
            score_preview.follow_at(pos_ms)
        } else {
            (usize::MAX, None, false)
        };
        // 仅在换行、重新开始或可视高度改变时居中，避免每帧重启动画。
        let row = (has_cursor && cur_mi < measures.len())
            .then_some((cur_mi, grid_rect.height().round() as u32));
        let recenter =
            row != self.follow.follow_last_row || (transport_live && !self.follow.follow_was_live);
        self.follow.follow_last_row = row;
        self.follow.follow_was_live = transport_live;

        if measures.is_empty() {
            p.text(
                egui::pos2(grid_rect.center().x, grid_rect.center().y - 8.0),
                Align2::CENTER_CENTER,
                "正文区域暂无可分栏的简谱行",
                FontId::new(12.0, prop.clone()),
                t.paper_muted,
            );
            p.text(
                egui::pos2(grid_rect.center().x, grid_rect.center().y + 12.0),
                Align2::CENTER_CENTER,
                "可切换上方「原谱文本」查看完整原文或点击「编辑」",
                FontId::new(10.5, prop.clone()),
                t.paper_muted,
            );
        } else {
            let mode_now = self.follow.follow_text_mode;
            ui.scope_builder(egui::UiBuilder::new().max_rect(grid_rect), |ui| {
                ui.set_clip_rect(grid_rect);
                egui::ScrollArea::vertical()
                    .id_salt((
                        "score_measure_grid",
                        &self.document.current_rel,
                        mode_now.index(),
                    ))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let avail_w = ui.available_width();
                        let width = avail_w.floor();
                        let reflow = self.follow.follow_grid.as_ref().map_or(true, |g| {
                            g.width != width
                                || g.mode != mode_now
                                || g.stacked != self.follow.stack_chords
                        });
                        if reflow {
                            self.follow.follow_grid = Some(follow_grid::FollowGrid::new(
                                &score_preview,
                                mode_now,
                                width,
                                self.follow.stack_chords,
                            ));
                        }
                        let grid = self.follow.follow_grid.as_ref().unwrap();
                        let (grid_area, _) = ui
                            .allocate_exact_size(egui::vec2(avail_w, grid.height), Sense::hover());
                        let origin = grid_area.min.to_vec2();
                        if (recenter || reflow) && self.preferences.settings.view.auto_scroll {
                            if let Some((mi, _)) = row {
                                ui.scroll_to_rect_animation(
                                    grid.cards[mi].rect.translate(origin),
                                    Some(egui::Align::Center),
                                    egui::style::ScrollAnimation::duration(0.12),
                                );
                            }
                        }
                        for mi in
                            grid.visible(grid_rect.top() - origin.y, grid_rect.bottom() - origin.y)
                        {
                            let m = &measures[mi];
                            let card = &grid.cards[mi];
                            let cr = card.rect.translate(origin);
                            if !cr.intersects(grid_rect) {
                                continue;
                            }
                            let is_cur = mi == cur_mi && cur_mi != usize::MAX;
                            let card_p = ui.painter().with_clip_rect(cr.intersect(grid_rect));
                            let base_card_bg = t.paper;
                            card_p.text(
                                egui::pos2(cr.left() + 10., cr.top() + 4.),
                                Align2::LEFT_TOP,
                                m.bar_number.to_string(),
                                FontId::new(11., mono.clone()),
                                if is_cur { t.accent } else { t.paper_muted },
                            );
                            let mut targets = ScoreTargets::default();
                            if let Some(pm) = score_preview.measures.get(mi) {
                                let card_hl = if is_cur {
                                    hl_span_cur
                                } else if has_cursor {
                                    score_preview.active_on(mi, pos_ms)
                                } else {
                                    None
                                };
                                match mode_now {
                                    crate::domain::notation::FollowTextMode::Staff => {
                                        draw_staff_measure_card(
                                            &card_p,
                                            &mut targets,
                                            cr,
                                            pm,
                                            card_hl,
                                            base_card_bg,
                                            &t,
                                            prop.clone(),
                                        );
                                    }
                                    crate::domain::notation::FollowTextMode::ScoreStyle => {
                                        draw_jianpu_measure_card(
                                            &card_p,
                                            &mut targets,
                                            cr,
                                            pm,
                                            card_hl,
                                            &t,
                                            self.follow.stack_chords,
                                        );
                                    }
                                }
                            }

                            let tip = format!(
                                "{} · {} · 第 {} 小节\n{}",
                                mode_now.label(),
                                m.staff_key_label,
                                m.bar_number,
                                m.raw_source
                            );
                            let response = ui.interact(
                                cr,
                                ui.id().with(("measure_card", mode_now.index(), mi)),
                                if blocked || !self.preferences.settings.view.click_seek {
                                    Sense::hover()
                                } else {
                                    Sense::click()
                                },
                            );
                            let at = response
                                .interact_pointer_pos()
                                .or_else(|| response.hover_pos())
                                .and_then(|pos| targets.at(pos));
                            if let Some(at) =
                                at.filter(|_| !blocked && self.preferences.settings.view.click_seek)
                            {
                                let allowed = at >= range.0 && at < range.1;
                                if allowed && response.clicked() {
                                    score_seek = Some(at);
                                }
                                let help = if allowed {
                                    "点击定位"
                                } else {
                                    "超出演奏分段"
                                };
                                response
                                    .on_hover_cursor(if allowed {
                                        egui::CursorIcon::PointingHand
                                    } else {
                                        egui::CursorIcon::NotAllowed
                                    })
                                    .on_hover_text(format!(
                                        "{help}  {}.{:03}\n{tip}",
                                        practice::format_mm_ss(at),
                                        at % 1000
                                    ));
                            } else {
                                response.on_hover_text(tip);
                            }
                        }
                    });
            });
        }
        score_seek
    }
}
