use super::TransportFrame;
use crate::app::design::{lerp_color, rgb, Palette};
#[cfg(test)]
use crate::app::design::{palette, UiTheme};
use crate::app::state::AssistantApp;
use crate::app::transport::{black_key_rect, white_key_rect};
use crate::domain::playback as practice;
use eframe::egui;
use egui::{Align2, Color32, FontFamily, FontId, Rect, Rounding, Sense, Stroke};

use crate::domain::score::{IDV_BLACK_KEYS, IDV_WHITE_KEYS};
/// 黑白键共用按下、持续和试音配色。仅空闲与预告状态保留琴键底色。
fn piano_colors(
    t: &Palette,
    cues: &practice::KeyCues,
    key: char,
    flash: Option<char>,
    base: Color32,
) -> (Color32, Color32) {
    let dark_ink = rgb(0x5B, 0x66, 0x77);
    if flash == Some(key) || cues.fresh.contains(&key) {
        return (t.accent, Color32::WHITE);
    }
    if cues.held.contains(&key) {
        return (lerp_color(t.key_white, t.accent, 0.45), dark_ink);
    }
    let bg = if cues.next.contains(&key.to_ascii_uppercase()) {
        lerp_color(base, t.gold, 0.35)
    } else {
        base
    };
    (
        bg,
        if base == t.key_black {
            rgb(0xE2, 0xE8, 0xF0)
        } else {
            dark_ink
        },
    )
}

impl AssistantApp {
    pub(in crate::app::transport) fn ui_keyboard(
        &mut self,
        ui: &mut egui::Ui,
        frame: TransportFrame,
        t: &Palette,
    ) {
        let TransportFrame {
            card,
            enabled,
            has_selection,
            playing_game,
            playing_preview,
            pos_ms,
            sec_s,
            sec_e,
            ..
        } = frame;
        let p = ui.painter().clone();
        let prop = FontFamily::Proportional;
        let l = card.left() + 14.0;
        let rr = card.right() - 14.0;
        let kb_rect = Rect::from_min_max(
            egui::pos2(l, card.top() + 82.0),
            egui::pos2(rr, card.bottom() - 10.0),
        );
        let cues = if has_selection && (playing_game || playing_preview) {
            let options = self.preferences.settings.cues;
            self.playback.keys.configured_cues(
                pos_ms,
                (sec_s, sec_e),
                self.playback.practice.loop_enabled,
                self.playback.practice.speed,
                options,
            )
        } else {
            practice::KeyCues::default()
        };
        let mut clicked_pitch: Option<u8> = None;
        let now = std::time::Instant::now();
        let mut flash_key: Option<char> = None;
        if let Some((midi_f, t0)) = self.follow.key_click_flash {
            if now.duration_since(t0).as_millis() < 180 {
                flash_key = crate::domain::score::idv_key(midi_f as i32);
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(30));
            } else {
                self.follow.key_click_flash = None;
            }
        }

        let key_colors = |key: char, base: Color32| piano_colors(&t, &cues, key, flash_key, base);
        for (i, &(midi, key)) in IDV_WHITE_KEYS.iter().enumerate() {
            let r = white_key_rect(i, kb_rect);
            let on = cues.active(key) || flash_key == Some(key);
            let resp = ui.interact(
                r.shrink2(egui::vec2(0.5, 0.0)),
                egui::Id::new(("idv_white_key", midi)),
                if enabled {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            );
            let (bg, _) = key_colors(key, t.key_white);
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
            if cues.next.contains(&key.to_ascii_uppercase()) {
                let cy = r.bottom() - 17.;
                p.line_segment(
                    [
                        egui::pos2(r.left() + 3., cy),
                        egui::pos2(r.right() - 3., cy),
                    ],
                    Stroke::new(2_f32, if on { t.paper_ink } else { t.gold }),
                );
            }
            if enabled && resp.clicked() {
                clicked_pitch = Some(midi);
                self.follow.key_click_flash = Some((midi, now));
            }
        }

        for &(midi, key) in &IDV_BLACK_KEYS {
            let Some(r) = black_key_rect(midi, kb_rect) else {
                continue;
            };
            let on = cues.active(key) || flash_key == Some(key);
            let resp = ui.interact(
                r,
                egui::Id::new(("idv_black_key", midi)),
                if enabled {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            );
            let (bg, fg) = key_colors(key, t.key_black);
            p.rect_filled(r, Rounding::same(3.0), bg);
            p.rect_stroke(
                r,
                Rounding::same(3.0),
                Stroke::new(
                    1.0_f32,
                    if on {
                        t.accent_deep
                    } else {
                        Color32::from_black_alpha(90)
                    },
                ),
            );
            p.text(
                egui::pos2(r.center().x, r.bottom() - 8.0),
                Align2::CENTER_CENTER,
                key.to_ascii_uppercase().to_string(),
                FontId::new(8.5, prop.clone()),
                fg,
            );
            if cues.next.contains(&key.to_ascii_uppercase()) {
                let cy = r.bottom() - 17.;
                p.line_segment(
                    [
                        egui::pos2(r.left() + 3., cy),
                        egui::pos2(r.right() - 3., cy),
                    ],
                    Stroke::new(2_f32, if on { t.paper_ink } else { t.gold }),
                );
            }
            if enabled && resp.clicked() {
                clicked_pitch = Some(midi);
                self.follow.key_click_flash = Some((midi, now));
            }
        }

        for (i, &(_, key)) in IDV_WHITE_KEYS.iter().enumerate() {
            let r = white_key_rect(i, kb_rect);
            let (_, fg) = key_colors(key, t.key_white);
            p.text(
                egui::pos2(r.center().x, r.bottom() - 9.0),
                Align2::CENTER_CENTER,
                key.to_ascii_uppercase().to_string(),
                FontId::new(9.5, prop.clone()),
                fg,
            );
        }

        for (idx, tag) in [(0usize, "低音"), (7, "中音"), (14, "高音")] {
            let r = white_key_rect(idx, kb_rect);
            p.text(
                egui::pos2(r.left() + 3.0, r.top() + 10.0),
                Align2::LEFT_CENTER,
                tag,
                FontId::new(8.0, prop.clone()),
                rgb(0x7E, 0x73, 0x80),
            );
        }

        if let Some(midi_note) = clicked_pitch {
            if self.playback.midi_device {
                self.playback
                    .midi
                    .play_chime(midi_note, self.audition_program());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn piano_key_press_hold_and_audition_share_colors() {
        for theme in [UiTheme::WarmPaper, UiTheme::ManorDark] {
            let t = palette(theme);
            let cues = practice::KeyCues {
                fresh: vec!['z'],
                held: vec!['s'],
                ..Default::default()
            };
            for base in [t.key_black, t.key_white] {
                assert_eq!(
                    piano_colors(&t, &cues, 'z', None, base),
                    (t.accent, Color32::WHITE)
                );
                assert_eq!(
                    piano_colors(&t, &cues, 's', None, base).0,
                    lerp_color(t.key_white, t.accent, 0.45)
                );
                assert_eq!(
                    piano_colors(&t, &cues, 's', Some('s'), base),
                    (t.accent, Color32::WHITE)
                );
                assert_eq!(piano_colors(&t, &cues, 'a', None, base).0, base);
            }
        }
    }
}
