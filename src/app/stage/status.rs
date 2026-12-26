use crate::app::design::{palette, truncate_galley, Palette, STATUSBAR_H, WIN_RADIUS};
use crate::app::state::AssistantApp;
use crate::meta;
use crate::services::library::SheetMeta;
use eframe::egui;
use egui::{Align2, Color32, FontFamily, FontId, Pos2, Rect, Rounding, Sense, Stroke};

/// Paint a compact keycap chip (e.g. `F9`) and return its width.
fn paint_keycap(p: &egui::Painter, pos: Pos2, text: &str, t: &Palette) -> f32 {
    let font = FontId::new(10.5, FontFamily::Monospace);
    let g = p.layout_no_wrap(text.to_string(), font, t.kbd_fg);
    let w = (g.size().x + 12.0).max(24.0);
    let r = Rect::from_min_size(pos, egui::vec2(w, 18.0));
    p.rect_filled(r, Rounding::same(4.0), t.kbd_bg);
    p.rect_stroke(r, Rounding::same(4.0), Stroke::new(1.0_f32, t.kbd_border));
    p.galley(
        egui::pos2(
            r.center().x - g.size().x / 2.0,
            r.center().y - g.size().y / 2.0,
        ),
        g,
        t.kbd_fg,
    );
    w
}

fn measure_keycap_group_width(p: &egui::Painter, key: &str, label: &str, t: &Palette) -> f32 {
    let kc_font = FontId::new(10.5, FontFamily::Monospace);
    let kg = p.layout_no_wrap(key.to_string(), kc_font, t.kbd_fg);
    let lw = kg.size().x + 12.0_f32;
    let lw = lw.max(24.0);
    let lg = p.layout_no_wrap(
        label.to_string(),
        FontId::new(10.5, FontFamily::Proportional),
        t.muted,
    );
    lw + 4.0 + lg.size().x
}

