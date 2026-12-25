//! Practice control dock: progress seek bar, playback speed, loop and section
//! practice controls, plus the real-time 36-key virtual keyboard highlight.

use super::*;
use crate::sheet::{ahk_num, IDV_BLACK_KEYS, IDV_WHITE_KEYS};

/// Height of the bottom practice dock card in the right workspace.
pub(super) const PRACTICE_DOCK_H: f32 = 186.0;

pub(super) fn format_speed_label(speed: f32) -> String {
    format!("{}x", ahk_num(speed as f64, 2))
}

/// Map a horizontal pointer coordinate on the progress bar to source ms.
pub(super) fn bar_x_to_ms(x: f32, bar_left: f32, bar_width: f32, total_ms: i64) -> i64 {
    if bar_width <= 0.0 || total_ms <= 0 {
        return 0;
    }
    let f = ((x - bar_left) / bar_width).clamp(0.0, 1.0) as f64;
    (f * total_ms as f64).round_ties_even() as i64
}

/// Inverse of `bar_x_to_ms`: map source ms to x coordinate on the bar.
pub(super) fn ms_to_bar_x(ms: i64, bar_left: f32, bar_width: f32, total_ms: i64) -> f32 {
    if total_ms <= 0 || bar_width <= 0.0 {
        return bar_left;
    }
    let f = (ms as f64 / total_ms as f64).clamp(0.0, 1.0) as f32;
    bar_left + f * bar_width
}

/// Rectangle of the `idx`-th (0..21) white key inside `rect`.
pub(super) fn white_key_rect(idx: usize, rect: Rect) -> Rect {
    let w = rect.width() / IDV_WHITE_KEYS.len() as f32;
    Rect::from_min_size(
        egui::pos2(rect.left() + idx as f32 * w, rect.top()),
        egui::vec2(w, rect.height()),
    )
}

/// Rectangle of a black key (MIDI pitch) overlaid on the octave boundary.
pub(super) fn black_key_rect(midi: u8, rect: Rect) -> Option<Rect> {
    let wi = IDV_WHITE_KEYS.iter().position(|(m, _)| *m == midi - 1)?;
    let w = rect.width() / IDV_WHITE_KEYS.len() as f32;
    let bx = rect.left() + (wi + 1) as f32 * w;
    let bw = (w * 0.56).max(6.0);
    Some(Rect::from_min_size(
        egui::pos2(bx - bw / 2.0, rect.top()),
        egui::vec2(bw, rect.height() * 0.60),
    ))
}

/// Hit-test a point on the 36-key keyboard (black keys take precedence over
/// white keys because they are drawn on top). Returns `(midi_pitch, key_char)`.
/// Exposed for layout unit tests; interactive hit-testing uses per-key egui
/// widgets so hover cursor styling works per key.
#[allow(dead_code)]
pub(super) fn keyboard_hit_test(pos: Pos2, rect: Rect) -> Option<(u8, char)> {
    for &(midi, key) in &IDV_BLACK_KEYS {
        if let Some(r) = black_key_rect(midi, rect) {
            if r.contains(pos) {
                return Some((midi, key));
            }
        }
    }
    for (i, &(midi, key)) in IDV_WHITE_KEYS.iter().enumerate() {
        if white_key_rect(i, rect).contains(pos) {
            return Some((midi, key));
        }
    }
    None
}

impl AssistantApp {
    /// Push current speed / loop / section settings to running players without
    /// restarting playback or moving the playhead.
    pub(super) fn sync_practice_options(&mut self) {
        let total_ms = self.parsed.duration_ms;

        let speed = practice::normalize_speed(self.practice.speed);
        self.practice.speed = speed;
        let (loop_start, loop_end) = self.practice.loop_bounds(total_ms, &self.parsed.score);
        self.player.set_speed(speed);
        self.midi.set_speed(speed);
        self.player
            .set_loop(self.practice.loop_enabled, loop_start, loop_end);
        self.midi
            .set_loop(self.practice.loop_enabled, loop_start, loop_end);
    }

