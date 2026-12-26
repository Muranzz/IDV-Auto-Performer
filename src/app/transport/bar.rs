use super::TransportFrame;
use crate::app::design::{
    draw_button, lerp_color, outlined, paint_card, rgb, t_accent_outline, BtnStyle, Icon, Palette,
};
use crate::app::state::AssistantApp;
use crate::app::transport::{bar_x_to_ms, ms_to_bar_x};
use crate::domain::playback as practice;
use eframe::egui;
use egui::{Align2, Color32, FontFamily, FontId, Rect, Rounding, Sense, Stroke};

/// 渐变终点始终与播放头同色。短于圆角的进度由播放头本身覆盖。
fn paint_progress_fill(p: &egui::Painter, bar: Rect, end: f32, t: &Palette) {
    let radius = bar.height() * 0.5;
    let start = bar.left() + radius;
    if end <= start {
        return;
    }
    p.circle_filled(egui::pos2(start, bar.center().y), radius, t.gold);
    let mut mesh = egui::Mesh::default();
    for (x, color) in [(start, t.gold), (end, t.accent)] {
        mesh.colored_vertex(egui::pos2(x, bar.top()), color);
        mesh.colored_vertex(egui::pos2(x, bar.bottom()), color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(2, 1, 3);
    p.add(mesh);
}

/// Quiet borderless mini-control style used on the transport strip, matching
/// the design's `.mini-ctrl` buttons while keeping pure-vector transport icons.
pub(in crate::app) fn stage_mini_style(t: &Palette) -> BtnStyle {
    outlined(
        Color32::TRANSPARENT,
        t.surface,
        t.track,
        t.muted,
        Color32::TRANSPARENT,
        Color32::TRANSPARENT,
    )
    .with_disabled(Color32::TRANSPARENT, t.disabled_fg, None)
}

/// Vector-only symbol for the bottom transport bar icon buttons (drawn with
/// shapes, never font glyphs, so nothing can fall back to a tofu box).
/// `kind`: 0 = rewind (◀◀), 1 = fast-forward (▶▶), 2 = pause bars, 3 = resume ▶.
fn paint_transport_symbol(p: &egui::Painter, c: egui::Pos2, kind: u8, col: Color32) {
    match kind {
        0 => {
            p.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(c.x - 7.0, c.y),
                    egui::pos2(c.x - 0.5, c.y - 5.2),
                    egui::pos2(c.x - 0.5, c.y + 5.2),
                ],
                col,
                Stroke::NONE,
            ));
            p.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(c.x + 1.0, c.y),
                    egui::pos2(c.x + 7.5, c.y - 5.2),
                    egui::pos2(c.x + 7.5, c.y + 5.2),
                ],
                col,
                Stroke::NONE,
            ));
        }
        1 => {
            p.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(c.x + 7.0, c.y),
                    egui::pos2(c.x + 0.5, c.y - 5.2),
                    egui::pos2(c.x + 0.5, c.y + 5.2),
                ],
                col,
                Stroke::NONE,
            ));
            p.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(c.x - 1.0, c.y),
                    egui::pos2(c.x - 7.5, c.y - 5.2),
                    egui::pos2(c.x - 7.5, c.y + 5.2),
                ],
                col,
                Stroke::NONE,
            ));
        }
        2 => {
            p.rect_filled(
                Rect::from_center_size(egui::pos2(c.x - 3.0, c.y), egui::vec2(2.6, 11.0)),
                Rounding::same(1.0),
                col,
            );
            p.rect_filled(
                Rect::from_center_size(egui::pos2(c.x + 3.0, c.y), egui::vec2(2.6, 11.0)),
                Rounding::same(1.0),
                col,
            );
        }
        _ => {
            p.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(c.x - 4.0, c.y - 6.0),
                    egui::pos2(c.x - 4.0, c.y + 6.0),
                    egui::pos2(c.x + 5.5, c.y),
                ],
                col,
                Stroke::NONE,
            ));
        }
    }
}

/// Icon-only transport button matching `t_soft` / `t_accent_outline` chrome.
fn draw_transport_icon_btn(
    ui: &egui::Ui,
    t: &Palette,
    id: egui::Id,
    rect: Rect,
    kind: u8,
    style: BtnStyle,
    enabled: bool,
    tip: &str,
) -> bool {
    let resp = draw_button(ui, id, rect, "", None, style, enabled, 11.0, 7.0);
    let fg = if !enabled {
        t.disabled_fg
    } else if kind == 3 {
        if t.is_dark {
            rgb(0xF4, 0x9A, 0xB3)
        } else {
            t.accent_deep
        }
    } else {
        t.body
    };
    paint_transport_symbol(ui.painter(), rect.center(), kind, fg);
    resp.on_hover_text(tip).clicked()
}

