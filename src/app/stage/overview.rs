#[cfg(test)]
use crate::app::design::{bpm_value_only, total_note_count};
use crate::app::design::{
    bpm_with_unit, draw_button, instrument_short_label, paint_card, paint_icon_scaled, paint_runs,
    palette, t_accent_outline, title_font, truncate_galley, Icon, Palette,
};
use crate::app::state::AssistantApp;
use crate::domain::document::song_info::Field;
use crate::domain::playback as practice;
use crate::domain::score::midi_data;
use crate::services::document::SheetMode;
use crate::services::library::SheetMeta;
use eframe::egui;
use egui::{Align2, Color32, FontFamily, FontId, Rect, Rounding, Sense, Stroke};

#[cfg(test)]
fn upcoming_keys_at(notes: &[crate::domain::score::PlayNote], pos_ms: i64) -> Vec<char> {
    practice::KeyIndex::new(notes).upcoming(pos_ms)
}

fn sheet_category(rel_path: &str) -> String {
    rel_path
        .rsplit_once('/')
        .map(|(dir, _)| dir.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "乐谱库".to_string())
}

/// Two-state start/stop primary button with a shortcut keycap on the right,
/// matching the design's `.play-main` proportions and colour treatment.
fn draw_stage_main_play(
    ui: &mut egui::Ui,
    rect: Rect,
    label: &str,
    keycap: &str,
    icon: Icon,
    enabled: bool,
    t: &Palette,
) -> egui::Response {
    let resp = ui
        .interact(
            rect,
            egui::Id::new("main_play"),
            if enabled {
                Sense::click()
            } else {
                Sense::hover()
            },
        )
        .on_hover_cursor(if enabled {
            egui::CursorIcon::PointingHand
        } else {
            egui::CursorIcon::Default
        });
    let pressed = enabled && resp.is_pointer_button_down_on();
    let r = rect.translate(egui::vec2(0.0, if pressed { 1.0 } else { 0.0 }));
    let bg = if !enabled {
        t.disabled_bg
    } else if pressed {
        t.accent_deep
    } else if resp.hovered() {
        t.accent_hover
    } else {
        t.accent
    };
    let fg = if enabled {
        Color32::WHITE
    } else {
        t.disabled_fg
    };
    let p = ui.painter();
    if enabled && !pressed {
        p.rect_filled(
            rect.translate(egui::vec2(0.0, 3.0)),
            Rounding::same(8.0),
            Color32::from_black_alpha(35),
        );
    }
    p.rect_filled(r, Rounding::same(8.0), bg);
    if enabled {
        p.rect_stroke(
            r,
            Rounding::same(8.0),
            Stroke::new(1.0_f32, Color32::from_white_alpha(40)),
        );
    }
    let cy = r.center().y;
    paint_icon_scaled(p, icon, egui::pos2(r.left() + 16.5, cy), 0.85, fg);
    // Centre the label inside the band between the icon and the keycap.
    let lg = p.layout_no_wrap(
        label.to_owned(),
        FontId::new(12.5, FontFamily::Proportional),
        fg,
    );
    let band_l = r.left() + 25.0;
    let band_r = r.right() - 37.0;
    let lx = ((band_l + band_r - lg.size().x) * 0.5).max(band_l);
    p.galley(egui::pos2(lx, cy - lg.size().y / 2.0), lg, fg);
    let kbd = Rect::from_center_size(egui::pos2(r.right() - 21.0, cy), egui::vec2(25.0, 18.0));
    p.rect_filled(
        kbd,
        Rounding::same(4.0),
        Color32::from_black_alpha(if enabled { 58 } else { 14 }),
    );
    p.text(
        kbd.center(),
        Align2::CENTER_CENTER,
        keycap,
        FontId::new(10.0, FontFamily::Monospace),
        fg,
    );
    resp
}