    /// Seek both live players (and the idle cursor) to a source-timeline ms.
    pub(super) fn seek_playback_to(&mut self, ms: i64) {
        let total_ms = self.parsed.duration_ms.max(0);
        let target = ms.clamp(0, total_ms);
        self.practice.idle_cursor_ms = target;
        self.cursor_selected = true;
        self.follow_last_mi = None;
        if self.player.is_playing() {
            self.player.seek_ms(target);
        }
        if self.midi.is_playing() {
            self.midi.seek_ms(target);
        }
    }

    /// Draw the practice dock card (progress bar, speed/loop/section row, 36-key
    /// piano) at `card`.
    pub(super) fn ui_practice_dock(
        &mut self,
        ui: &mut egui::Ui,
        card: Rect,
        blocked: bool,
        has_selection: bool,
    ) {
        let t = palette(self.ui_theme);
        paint_card(
            ui.painter(),
            card,
            12.0,
            t.card,
            Some((t.border_soft, 1.0)),
            true,
        );
        let p = ui.painter().clone();
        let prop = FontFamily::Proportional;
        let l = card.left() + 14.0;
        let rr = card.right() - 14.0;
        let cw = rr - l;
        let enabled = !blocked && has_selection;

        let playing_game = self.player.is_playing();
        let total_ms = if playing_game {
            self.player.total_ms().max(0)
        } else {
            self.parsed.duration_ms.max(0)
        };

        let playing_preview = !playing_game && self.midi.is_playing();
        let pos_ms = if playing_game {
            self.player.position_ms()
        } else if playing_preview {
            self.midi.position_ms()
        } else {
            self.practice.idle_cursor_ms.clamp(0, total_ms)
        };

        // ---- Row A: time text + progress seek bar + reset-to-start button ----
        let row_a_y = card.top() + 11.0;
        let time_txt = format!(
            "{} / {}",
            practice::format_mm_ss(pos_ms),
            practice::format_mm_ss(total_ms)
        );
        p.text(
            egui::pos2(l, row_a_y + 12.0),
            Align2::LEFT_CENTER,
            time_txt,
            FontId::new(12.5, prop.clone()),
            t.text,
        );

        let reset_rect =
            Rect::from_min_size(egui::pos2(rr - 44.0, row_a_y), egui::vec2(44.0, 24.0));
        if draw_button(
            ui,
            egui::Id::new("practice_reset_pos"),
            reset_rect,
            "归位",
            None,
            t_soft(&t),
            enabled && total_ms > 0,
            11.0,
            7.0,
        )
        .on_hover_text("回到段落起点（或全曲开头）")
        .clicked()
        {
            let (s, _e) = self.practice.range_ms(total_ms.max(1), &self.parsed.score);
            self.seek_playback_to(s);
        }

        let bar_left = l + 108.0;
        let bar_w = (reset_rect.left() - 10.0 - bar_left).max(40.0);
        let bar_rect =
            Rect::from_min_size(egui::pos2(bar_left, row_a_y + 7.0), egui::vec2(bar_w, 10.0));
        let bar_hit = Rect::from_min_size(
            egui::pos2(bar_rect.left() - 4.0, row_a_y - 2.0),
            egui::vec2(bar_rect.width() + 8.0, 28.0),
        );
        let bar_resp = ui
            .interact(
                bar_hit,
                egui::Id::new("practice_seek_bar"),
                Sense::click_and_drag(),
            )
            .on_hover_cursor(if enabled {
                egui::CursorIcon::PointingHand
            } else {
                egui::CursorIcon::Default
            });

        // Track + optional section highlight band.
        p.rect_filled(bar_rect, Rounding::same(5.0), t.track);
        let (sec_s, sec_e) = self.practice.range_ms(total_ms.max(1), &self.parsed.score);
        if self.practice.section_enabled && total_ms > 0 {
            let sx = ms_to_bar_x(sec_s, bar_rect.left(), bar_rect.width(), total_ms);
            let ex = ms_to_bar_x(sec_e, bar_rect.left(), bar_rect.width(), total_ms);
            p.rect_filled(
                Rect::from_min_max(
                    egui::pos2(sx, bar_rect.top() - 2.0),
                    egui::pos2(ex.max(sx + 2.0), bar_rect.bottom() + 2.0),
                ),
                Rounding::same(3.0),
                lerp_color(t.track, t.gold, 0.35),
            );
            for tx in [sx, ex] {
                p.line_segment(
                    [
                        egui::pos2(tx, bar_rect.top() - 4.0),
                        egui::pos2(tx, bar_rect.bottom() + 4.0),
                    ],
                    Stroke::new(1.5_f32, t.gold),
                );
            }
        }
        let px = ms_to_bar_x(pos_ms, bar_rect.left(), bar_rect.width(), total_ms.max(1));
        let fill_right = px.clamp(bar_rect.left(), bar_rect.right());
        if fill_right > bar_rect.left() {
            p.rect_filled(
                Rect::from_min_max(
                    bar_rect.left_top(),
                    egui::pos2(fill_right, bar_rect.bottom()),
                ),
                Rounding::same(5.0),
                t.accent,
            );
        }
        let head_pos = egui::pos2(fill_right, bar_rect.center().y);
        p.circle_filled(head_pos, 6.0, t.accent);
        p.circle_stroke(head_pos, 6.0, Stroke::new(1.5_f32, t.card));

        if bar_resp.hovered() {
            if let Some(hp) = bar_resp.hover_pos() {
                let h_ms = bar_x_to_ms(hp.x, bar_rect.left(), bar_rect.width(), total_ms);
                let pct =
                    (practice::range_progress(h_ms, 0, total_ms) * 100.0).round_ties_even() as i64;
                let tip = format!("跳转到 {}（{}%）", practice::format_mm_ss(h_ms), pct);
                bar_resp.clone().on_hover_text(tip);
            }
        }
        if enabled
            && (bar_resp.clicked() || bar_resp.drag_started() || bar_resp.dragged())
            && bar_resp.interact_pointer_pos().is_some()
        {
            if let Some(pp) = bar_resp.interact_pointer_pos() {
                let mut target = bar_x_to_ms(pp.x, bar_rect.left(), bar_rect.width(), total_ms);
                if self.practice.section_enabled {
                    target = target.clamp(sec_s, sec_e.saturating_sub(1).max(sec_s));
                }
                self.seek_playback_to(target);
            }
        }

        // ---- Row B: speed / loop / section controls + current note ----------
        let row_b_y = card.top() + 42.0;
        let row_b_cy = row_b_y + 13.0;
        p.text(
            egui::pos2(l, row_b_cy),
            Align2::LEFT_CENTER,
            "倍速",
            FontId::new(11.5, prop.clone()),
            t.muted,
        );
        let cb_rect = Rect::from_min_size(egui::pos2(l + 28.0, row_b_y), egui::vec2(88.0, 26.0));
        let mut speed_changed = false;
        ui.scope_builder(egui::UiBuilder::new().max_rect(cb_rect), |ui| {
            ui.style_mut().spacing.combo_width = 88.0;
            ui.style_mut().spacing.interact_size.y = 26.0;
            ui.style_mut().override_font_id = Some(FontId::new(11.5, prop.clone()));
            ui.style_mut().visuals.override_text_color = Some(t.body);
            ui.add_enabled_ui(enabled, |ui| {
                egui::ComboBox::from_id_salt("practice_speed")
                    .width(88.0)
                    .selected_text(format_speed_label(self.practice.speed))
                    .show_ui(ui, |ui| {
                        for &sp in &SPEED_PRESETS {
                            if ui
                                .selectable_label(
                                    (self.practice.speed - sp).abs() < 0.001,
                                    format_speed_label(sp),
                                )
                                .clicked()
                            {
                                self.practice.speed = sp;
                                speed_changed = true;
                            }
                        }
                    });
            });
        });
        if speed_changed {
            self.sync_practice_options();
        }

        let loop_rect = Rect::from_min_size(egui::pos2(l + 124.0, row_b_y), egui::vec2(52.0, 26.0));
        let loop_style = if self.practice.loop_enabled {
            t_accent_outline(&t)
        } else {
            t_soft(&t)
        };
        if draw_button(
            ui,
            egui::Id::new("practice_loop"),
            loop_rect,
            "循环",
            None,
            loop_style,
            enabled,
            11.5,
            7.0,
        )
        .on_hover_text("循环播放（开启段落练习时循环当前段落，否则循环全曲）")
        .clicked()
        {
            self.practice.loop_enabled = !self.practice.loop_enabled;
            self.sync_practice_options();
        }

        let sec_btn_rect =
            Rect::from_min_size(egui::pos2(l + 182.0, row_b_y), egui::vec2(78.0, 26.0));
        let sec_style = if self.practice.section_enabled {
            t_accent_outline(&t)
        } else {
            t_soft(&t)
        };
        if draw_button(
            ui,
            egui::Id::new("practice_section_toggle"),
            sec_btn_rect,
            "段落练习",
            None,
            sec_style,
            enabled,
            11.0,
            7.0,
        )
        .on_hover_text("限定起始拍与结束拍范围练习（结束拍留空表示到曲尾）")
        .clicked()
        {
            self.practice.section_enabled = !self.practice.section_enabled;
            if self.practice.section_enabled {
                if self.practice.section_start_beat.trim().is_empty() && pos_ms > 0 {
                    let cur_beat = self.parsed.score.beat_at(pos_ms).floor().max(0.0) as i64;
                    self.practice.section_start_beat = cur_beat.to_string();
                }
                let (s, e) = self.practice.range_ms(total_ms.max(1), &self.parsed.score);
                if self.practice.idle_cursor_ms < s || self.practice.idle_cursor_ms >= e {
                    self.seek_playback_to(s);
                }
            }
            self.sync_practice_options();
        }

        // Beat range inputs: [起始拍] 至 [结束拍] 拍
        p.text(
            egui::pos2(l + 266.0, row_b_cy),
            Align2::LEFT_CENTER,
            "从",
            FontId::new(11.0, prop.clone()),
            t.muted,
        );
        let in1_rect = Rect::from_min_size(egui::pos2(l + 280.0, row_b_y), egui::vec2(44.0, 26.0));
        p.text(
            egui::pos2(l + 330.0, row_b_cy),
            Align2::LEFT_CENTER,
            "至",
            FontId::new(11.0, prop.clone()),
            t.muted,
        );
        let in2_rect = Rect::from_min_size(egui::pos2(l + 344.0, row_b_y), egui::vec2(44.0, 26.0));
        p.text(
            egui::pos2(l + 394.0, row_b_cy),
            Align2::LEFT_CENTER,
            "拍",
            FontId::new(11.0, prop.clone()),
            t.muted,
        );

        for idx in 0..2usize {
            let (r, val, hint) = if idx == 0 {
                (in1_rect, &mut self.practice.section_start_beat, "0")
            } else {
                (in2_rect, &mut self.practice.section_end_beat, "曲尾")
            };
            let sec_on = self.practice.section_enabled;
            p.rect_filled(
                r,
                Rounding::same(6.0),
                if enabled { t.inset } else { t.disabled_bg },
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
                egui::UiBuilder::new().max_rect(r.shrink2(egui::vec2(5.0, 0.0))),
                |ui| {
                    ui.add_enabled_ui(enabled, |ui| {
                        ui.style_mut().visuals.widgets.inactive.bg_stroke = Stroke::NONE;
                        ui.style_mut().visuals.widgets.hovered.bg_stroke = Stroke::NONE;
                        ui.style_mut().visuals.widgets.active.bg_stroke = Stroke::NONE;
                        let te = egui::TextEdit::singleline(val)
                            .id(egui::Id::new(("practice_beat_input", idx)))
                            .font(FontId::new(11.5, prop.clone()))
                            .text_color(t.text)
                            .frame(false)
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
                self.sync_practice_options();
            }
        }

        // Current active notes readout (right-aligned region of Row B).
        let note_label_x = l + 414.0;
        let avail = (rr - note_label_x).max(0.0);
        if avail > 30.0 {
            p.text(
                egui::pos2(note_label_x, row_b_cy),
                Align2::LEFT_CENTER,
                "当前:",
                FontId::new(11.0, prop.clone()),
                t.muted,
            );
            let active = self.keys.active(pos_ms);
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
                FontId::new(13.5, prop.clone()),
                if active.is_empty() { t.muted } else { t.accent },
                (avail - 34.0).max(16.0),
            );
            p.galley(
                egui::pos2(note_label_x + 32.0, row_b_cy - kg.size().y / 2.0),
                kg,
                t.text,
            );
        }

        // ---- Row C: 36-key piano keyboard -----------------------------------
        let kb_rect = Rect::from_min_max(
            egui::pos2(l, card.top() + 77.0),
            egui::pos2(rr, card.bottom() - 11.0),
        );
        let active_set: std::collections::HashSet<char> = if has_selection {
            self.keys.active(pos_ms).into_iter().collect()
        } else {
            std::collections::HashSet::new()
        };
        let mut clicked_pitch: Option<u8> = None;

        // White keys base pass (labels painted in a later pass so black keys
        // never overlap adjacent white key labels).
        for (i, &(midi, key)) in IDV_WHITE_KEYS.iter().enumerate() {
            let r = white_key_rect(i, kb_rect);
            let on = active_set.contains(&key);
            let resp = ui.interact(
                r.shrink2(egui::vec2(0.5, 0.0)),
                egui::Id::new(("idv_white_key", midi)),
                if enabled {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            );
            let bg = if on {
                t.accent
            } else if enabled && resp.hovered() {
                t.paper_alt
            } else {
                t.key_white
            };
            p.rect_filled(
                r,
                Rounding {
                    nw: 0.0,
                    ne: 0.0,
                    sw: 4.0,
                    se: 4.0,
                },
                bg,
            );
            p.rect_stroke(
                r,
                Rounding {
                    nw: 0.0,
                    ne: 0.0,
                    sw: 4.0,
                    se: 4.0,
                },
                Stroke::new(
                    1.0_f32,
                    if on {
                        t.accent_deep
                    } else {
                        t.key_white_border
                    },
                ),
            );
            if enabled && resp.clicked() {
                clicked_pitch = Some(midi);
            }
        }

        // Black keys on top.
        for &(midi, key) in &IDV_BLACK_KEYS {
            let Some(r) = black_key_rect(midi, kb_rect) else {
                continue;
            };
            let on = active_set.contains(&key);
            let resp = ui.interact(
                r,
                egui::Id::new(("idv_black_key", midi)),
                if enabled {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            );
            let bg = if on {
                t.accent
            } else if enabled && resp.hovered() {
                t.surface
            } else {
                t.key_black
            };
            p.rect_filled(r, Rounding::same(3.0), bg);
            p.rect_stroke(
                r,
                Rounding::same(3.0),
                Stroke::new(1.0_f32, Color32::from_black_alpha(90)),
            );
            p.text(
                egui::pos2(r.center().x, r.bottom() - 8.0),
                Align2::CENTER_CENTER,
                key.to_ascii_uppercase().to_string(),
                FontId::new(8.5, prop.clone()),
                if on {
                    Color32::WHITE
                } else {
                    rgb(0xE2, 0xE8, 0xF0)
                },
            );
            if enabled && resp.clicked() {
                clicked_pitch = Some(midi);
            }
        }

        // White key labels near bottom (below the black key region).
        for (i, &(_, key)) in IDV_WHITE_KEYS.iter().enumerate() {
            let r = white_key_rect(i, kb_rect);
            let on = active_set.contains(&key);
            p.text(
                egui::pos2(r.center().x, r.bottom() - 9.0),
                Align2::CENTER_CENTER,
                key.to_ascii_uppercase().to_string(),
                FontId::new(9.5, prop.clone()),
                if on {
                    Color32::WHITE
                } else {
                    rgb(0x5B, 0x66, 0x77)
                },
            );
        }

        // Subtle octave tags on C keys of each octave (top area, clear of black keys).
        for (idx, tag) in [(0usize, "低音"), (7, "中音"), (14, "高音")] {
            let r = white_key_rect(idx, kb_rect);
            p.text(
                egui::pos2(r.left() + 7.0, r.top() + 9.0),
                Align2::LEFT_CENTER,
                tag,
                FontId::new(8.5, prop.clone()),
                t.paper_muted,
            );
        }

        if let Some(midi_note) = clicked_pitch {
            if self.midi_device {
                self.midi
                    .play_chime(midi_note, self.instrument.clamp(0, 127));
            }
        }

        // Keep `cw` used even on narrow layouts where labels fit tightly.
        let _ = cw;
    }
}

pub(super) fn average_ms_per_beat(total_ms: i64, total_beats: f64) -> f64 {
    if total_beats.is_finite() && total_beats > 0.05 && total_ms > 0 {
        let v = total_ms as f64 / total_beats;
        if v.is_finite() && v > 1.0 {
            return v;
        }
    }
    750.0 // default bpm=80 -> 750 ms per beat
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bar_mapping_roundtrips_and_clamps() {
        assert_eq!(bar_x_to_ms(50.0, 0.0, 100.0, 10_000), 5_000);
        assert_eq!(bar_x_to_ms(-20.0, 0.0, 100.0, 10_000), 0);
        assert_eq!(bar_x_to_ms(150.0, 0.0, 100.0, 10_000), 10_000);
        assert!((ms_to_bar_x(5_000, 100.0, 200.0, 10_000) - 200.0).abs() < 1e-4);
        assert!((ms_to_bar_x(20_000, 100.0, 200.0, 10_000) - 300.0).abs() < 1e-4);
    }

    #[test]
    fn speed_labels_are_compact() {
        assert_eq!(format_speed_label(1.0), "1x");
        assert_eq!(format_speed_label(0.5), "0.5x");
        assert_eq!(format_speed_label(1.25), "1.25x");
        assert_eq!(format_speed_label(2.0), "2x");
    }

    #[test]
    fn keyboard_geometry_hits_all_36_keys_without_cross_talk() {
        let rect = Rect::from_min_size(egui::pos2(20.0, 30.0), egui::vec2(700.0, 90.0));
        for (i, &(midi, key)) in IDV_WHITE_KEYS.iter().enumerate() {
            let r = white_key_rect(i, rect);
            // Probe near bottom of white key where black keys never overlap.
            let pt = egui::pos2(r.center().x, r.bottom() - 6.0);
            assert_eq!(keyboard_hit_test(pt, rect), Some((midi, key)));
        }
        for &(midi, key) in &IDV_BLACK_KEYS {
            let r = black_key_rect(midi, rect).expect("black key belongs to layout");
            assert_eq!(keyboard_hit_test(r.center(), rect), Some((midi, key)));
        }
    }

    #[test]
    fn average_beat_duration_matches_tempo_and_fallback() {
        assert!((average_ms_per_beat(15_000, 20.0) - 750.0).abs() < 1e-6);
        assert!((average_ms_per_beat(12_000, 24.0) - 500.0).abs() < 1e-6);
        assert_eq!(average_ms_per_beat(0, 0.0), 750.0);
    }
}