impl AssistantApp {
    pub(in crate::app) fn ui_stage_practice(
        &mut self,
        ui: &mut egui::Ui,
        card: Rect,
        blocked: bool,
        has_selection: bool,
        t: &Palette,
    ) {
        paint_card(
            ui.painter(),
            card,
            10.0,
            t.card,
            Some((t.border_soft, 1.0)),
            false,
        );
        let p = ui.painter().clone();
        let mono = FontFamily::Monospace;
        let l = card.left() + 14.0;
        let rr = card.right() - 14.0;
        let enabled = !blocked && has_selection;

        let playing_game = self.playback.player.is_playing();
        let total_ms = if playing_game {
            self.playback.player.total_ms().max(0)
        } else {
            self.document.parsed.duration_ms.max(0)
        };

        let playing_preview = !playing_game && self.playback.midi.is_playing();
        let pos_ms = if playing_game {
            self.playback.player.position_ms()
        } else if playing_preview {
            self.playback.midi.position_ms()
        } else {
            self.playback.practice.idle_cursor_ms.clamp(0, total_ms)
        };

        // ---- Progress row: current time + thin seek track + total time +
        // pure-vector back/pause/forward icons + 36-key switch (keyboard stays below). ----
        let row_a_y = card.top() + 6.0;
        let row_a_cy = row_a_y + 13.0;
        p.text(
            egui::pos2(l, row_a_cy),
            Align2::LEFT_CENTER,
            practice::format_mm_ss(pos_ms),
            FontId::new(10.5, mono.clone()),
            t.muted,
        );

        let keys_toggle = Rect::from_min_size(egui::pos2(rr - 86., row_a_y), egui::vec2(86., 26.));
        if draw_button(
            ui,
            ui.id().with("toggle_keyboard"),
            keys_toggle,
            if self.follow.show_key_preview {
                "收起琴键"
            } else {
                "展开琴键"
            },
            None,
            if self.follow.show_key_preview {
                t_accent_outline(t)
            } else {
                stage_mini_style(t)
            },
            !blocked,
            12.,
            6.,
        )
        .on_hover_text("显示或隐藏 36 键钢琴，自动记住选择")
        .clicked()
        {
            self.follow.show_key_preview = !self.follow.show_key_preview;
            ui.ctx().request_repaint();
            return;
        }
        let reset_rect = Rect::from_min_size(
            egui::pos2(keys_toggle.left() - 40., row_a_y),
            egui::vec2(32., 26.),
        );
        let fwd_rect = Rect::from_min_size(
            egui::pos2(reset_rect.left() - 5.0 - 28.0, row_a_y),
            egui::vec2(28.0, 26.0),
        );
        let pause_rect = Rect::from_min_size(
            egui::pos2(fwd_rect.left() - 4.0 - 28.0, row_a_y),
            egui::vec2(28.0, 26.0),
        );
        let back_rect = Rect::from_min_size(
            egui::pos2(pause_rect.left() - 4.0 - 28.0, row_a_y),
            egui::vec2(28.0, 26.0),
        );

        let (sec_s, sec_e) = self
            .playback
            .practice
            .range_ms(total_ms.max(1), &self.document.parsed.score);
        let seek_hi = (sec_e - 1).max(sec_s);
        let any_playing = self.playback.player.is_playing() || self.playback.midi.is_playing();
        let any_paused = (self.playback.player.is_playing() && self.playback.player.is_paused())
            || (self.playback.midi.is_playing() && self.playback.midi.is_paused());

        if draw_button(
            ui,
            egui::Id::new("practice_reset_pos"),
            reset_rect,
            "",
            Some(Icon::Reset),
            stage_mini_style(t),
            enabled && total_ms > 0,
            11.5,
            6.0,
        )
        .on_hover_text("回到段落起点（或全曲开头）")
        .clicked()
        {
            self.seek_playback_to(sec_s);
        }
        if draw_transport_icon_btn(
            ui,
            t,
            egui::Id::new("practice_seek_fwd"),
            fwd_rect,
            1,
            stage_mini_style(t),
            enabled && total_ms > 0,
            "快进 5 秒",
        ) {
            self.seek_playback_to((pos_ms + 5000).clamp(sec_s, seek_hi));
        }
        if draw_transport_icon_btn(
            ui,
            t,
            egui::Id::new("practice_pause_toggle"),
            pause_rect,
            if any_paused { 3 } else { 2 },
            if any_paused {
                t_accent_outline(t)
            } else {
                stage_mini_style(t)
            },
            enabled && any_playing,
            if any_paused {
                "继续播放（F10）"
            } else {
                "暂停播放（F10）"
            },
        ) {
            self.playback.toggle_pause();
        }
        if draw_transport_icon_btn(
            ui,
            t,
            egui::Id::new("practice_seek_back"),
            back_rect,
            0,
            stage_mini_style(t),
            enabled && total_ms > 0,
            "后退 5 秒",
        ) {
            self.seek_playback_to((pos_ms - 5000).clamp(sec_s, seek_hi));
        }

        let total_g = p.layout_no_wrap(
            practice::format_mm_ss(total_ms),
            FontId::new(10.5, mono.clone()),
            t.muted,
        );
        let total_left = back_rect.left() - 10.0 - total_g.size().x;
        p.galley(
            egui::pos2(total_left, row_a_cy - total_g.size().y / 2.0),
            total_g,
            t.muted,
        );

        let bar_left = l + 40.0;
        let bar_w = (total_left - 10.0 - bar_left).max(40.0);
        let bar_rect =
            Rect::from_min_size(egui::pos2(bar_left, row_a_cy - 2.0), egui::vec2(bar_w, 4.0));
        let bar_hit = Rect::from_min_size(
            egui::pos2(bar_rect.left() - 4.0, row_a_y),
            egui::vec2(bar_rect.width() + 8.0, 26.0),
        );
        let bar_resp = ui
            .interact(
                bar_hit,
                egui::Id::new("practice_seek_bar"),
                if enabled {
                    Sense::click_and_drag()
                } else {
                    Sense::hover()
                },
            )
            .on_hover_cursor(if enabled {
                egui::CursorIcon::PointingHand
            } else {
                egui::CursorIcon::Default
            });

        p.rect_filled(bar_rect, Rounding::same(2.0), t.track);
        if self.playback.practice.section_enabled && total_ms > 0 {
            let sx = ms_to_bar_x(sec_s, bar_rect.left(), bar_rect.width(), total_ms);
            let ex = ms_to_bar_x(sec_e, bar_rect.left(), bar_rect.width(), total_ms);
            p.rect_filled(
                Rect::from_min_max(
                    egui::pos2(sx, bar_rect.top() - 2.0),
                    egui::pos2(ex.max(sx + 2.0), bar_rect.bottom() + 2.0),
                ),
                Rounding::same(3.0),
                lerp_color(t.track, t.accent, 0.35),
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
        paint_progress_fill(&p, bar_rect, fill_right, t);
        let head_pos = egui::pos2(fill_right, bar_rect.center().y);
        p.circle_filled(head_pos, 3.8, t.accent);

        if bar_resp.hovered() {
            if let Some(hp) = bar_resp.hover_pos() {
                let h_ms = bar_x_to_ms(hp.x, bar_rect.left(), bar_rect.width(), total_ms);
                let pct =
                    (practice::range_progress(h_ms, 0, total_ms) * 100.0).round_ties_even() as i64;
                bar_resp.clone().on_hover_text(format!(
                    "跳转到 {}（{}%）",
                    practice::format_mm_ss(h_ms),
                    pct
                ));
            }
        }
        if enabled && (bar_resp.clicked() || bar_resp.drag_started() || bar_resp.dragged()) {
            if let Some(pp) = bar_resp.interact_pointer_pos() {
                let mut target = bar_x_to_ms(pp.x, bar_rect.left(), bar_rect.width(), total_ms);
                if self.playback.practice.section_enabled {
                    target = target.clamp(sec_s, sec_e.saturating_sub(1).max(sec_s));
                }
                self.seek_playback_to(target);
            }
        }

        let frame = TransportFrame {
            card,
            enabled,
            has_selection,
            playing_game,
            playing_preview,
            pos_ms,
            total_ms,
            sec_s,
            sec_e,
        };
        self.ui_transport_controls(ui, frame, t);
        if self.follow.show_key_preview {
            self.ui_keyboard(ui, frame, t);
        }
    }
}