impl AssistantApp {
    pub(in crate::app) fn ui_overview(
        &mut self,
        ui: &mut egui::Ui,
        ov_rect: Rect,
        blocked: bool,
        cur: Option<&SheetMeta>,
    ) -> (bool, bool) {
        let t = palette(self.preferences.ui_theme);
        let p = ui.painter().clone();
        let prop = FontFamily::Proportional;
        let has_selection = self.document.current_rel.is_some();
        // ---- Overview card (design's 3-line song-card + right action cluster) ----
        paint_card(&p, ov_rect, 10.0, t.card, Some((t.border_soft, 1.0)), false);

        // Two-state primary play button ("开始演奏"/"停止演奏") to the RIGHT of [试听].
        // Left-to-right order: [音色] [试听] [开始演奏/停止演奏].
        let compact = ov_rect.width() < 760.;
        let inst_w = if compact { 112. } else { 144. };
        let play_w = 136.;
        let listen_w = if compact { 74. } else { 92. };
        let action_gap = 8.0;
        let action_total = inst_w + play_w + listen_w + action_gap * 2.0;
        let inst_rect = Rect::from_min_size(
            egui::pos2(ov_rect.right() - 14.0 - action_total, ov_rect.top() + 25.0),
            egui::vec2(inst_w, 38.0),
        );
        let listen_rect = Rect::from_min_size(
            egui::pos2(inst_rect.right() + action_gap, inst_rect.top()),
            egui::vec2(listen_w, 38.0),
        );
        let play_rect = Rect::from_min_size(
            egui::pos2(listen_rect.right() + action_gap, listen_rect.top()),
            egui::vec2(play_w, 38.0),
        );

        let game_playing = self.playback.player.is_playing();
        let (play_label, play_keycap, play_icon) = if game_playing {
            ("停止演奏", "F8", Icon::Stop)
        } else {
            ("开始演奏", "F9", Icon::Play)
        };
        let play_clicked = draw_stage_main_play(
            ui,
            play_rect,
            play_label,
            play_keycap,
            play_icon,
            !blocked && has_selection,
            &t,
        )
        .on_hover_text(if game_playing {
            "停止自动演奏（F8）"
        } else {
            "开始自动演奏（F9）"
        })
        .clicked();

        let (listen_label, listen_icon) = if self.playback.preview_active {
            ("停止", Icon::Stop)
        } else {
            ("试听", Icon::Sound)
        };
        let mut listen_resp = draw_button(
            ui,
            egui::Id::new("main_listen"),
            listen_rect,
            listen_label,
            Some(listen_icon),
            t_accent_outline(&t),
            !blocked && has_selection && self.playback.midi_device && !game_playing,
            12.5,
            8.0,
        );
        if game_playing {
            listen_resp = listen_resp.on_hover_text("先停止演奏再试听");
        } else if self.playback.midi_device {
            listen_resp = listen_resp.on_hover_text("使用本机 MIDI 音色试听谱面（不需要打开游戏）");
        } else {
            listen_resp = listen_resp.on_hover_text("未检测到可用的 MIDI 输出设备");
        }
        let listen_clicked = listen_resp.clicked();

        // 主界面只覆盖本曲音色，默认音色由设置页保存。
        let inst_selected_short = midi_data()
            .instruments
            .get(self.audition_program() as usize)
            .map(|raw| instrument_short_label(raw))
            .unwrap_or_else(|| "平台钢琴".to_string());
        let inst_enabled = !blocked && has_selection && !self.playback.preview_active;
        let mut inst_changed = false;
        let inst_source = if self.playback.audition_override.is_some() {
            "试听 · 临时"
        } else if self.document.song_info.program().is_some() {
            "试听 · 谱面"
        } else {
            "试听 · 默认"
        };
        p.rect_filled(inst_rect, Rounding::same(8.0), t.surface);
        p.rect_stroke(
            inst_rect,
            Rounding::same(8.0),
            Stroke::new(1.0_f32, t.border_soft),
        );
        p.text(
            egui::pos2(inst_rect.left() + 10.0, inst_rect.top() + 4.0),
            Align2::LEFT_TOP,
            inst_source,
            FontId::new(10.0, prop.clone()),
            t.muted,
        );
        let combo_rect = Rect::from_min_size(
            egui::pos2(inst_rect.left() + 7.0, inst_rect.top() + 15.5),
            egui::vec2(inst_w - 12.0, 22.0),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(combo_rect), |ui| {
            ui.style_mut().spacing.button_padding = egui::vec2(4., 1.);
            ui.style_mut().spacing.combo_width = inst_w - 20.0;
            ui.style_mut().spacing.interact_size.y = 20.0;
            ui.style_mut().override_font_id = Some(FontId::new(11.5, prop.clone()));
            ui.style_mut().visuals.override_text_color = Some(t.text);
            ui.style_mut().visuals.widgets.inactive.bg_fill = Color32::TRANSPARENT;
            ui.style_mut().visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
            ui.style_mut().visuals.widgets.inactive.bg_stroke = Stroke::NONE;
            ui.style_mut().visuals.widgets.hovered.bg_fill = Color32::TRANSPARENT;
            ui.style_mut().visuals.widgets.hovered.weak_bg_fill = Color32::TRANSPARENT;
            ui.style_mut().visuals.widgets.hovered.bg_stroke = Stroke::NONE;
            ui.style_mut().visuals.widgets.active.bg_fill = Color32::TRANSPARENT;
            ui.style_mut().visuals.widgets.active.bg_stroke = Stroke::NONE;
            ui.add_enabled_ui(inst_enabled, |ui| {
                egui::ComboBox::from_id_salt("main_instrument")
                    .width(inst_w - 20.0)
                    .height(280.0)
                    .selected_text(
                        truncate_galley(
                            &p,
                            &inst_selected_short,
                            FontId::proportional(11.5),
                            t.text,
                            inst_w - 56.,
                        )
                        .text(),
                    )
                    .show_ui(ui, |ui| {
                        ui.set_min_width(164.);
                        if ui
                            .selectable_label(
                                self.playback.audition_override.is_none(),
                                "跟随谱面或默认",
                            )
                            .clicked()
                        {
                            self.playback.audition_override = None;
                            inst_changed = true;
                        }
                        for (program_idx, raw_label) in
                            crate::domain::score::selectable_instruments()
                        {
                            let label = instrument_short_label(raw_label);
                            if ui
                                .selectable_label(
                                    self.playback.audition_override == Some(program_idx as u8),
                                    format!("{program_idx:03}   {label}"),
                                )
                                .clicked()
                            {
                                self.playback.audition_override = Some(program_idx as u8);
                                inst_changed = true;
                            }
                        }
                    });
            });
        });
        if inst_changed {
            self.resolve();
        }

        // Left 3-line info stack: sync eyebrow · folder, title, inline spec summary.
        let info_left = ov_rect.left() + 14.0;
        let title_max_w = (inst_rect.left() - info_left - 14.0).max(80.0);
        if let Some(e) = cur {
            let (sync_txt, sync_col) =
                if self.document.sheet_mode == SheetMode::Cipher || e.encrypted {
                    ("加密只读", t.gold)
                } else if self.document.dirty {
                    ("未保存", t.warn)
                } else {
                    ("已保存", t.success)
                };
            let cy_eye = ov_rect.top() + 17.;
            p.circle_filled(egui::pos2(info_left + 2.5, cy_eye), 2.5, sync_col);
            let credits = self.document.song_info.credits();
            let cat = if credits.is_empty() {
                sheet_category(&e.rel_path)
            } else {
                credits
            };
            paint_runs(
                &p,
                info_left + 10.0,
                cy_eye,
                (title_max_w - 10.0).max(40.0),
                &[
                    (
                        sync_txt.to_string(),
                        FontId::new(10.5, prop.clone()),
                        sync_col,
                    ),
                    (
                        "  ·  ".to_string(),
                        FontId::new(10.5, prop.clone()),
                        t.muted,
                    ),
                    (cat, FontId::new(10.5, prop.clone()), t.muted),
                ],
            );

            let tg = truncate_galley(&p, &e.title, title_font(25.), t.text, title_max_w);
            p.galley(
                egui::pos2(info_left, ov_rect.center().y - tg.size().y / 2.),
                tg,
                t.text,
            );

            let duration = practice::format_mm_ss(self.document.parsed.duration_ms);
            let specs = if compact {
                format!(
                    "{}   ·   {}   ·   {}",
                    duration,
                    e.key,
                    bpm_with_unit(&e.bpm)
                )
            } else {
                format!(
                    "{}    ·    {}    ·    {}    ·    适配 {}",
                    duration,
                    e.key,
                    bpm_with_unit(&e.bpm),
                    e.fit_pct
                )
            };
            paint_runs(
                &p,
                info_left,
                ov_rect.top() + 70.,
                title_max_w,
                &[(specs, FontId::new(12., prop.clone()), t.body)],
            );
            ui.interact(
                Rect::from_min_size(
                    egui::pos2(info_left, ov_rect.top() + 8.),
                    egui::vec2(title_max_w, 70.),
                ),
                egui::Id::new("ov_info_tip"),
                Sense::hover(),
            )
            .on_hover_text(format!(
                "{}\n{}\n{}\n{}",
                e.title,
                self.document.song_info.credits(),
                self.document.song_info.value(Field::Description),
                e.abs_path.display()
            ));
        } else {
            p.text(
                egui::pos2(info_left, ov_rect.top() + 17.0),
                Align2::LEFT_CENTER,
                "本地乐谱库",
                FontId::new(10.5, prop.clone()),
                t.muted,
            );
            p.text(
                egui::pos2(info_left, ov_rect.top() + 30.0),
                Align2::LEFT_TOP,
                "未选择乐谱",
                title_font(22.),
                t.text,
            );
            p.text(
                egui::pos2(info_left, ov_rect.top() + 67.0),
                Align2::LEFT_CENTER,
                "选择左侧曲目，或拖入乐谱和 MIDI 文件",
                FontId::new(11.0, prop.clone()),
                t.muted,
            );
        }

        (play_clicked, listen_clicked)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::score::PlayNote;
    fn note(delay: i64, ch: char) -> PlayNote {
        PlayNote {
            delay,
            time: 100,
            note: Some(ch),
        }
    }

    #[test]
    fn header_summary_helpers_normalize_bpm_notes_and_category() {
        assert_eq!(bpm_value_only("120 BPM"), "120");
        assert_eq!(bpm_value_only("60bpm"), "60");
        assert_eq!(bpm_value_only(""), "—");
        assert_eq!(bpm_with_unit("60 BPM"), "60 BPM");
        assert_eq!(bpm_with_unit("-"), "— BPM");
        assert_eq!(total_note_count("548/548"), "548");
        assert_eq!(total_note_count("96"), "96");
        assert_eq!(sheet_category("游戏音乐/让风告诉你.txt"), "游戏音乐");
        assert_eq!(sheet_category("根目录曲目.txt"), "乐谱库");
        assert_eq!(
            instrument_short_label("011.Grand Piano|平台钢琴"),
            "平台钢琴"
        );
        assert_eq!(
            instrument_short_label("012.Vibraphone|平台钢琴"),
            "平台钢琴"
        );
    }

    #[test]
    fn upcoming_keys_returns_nearest_chord_sorted_in_source_order() {
        let notes = vec![
            note(100, 'c'),
            note(100, 'e'),
            note(100, 'c'),
            note(50, 'q'),
            note(300, 'x'),
            PlayNote {
                delay: 90,
                time: 0,
                note: None,
            },
        ];
        assert_eq!(upcoming_keys_at(&notes, 60), vec!['C', 'E']);
        assert_eq!(upcoming_keys_at(&notes, 100), vec!['C', 'E']);
        assert_eq!(upcoming_keys_at(&notes, 101), vec!['X']);
        assert!(upcoming_keys_at(&notes, 400).is_empty());
    }
}