impl AssistantApp {
    pub(in crate::app) fn ui_status(&mut self, ui: &mut egui::Ui, cur: Option<&SheetMeta>) {
        let screen = ui.max_rect();
        let sx = screen.min.x;
        let sy = screen.min.y;
        let w = screen.width();
        let h = screen.height();
        let rect = |x: f32, y: f32, ww: f32, hh: f32| {
            Rect::from_min_size(egui::pos2(sx + x, sy + y), egui::vec2(ww, hh))
        };
        let prop = FontFamily::Proportional;
        let t = palette(self.preferences.ui_theme);
        let p = ui.painter().clone();
        let has_selection = self.document.current_rel.is_some();
        // ==================================================================
        // Status bar (28 px): elastic width budget, never overlaps
        // ==================================================================
        let bar_rect = rect(0.0, h - STATUSBAR_H, w, STATUSBAR_H);
        p.rect_filled(
            bar_rect,
            Rounding {
                nw: 0.0,
                ne: 0.0,
                sw: WIN_RADIUS,
                se: WIN_RADIUS,
            },
            t.topbar,
        );
        p.line_segment(
            [
                egui::pos2(bar_rect.left(), bar_rect.top()),
                egui::pos2(bar_rect.right(), bar_rect.top()),
            ],
            Stroke::new(1.0_f32, t.border_soft),
        );
        let bcy = bar_rect.center().y;

        let (state_txt, state_col) = if self.playback.player.is_playing() {
            if self.playback.player.is_paused() {
                ("已暂停", t.warn)
            } else {
                ("演奏中", t.accent)
            }
        } else if self.playback.midi.is_playing() {
            if self.playback.midi.is_paused() {
                ("已暂停", t.warn)
            } else {
                ("试听中", t.success)
            }
        } else {
            ("待机", t.muted)
        };

        // Right-aligned state pill like the design's `.state-pill`.
        let sg = p.layout_no_wrap(
            state_txt.to_string(),
            FontId::new(10.5, prop.clone()),
            state_col,
        );
        let pill_w = (sg.size().x + 16.0).max(52.0);
        let pill_rect = Rect::from_center_size(
            egui::pos2(bar_rect.right() - 14.0 - pill_w / 2.0, bcy),
            egui::vec2(pill_w, 20.0),
        );
        p.rect_filled(
            pill_rect,
            Rounding::same(5.0),
            if state_txt == "待机" {
                t.surface
            } else {
                t.accent_soft
            },
        );
        p.galley(
            egui::pos2(
                pill_rect.center().x - sg.size().x / 2.0,
                pill_rect.center().y - sg.size().y / 2.0,
            ),
            sg,
            state_col,
        );

        // Keycap shortcut group immediately left of the state pill.
        let groups: [(&str, &str); 3] = [("F8", "停止"), ("F9", "开始"), ("F10", "暂停")];
        let group_gap = 10.0;
        let keys_total: f32 = groups
            .iter()
            .map(|(k, l)| measure_keycap_group_width(&p, k, l, &t))
            .sum::<f32>()
            + group_gap * 2.0;
        let keys_left = pill_rect.left() - 20.0 - keys_total;
        let mut kx = keys_left;
        for (gk, gl) in groups {
            let kw = paint_keycap(&p, egui::pos2(kx, bcy - 9.0), gk, &t);
            kx += kw + 4.0;
            let lg = p.layout_no_wrap(gl.to_string(), FontId::new(10.5, prop.clone()), t.muted);
            p.galley(egui::pos2(kx, bcy - lg.size().y / 2.0), lg.clone(), t.muted);
            kx += lg.size().x + group_gap;
        }

        // Left status dot + contextual status line (connection lives in topbar).
        p.circle_filled(
            egui::pos2(bar_rect.left() + 17.0, bcy),
            3.0,
            if state_txt == "待机" {
                t.muted
            } else {
                state_col
            },
        );
        let left_x = bar_rect.left() + 27.0;
        let song_title = cur.map(|e| e.title.as_str()).unwrap_or("");
        let left_txt = if self.playback.player.is_playing() {
            if self.playback.player.is_paused() {
                "演奏已暂停 · 按 F10 继续".to_string()
            } else if !song_title.is_empty() {
                format!("正在演奏《{song_title}》 · 实时谱面跟随中")
            } else {
                "正在自动演奏".to_string()
            }
        } else if self.playback.midi.is_playing() {
            if self.playback.midi.is_paused() {
                "试听已暂停 · 按 F10 继续".to_string()
            } else if !song_title.is_empty() {
                format!("正在试听《{song_title}》 · 高亮随播放联动")
            } else {
                "正在试听乐谱".to_string()
            }
        } else if !has_selection {
            "已就绪 · 请选择乐谱或导入乐谱".to_string()
        } else {
            if self.document.dirty {
                "有未保存的修改   ·   Ctrl+S 保存".to_string()
            } else if self.document.editing {
                "正在编辑原谱   ·   Ctrl+S 保存".to_string()
            } else {
                format!(
                    "{}   ·   Ctrl+F 搜索乐谱",
                    self.document.current_rel.as_deref().unwrap_or_default()
                )
            }
        };
        let author = p.text(
            egui::pos2(keys_left - 30., bcy),
            Align2::RIGHT_CENTER,
            format!("作者  {}", meta::AUTHOR),
            FontId::proportional(11.),
            t.body,
        );
        p.line_segment(
            [
                egui::pos2(keys_left - 15., bcy - 6.),
                egui::pos2(keys_left - 15., bcy + 6.),
            ],
            Stroke::new(1.0_f32, t.border),
        );
        let status_max_w = (author.left() - 16.0 - left_x).max(60.0);
        let lg = truncate_galley(
            &p,
            &left_txt,
            FontId::new(10.5, prop.clone()),
            t.muted,
            status_max_w,
        );
        p.galley(egui::pos2(left_x, bcy - lg.size().y / 2.0), lg, t.muted);
        let status_tip = if self.document.status_text.is_empty() {
            left_txt.clone()
        } else {
            format!("{}\n{}", left_txt, self.document.status_text)
        };
        ui.interact(
            Rect::from_min_max(
                egui::pos2(left_x - 8.0, bar_rect.top()),
                egui::pos2(left_x + status_max_w, bar_rect.bottom()),
            ),
            egui::Id::new("status_text_tip"),
            Sense::hover(),
        )
        .on_hover_text(status_tip);

        p.rect_stroke(
            screen,
            Rounding::same(WIN_RADIUS),
            Stroke::new(
                1.0_f32,
                Color32::from_black_alpha(if t.is_dark { 70 } else { 26 }),
            ),
        );
    }
}
