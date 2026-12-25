//! Themed stage main window ("庄园剧场" dark / "暖纸剧场" light).
//!
//! Reuses the practice state / sync helpers and pure keyboard geometry from
//! `practice_ui` without modifying that module, so playback, MIDI audition,
//! practice ranges, speed, loop, seek and 36-key chime all keep their real
//! wiring. Only one piano is ever drawn (the collapsible 36-key drawer below).

use super::*;
use crate::sheet::{IDV_BLACK_KEYS, IDV_WHITE_KEYS};

const STAGE_OV_H: f32 = 88.0;
const STAGE_GAP: f32 = 10.0;
const PRAC_BAR_H: f32 = 92.0;
/// Bottom transport card height with the piano open — kept unchanged so the
/// piano keys stay in their exact current bottom position and geometry.
const PRAC_KEYS_H: f32 = 188.0;
const LIB_ROW_H: f32 = 58.0;

#[derive(Clone, Copy)]
enum SheetAction {
    Open,
    Listen,
    Pin,
    Locate,
    Recycle,
}

fn library_menu(
    ui: &mut egui::Ui,
    pinned: bool,
    listening: bool,
    can_listen: bool,
    t: &Palette,
) -> Option<SheetAction> {
    ui.set_min_width(170.);
    let mut choice = None;
    for (label, icon, action, enabled) in [
        ("打开乐谱", Some(Icon::Grid), SheetAction::Open, true),
        (
            if listening {
                "停止试听"
            } else {
                "试听乐谱"
            },
            Some(Icon::Sound),
            SheetAction::Listen,
            can_listen,
        ),
        (
            if pinned {
                "取消收藏"
            } else {
                "收藏置顶"
            },
            Some(Icon::Star),
            SheetAction::Pin,
            true,
        ),
        (
            "打开所在文件夹",
            Some(Icon::Folder),
            SheetAction::Locate,
            true,
        ),
        ("删除乐谱…", Some(Icon::Trash), SheetAction::Recycle, true),
    ] {
        let mut style = *t;
        if matches!(action, SheetAction::Recycle) {
            ui.separator();
            style.body = if t.is_dark {
                rgb(0xff, 0x92, 0x92)
            } else {
                rgb(0xb4, 0x34, 0x46)
            };
            style.text = style.body;
        }
        if stage_menu_item(ui, label, icon, enabled, &style).clicked() {
            choice = Some(action);
            ui.close_menu();
        }
    }
    choice
}

/// Greedy line-breaking over atomic display unit widths (in unit-index order).
/// 简谱仅在完整音组之间换行。
pub(super) fn pack_unit_indices(unit_widths: &[f32], max_w: f32, gap_w: f32) -> Vec<Vec<usize>> {
    let mut rows: Vec<Vec<usize>> = Vec::new();
    let mut cur: Vec<usize> = Vec::new();
    let mut cur_w = 0.0_f32;
    for (u, &w) in unit_widths.iter().enumerate() {
        let w = w.max(0.0);
        let needed = if cur.is_empty() { w } else { cur_w + gap_w + w };
        if cur.is_empty() || needed <= max_w {
            cur.push(u);
            cur_w = needed;
        } else {
            rows.push(std::mem::take(&mut cur));
            cur.push(u);
            cur_w = w;
        }
    }
    if !cur.is_empty() {
        rows.push(cur);
    }
    rows
}

#[cfg(test)]
fn upcoming_keys_at(notes: &[crate::sheet::PlayNote], pos_ms: i64) -> Vec<char> {
    practice::KeyIndex::new(notes).upcoming(pos_ms)
}

/// Strip a trailing `BPM` unit from library metadata (`"120 BPM"` -> `"120"`).
fn bpm_value_only(bpm: &str) -> String {
    let s = bpm.trim();
    let lower = s.to_ascii_lowercase();
    let core = if let Some(rest) = lower.strip_suffix("bpm") {
        &s[..rest.len()]
    } else {
        s
    };
    let t = core.trim();
    if t.is_empty() || t == "-" {
        "—".to_string()
    } else {
        t.to_string()
    }
}

fn bpm_with_unit(bpm: &str) -> String {
    let n = bpm_value_only(bpm);
    if n == "—" {
        "— BPM".to_string()
    } else {
        format!("{n} BPM")
    }
}

/// `SheetMeta::notes` stores `"fit/total"`; the design header shows total notes.
fn total_note_count(notes: &str) -> String {
    let s = notes.trim();
    if let Some((_, total)) = s.rsplit_once('/') {
        let t = total.trim();
        if !t.is_empty() {
            return t.to_string();
        }
    }
    s.to_string()
}

fn sheet_category(rel_path: &str) -> String {
    rel_path
        .rsplit_once('/')
        .map(|(dir, _)| dir.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "游戏音乐".to_string())
}

pub(super) fn instrument_short_label(raw: &str) -> String {
    let name = match raw.split_once('|') {
        Some((_, zh)) if !zh.trim().is_empty() => zh.trim(),
        _ => raw.trim(),
    };
    if name.is_empty() {
        "平台钢琴".to_string()
    } else {
        name.to_string()
    }
}

/// Paint inline text runs left-to-right on a vertical centre line, ellipsizing
/// any overflowing run. Returns the final pen x.
fn paint_runs(
    p: &egui::Painter,
    left: f32,
    cy: f32,
    max_w: f32,
    runs: &[(String, FontId, Color32)],
) -> f32 {
    let mut x = left;
    let end = left + max_w.max(0.0);
    for (text, font, col) in runs {
        if x >= end || text.is_empty() {
            continue;
        }
        let g = if p.layout_no_wrap(text.clone(), font.clone(), *col).size().x > end - x {
            truncate_galley(p, text, font.clone(), *col, end - x)
        } else {
            p.layout_no_wrap(text.clone(), font.clone(), *col)
        };
        let w = g.size().x;
        p.galley(egui::pos2(x, cy - g.size().y / 2.0), g, *col);
        x += w;
    }
    x
}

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
        t.text
    } else if resp.hovered() {
        t.text
    } else {
        t.muted
    };
    p.text(
        egui::pos2(rect.center().x, rect.center().y - 1.0),
        Align2::CENTER_CENTER,
        label,
        FontId::new(12.0, FontFamily::Proportional),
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

/// Quiet borderless mini-control style used on the transport strip, matching
/// the design's `.mini-ctrl` buttons while keeping pure-vector transport icons.
fn stage_mini_style(t: &Palette) -> BtnStyle {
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
    pub(super) fn ui_stage_main(&mut self, ui: &mut egui::Ui, _origin: Pos2, blocked: bool) {
        let ctx = ui.ctx().clone();
        let screen = ui.max_rect();
        let sx = screen.min.x;
        let sy = screen.min.y;
        let w = screen.width();
        let h = screen.height();
        let rect = |x: f32, y: f32, ww: f32, hh: f32| {
            Rect::from_min_size(egui::pos2(sx + x, sy + y), egui::vec2(ww, hh))
        };
        let prop = FontFamily::Proportional;
        let mono = FontFamily::Monospace;
        let icon_id = self.icon_tex.as_ref().map(|t| t.id());
        let t = palette(self.ui_theme);
        let p = ui.painter().clone();

        paint_gradient_rounded(&p, screen, WIN_RADIUS, t.bg_top, t.bg_bot);

        let game_running = player::find_game_window().is_some();

        // ==================================================================
        // Top bar (52 px)
        // ==================================================================
        let top_rect = rect(0.0, 0.0, w, TOPBAR_H);
        p.rect_filled(
            top_rect,
            Rounding {
                nw: WIN_RADIUS,
                ne: WIN_RADIUS,
                sw: 0.0,
                se: 0.0,
            },
            t.topbar,
        );
        p.line_segment(
            [
                egui::pos2(top_rect.left(), top_rect.bottom()),
                egui::pos2(top_rect.right(), top_rect.bottom()),
            ],
            Stroke::new(1.0_f32, t.border_soft),
        );

        if let Some(id) = icon_id {
            p.image(
                id,
                rect(16.0, 12.0, 28.0, 28.0),
                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        let name_x = sx + (if icon_id.is_some() { 52.0 } else { 18.0 });
        let name_galley = p.layout_no_wrap(
            meta::NAME_ZH.to_string(),
            FontId::new(15.5, prop.clone()),
            t.text,
        );
        p.galley(
            egui::pos2(name_x, sy + TOPBAR_H / 2.0 - name_galley.size().y / 2.0),
            name_galley.clone(),
            t.text,
        );
        let ver_x = name_x + name_galley.size().x + 9.0;
        let ver_txt = format!("v{}", meta::VERSION);
        let ver_g = p.layout_no_wrap(ver_txt, FontId::new(10.0, mono.clone()), t.muted);
        let ver_rect = Rect::from_min_size(
            egui::pos2(ver_x, sy + 17.0),
            egui::vec2(ver_g.size().x + 12.0, 18.0),
        );
        p.rect_filled(ver_rect, Rounding::same(5.0), t.surface);
        p.rect_stroke(
            ver_rect,
            Rounding::same(5.0),
            Stroke::new(1.0_f32, t.border_soft),
        );
        p.galley(
            egui::pos2(
                ver_rect.center().x - ver_g.size().x / 2.0,
                ver_rect.center().y - ver_g.size().y / 2.0,
            ),
            ver_g,
            t.muted,
        );
        let mut brand_right = ver_rect.right();

        // Design's gold layout tag after the version chip: `36 键 · 提线木偶剧场`.
        let layout_tag = "36 键 · 提线木偶剧场";
        let lg_tag = p.layout_no_wrap(
            layout_tag.to_string(),
            FontId::new(10.5, prop.clone()),
            t.gold,
        );
        let tag_x = ver_rect.right() + 19.0;
        if w >= 980.0 {
            p.line_segment(
                [
                    egui::pos2(ver_rect.right() + 9.0, sy + 19.0),
                    egui::pos2(ver_rect.right() + 9.0, sy + 33.0),
                ],
                Stroke::new(1.0_f32, t.border_soft),
            );
            p.galley(
                egui::pos2(sx + tag_x, sy + TOPBAR_H / 2.0 - lg_tag.size().y / 2.0),
                lg_tag.clone(),
                t.gold,
            );
            brand_right = sx + tag_x + lg_tag.size().x;
        }

        // Window close / minimize at the far right.
        let close_rect = Rect::from_center_size(
            egui::pos2(sx + w - 26.0, sy + TOPBAR_H / 2.0),
            egui::vec2(26.0, 26.0),
        );
        let min_rect = close_rect.translate(egui::vec2(-28.0, 0.0));
        let mut win_close = false;
        let mut win_min = false;
        if draw_window_button_themed(ui, close_rect, "win_close", true, &t).clicked() && !blocked {
            win_close = true;
        }
        if draw_window_button_themed(ui, min_rect, "win_min", false, &t).clicked() && !blocked {
            win_min = true;
        }

        let set_w = if w >= 980.0 { 74.0 } else { 64.0 };
        let set_rect = Rect::from_min_size(
            egui::pos2(min_rect.left() - 8.0 - set_w, sy + 12.0),
            egui::vec2(set_w, 28.0),
        );
        let pin_w = if w >= 1000.0 { 68.0 } else { 34.0 };
        let pin_rect = Rect::from_min_size(
            egui::pos2(set_rect.left() - 6.0 - pin_w, sy + 12.0),
            egui::vec2(pin_w, 28.0),
        );
        let mut settings_clicked = false;
        let mut pin_toggle = false;

        if draw_button(
            ui,
            egui::Id::new("open_setup"),
            set_rect,
            "设置",
            Some(Icon::Gear),
            t_soft(&t),
            !blocked,
            12.0,
            8.0,
        )
        .clicked()
        {
            settings_clicked = true;
        }

        let pin_style = if self.always_on_top {
            t_accent_outline(&t)
        } else {
            t_soft(&t)
        };
        if draw_button(
            ui,
            egui::Id::new("toggle_pin"),
            pin_rect,
            if pin_w > 40.0 { "置顶" } else { "钉" },
            if pin_w > 40.0 { Some(Icon::Pin) } else { None },
            pin_style,
            !blocked,
            11.5,
            8.0,
        )
        .on_hover_text(if self.always_on_top {
            "窗口已置顶，点击取消置顶"
        } else {
            "窗口置顶：保持在其他窗口之上"
        })
        .clicked()
        {
            pin_toggle = true;
        }

        // Neutral game-connection pill (amber when absent — editing & MIDI
        // preview still work without the game running). Theme switching lives
        // exclusively in the Settings modal (no topbar shortcut).
        let mut right_cluster_left = pin_rect.left();
        if w >= 980.0 {
            let (mode_txt, mode_bg, mode_bd, mode_fg) = if game_running {
                ("游戏已连接", t.success_bg, t.success_border, t.success)
            } else {
                ("未连接游戏", t.warn_bg, t.warn_border, t.warn)
            };
            let mg = p.layout_no_wrap(
                mode_txt.to_string(),
                FontId::new(10.5, prop.clone()),
                mode_fg,
            );
            let mode_w = mg.size().x + 30.0;
            let mode_rect = Rect::from_min_size(
                egui::pos2(pin_rect.left() - 8.0 - mode_w, sy + 13.0),
                egui::vec2(mode_w, 26.0),
            );
            if mode_rect.left() >= brand_right + 12.0 {
                ui.interact(mode_rect, egui::Id::new("game_status"), Sense::hover())
                    .on_hover_text(if game_running {
                        "已检测到第五人格游戏窗口，可使用全局快捷键与自动演奏"
                    } else {
                        "未检测到第五人格窗口：仍可正常编辑乐谱、试听 MIDI 与练习；自动演奏请打开游戏后使用 F9"
                    });
                p.rect_filled(mode_rect, Rounding::same(6.0), mode_bg);
                p.rect_stroke(
                    mode_rect,
                    Rounding::same(6.0),
                    Stroke::new(1.0_f32, mode_bd),
                );
                p.circle_filled(
                    egui::pos2(mode_rect.left() + 11.0, mode_rect.center().y),
                    5.0,
                    lerp_color(mode_bg, mode_fg, 0.22),
                );
                p.circle_filled(
                    egui::pos2(mode_rect.left() + 11.0, mode_rect.center().y),
                    2.8,
                    mode_fg,
                );
                p.galley(
                    egui::pos2(
                        mode_rect.left() + 19.0,
                        mode_rect.center().y - mg.size().y / 2.0,
                    ),
                    mg,
                    mode_fg,
                );
                right_cluster_left = mode_rect.left();
            }
        }

        // Design's vertical separator before the window minimize/close controls.
        p.line_segment(
            [
                egui::pos2(min_rect.left() - 4.0, sy + TOPBAR_H / 2.0 - 8.0),
                egui::pos2(min_rect.left() - 4.0, sy + TOPBAR_H / 2.0 + 8.0),
            ],
            Stroke::new(1.0_f32, t.border_soft),
        );

        // Drag region (brand area + space before game pill) and window resize.
        let drag_right = (right_cluster_left - 10.0).max(brand_right + 6.0);
        let drag_rect = Rect::from_min_max(
            egui::pos2(sx + 4.0, sy),
            egui::pos2(drag_right, sy + TOPBAR_H),
        );
        if ui
            .interact(
                drag_rect,
                egui::Id::new("title_drag"),
                Sense::click_and_drag(),
            )
            .drag_started()
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }

        let outer = screen.expand(WIN_SHADOW_PAD);
        let resize_border = WIN_SHADOW_PAD + 4.0;
        let corner = WIN_RADIUS + WIN_SHADOW_PAD;
        let resize_rects = [
            (
                "resize_n",
                Rect::from_min_size(
                    egui::pos2(outer.left() + corner, outer.top()),
                    egui::vec2(outer.width() - corner * 2.0, resize_border),
                ),
                egui::ResizeDirection::North,
                egui::CursorIcon::ResizeNorth,
            ),
            (
                "resize_s",
                Rect::from_min_size(
                    egui::pos2(outer.left(), outer.bottom() - resize_border),
                    egui::vec2(outer.width() - corner * 2.0, resize_border),
                ),
                egui::ResizeDirection::South,
                egui::CursorIcon::ResizeSouth,
            ),
            (
                "resize_w",
                Rect::from_min_size(
                    egui::pos2(outer.left(), outer.top() + corner),
                    egui::vec2(resize_border, outer.height() - corner * 2.0),
                ),
                egui::ResizeDirection::West,
                egui::CursorIcon::ResizeWest,
            ),
            (
                "resize_e",
                Rect::from_min_size(
                    egui::pos2(outer.right() - resize_border, outer.top() + corner),
                    egui::vec2(resize_border, outer.height() - corner * 2.0),
                ),
                egui::ResizeDirection::East,
                egui::CursorIcon::ResizeEast,
            ),
            (
                "resize_nw",
                Rect::from_min_size(outer.min, egui::vec2(corner, corner)),
                egui::ResizeDirection::NorthWest,
                egui::CursorIcon::ResizeNorthWest,
            ),
            (
                "resize_ne",
                Rect::from_min_size(
                    egui::pos2(outer.right() - corner, outer.top()),
                    egui::vec2(corner, corner),
                ),
                egui::ResizeDirection::NorthEast,
                egui::CursorIcon::ResizeNorthEast,
            ),
            (
                "resize_sw",
                Rect::from_min_size(
                    egui::pos2(outer.left(), outer.bottom() - corner),
                    egui::vec2(corner, corner),
                ),
                egui::ResizeDirection::SouthWest,
                egui::CursorIcon::ResizeSouthWest,
            ),
            (
                "resize_se",
                Rect::from_min_size(
                    egui::pos2(outer.right() - corner, outer.bottom() - corner),
                    egui::vec2(corner, corner),
                ),
                egui::ResizeDirection::SouthEast,
                egui::CursorIcon::ResizeSouthEast,
            ),
        ];
        for (id, rrect, direction, cursor) in resize_rects {
            let resp = ui
                .interact(rrect, egui::Id::new(id), Sense::click_and_drag())
                .on_hover_cursor(cursor);
            if resp.drag_started() {
                ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
            }
        }

        // ==================================================================
        // Left sidebar: library
        // ==================================================================
        let side_h = h - TOPBAR_H - STATUSBAR_H;
        let sb = rect(0.0, TOPBAR_H, SIDEBAR_W, side_h);
        p.rect_filled(
            sb,
            Rounding {
                nw: 0.0,
                ne: 0.0,
                sw: WIN_RADIUS,
                se: 0.0,
            },
            t.sidebar,
        );
        p.line_segment(
            [
                egui::pos2(sb.right(), sb.top()),
                egui::pos2(sb.right(), sb.bottom()),
            ],
            Stroke::new(1.0_f32, t.border_soft),
        );

        let top = sy + TOPBAR_H;
        let sb_title_g = p.layout_no_wrap(
            "乐谱库".to_string(),
            FontId::new(13.5, prop.clone()),
            t.text,
        );
        p.galley(
            egui::pos2(sx + 14.0, top + 13.0),
            sb_title_g.clone(),
            t.text,
        );

        let ref_rect = Rect::from_min_size(
            egui::pos2(sb.right() - 13.0 - 25.0, top + 10.0),
            egui::vec2(25.0, 24.0),
        );
        let ref_resp = ui
            .interact(
                ref_rect,
                egui::Id::new("lib_refresh"),
                if blocked {
                    Sense::hover()
                } else {
                    Sense::click()
                },
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if ref_resp.hovered() && !blocked {
            p.rect_filled(ref_rect, Rounding::same(6.0), t.surface);
        }
        p.text(
            ref_rect.center(),
            Align2::CENTER_CENTER,
            "↻",
            FontId::new(15.0, prop.clone()),
            if ref_resp.hovered() && !blocked {
                t.text
            } else {
                t.muted
            },
        );
        ref_resp.clone().on_hover_text("刷新乐谱目录");
        if ref_resp.clicked() && !blocked {
            self.request_rescan(&ctx);
        }

        let mut locate = false;
        if self.current_rel.is_some() {
            let area = ref_rect.translate(egui::vec2(-29., 0.));
            let center = area.center();
            let resp = ui
                .interact(area, ui.id().with("locate_current"), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let ink = if resp.hovered() { t.accent } else { t.muted };
            p.circle_stroke(center, 5.6, Stroke::new(1.3_f32, ink));
            p.circle_filled(center, 2., ink);
            for d in [
                egui::vec2(0., 1.),
                egui::vec2(1., 0.),
                egui::vec2(-1., 0.),
                egui::vec2(0., -1.),
            ] {
                p.line_segment(
                    [center + d * 5.6, center + d * 8.],
                    Stroke::new(1.3_f32, ink),
                );
            }
            if resp.on_hover_text("定位当前曲目，必要时清除筛选").clicked() && !blocked
            {
                locate = true;
                if !self
                    .library
                    .visible
                    .iter()
                    .any(|&i| Some(&self.library.entries[i].rel_path) == self.current_rel.as_ref())
                {
                    self.library.query.clear();
                    self.library.only_pinned = false;
                    self.library.rebuild_visible();
                }
            }
        }
        let count_str = if self.library.visible.len() != self.library.entries.len() {
            format!(
                "{}/{}",
                self.library.visible.len(),
                self.library.entries.len()
            )
        } else {
            self.library.entries.len().to_string()
        };
        let cg = p.layout_no_wrap(count_str.clone(), FontId::new(10.0, mono.clone()), t.muted);
        let count_rect = Rect::from_min_size(
            egui::pos2(sx + 14.0 + sb_title_g.size().x + 7.0, top + 13.0),
            egui::vec2(cg.size().x + 12.0, 18.0),
        );
        p.rect_filled(count_rect, Rounding::same(5.0), t.surface);
        p.text(
            count_rect.center(),
            Align2::CENTER_CENTER,
            &count_str,
            FontId::new(10.0, mono.clone()),
            t.muted,
        );

        // Three filter chips with matching vector icons: [▦ 全部] [★ 收藏] [◷ 最近演奏].
        let filter_specs = [
            ("全部", 58.0_f32, 0u8, Icon::Grid),
            ("收藏", 58.0, 1, Icon::Star),
            ("最近打开", 80.0, 2, Icon::Clock),
        ];
        let mut reset_list = false;
        let mut fx = sx + 12.0;
        for (label, cw, kind, chip_icon) in filter_specs {
            let chip = Rect::from_min_size(egui::pos2(fx, top + 40.0), egui::vec2(cw, 24.0));
            let active = match kind {
                0 => !self.library.only_pinned && !self.library.recent_first,
                1 => self.library.only_pinned,
                _ => self.library.recent_first,
            };
            let resp = ui
                .interact(
                    chip,
                    ui.id().with(("lib_filter_chip", kind)),
                    if blocked {
                        Sense::hover()
                    } else {
                        Sense::click()
                    },
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let (bg, bd, fg) = if active {
                (t.accent_soft, t.accent_soft_border, t.accent)
            } else if resp.hovered() && !blocked {
                (t.surface, Color32::TRANSPARENT, t.body)
            } else {
                (Color32::TRANSPARENT, Color32::TRANSPARENT, t.muted)
            };
            p.rect_filled(chip, Rounding::same(6.0), bg);
            if active {
                p.rect_stroke(chip, Rounding::same(6.0), Stroke::new(1.0_f32, bd));
            }
            let galley = p.layout_no_wrap(label.to_owned(), FontId::new(11.5, prop.clone()), fg);
            let (iw, igap) = (12.0_f32, 4.5_f32);
            let total_w = iw + igap + galley.size().x;
            let sx0 = chip.center().x - total_w / 2.0;
            paint_icon_scaled(
                &p,
                chip_icon,
                egui::pos2(sx0 + iw / 2.0, chip.center().y),
                0.72,
                fg,
            );
            p.galley(
                egui::pos2(sx0 + iw + igap, chip.center().y - galley.size().y / 2.0),
                galley,
                fg,
            );
            if resp.clicked() && !blocked {
                match kind {
                    0 => {
                        self.library.only_pinned = false;
                        self.library.recent_first = false;
                    }
                    1 => {
                        self.library.only_pinned = !self.library.only_pinned;
                        if self.library.only_pinned {
                            self.library.recent_first = false;
                        }
                    }
                    _ => {
                        self.library.recent_first = !self.library.recent_first;
                        if self.library.recent_first {
                            self.library.only_pinned = false;
                        }
                    }
                }
                self.library.rebuild_visible();
                reset_list = true;
            }
            fx += cw + 5.0;
        }

        // Search input aligned to the design's `search-wrap` slot.
        let search_id = egui::Id::new("lib_search");
        let search_focused = ui.memory(|m| m.has_focus(search_id));
        let search_rect = rect(12.0, TOPBAR_H + 72.0, SIDEBAR_W - 24.0, 31.0);
        p.rect_filled(
            search_rect,
            Rounding::same(7.0),
            if search_focused { t.card } else { t.inset },
        );
        p.rect_stroke(
            search_rect,
            Rounding::same(7.0),
            Stroke::new(
                1.0_f32,
                if search_focused {
                    t.accent_soft_border
                } else {
                    t.border_soft
                },
            ),
        );
        let pc = egui::pos2(search_rect.left() + 14.0, search_rect.center().y - 1.0);
        p.circle_stroke(
            pc,
            4.2,
            Stroke::new(1.5_f32, if search_focused { t.accent } else { t.muted }),
        );
        p.line_segment(
            [
                egui::pos2(pc.x + 3.0, pc.y + 3.0),
                egui::pos2(pc.x + 6.0, pc.y + 6.0),
            ],
            Stroke::new(1.5_f32, if search_focused { t.accent } else { t.muted }),
        );
        let search_edit_rect = Rect::from_min_max(
            egui::pos2(search_rect.left() + 25.0, search_rect.top()),
            egui::pos2(search_rect.right() - 29.0, search_rect.bottom()),
        );
        let mut query_changed = false;
        let mut action = None;
        let focus_search =
            !blocked && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::F));
        let open_first =
            !blocked && search_focused && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if !self.library.query.is_empty() {
            let clear = Rect::from_center_size(
                egui::pos2(search_rect.right() - 15., search_rect.center().y),
                egui::vec2(24., 24.),
            );
            let resp = ui
                .interact(clear, ui.id().with("clear_search"), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            p.text(
                clear.center(),
                Align2::CENTER_CENTER,
                "×",
                FontId::new(16., prop.clone()),
                if resp.hovered() { t.accent } else { t.muted },
            );
            if !blocked
                && (resp.clicked()
                    || (search_focused && ui.input(|i| i.key_pressed(egui::Key::Escape))))
            {
                self.library.query.clear();
                query_changed = true;
            }
            resp.on_hover_text("清空搜索（Esc）");
        }
        ui.scope_builder(egui::UiBuilder::new().max_rect(search_edit_rect), |ui| {
            ui.style_mut().override_font_id = Some(FontId::new(11.5, prop.clone()));
            ui.style_mut().visuals.override_text_color = Some(t.text);
            ui.style_mut().visuals.widgets.inactive.bg_stroke = Stroke::NONE;
            ui.style_mut().visuals.widgets.hovered.bg_stroke = Stroke::NONE;
            ui.style_mut().visuals.widgets.active.bg_stroke = Stroke::NONE;
            let resp = ui.add_sized(
                [search_edit_rect.width(), search_edit_rect.height()],
                egui::TextEdit::singleline(&mut self.library.query)
                    .interactive(!blocked)
                    .id(search_id)
                    .frame(false)
                    .vertical_align(egui::Align::Center)
                    .hint_text(
                        egui::RichText::new("曲名、目录或文件名   Ctrl+F")
                            .size(11.5)
                            .color(t.muted),
                    )
                    .desired_width(f32::INFINITY),
            );
            if focus_search {
                resp.request_focus();
            }
            if resp.changed() {
                query_changed = true;
            }
        });
        if query_changed {
            self.library.rebuild_visible();
            reset_list = true;
        }
        if open_first {
            if let Some(&i) = self.library.visible.first() {
                action = Some((self.library.entries[i].rel_path.clone(), SheetAction::Open));
            }
        }

        // Design list starts directly below search (no extra "全部曲目" band).
        let list_top_y = TOPBAR_H + 111.0;
        let list_rect = rect(
            8.0,
            list_top_y,
            SIDEBAR_W - 16.0,
            h - STATUSBAR_H - list_top_y - 50.0,
        );
        let playing = self.player.is_playing() || self.midi.is_playing();
        if self.library.visible.is_empty() {
            let (msg, sub) = if self.library.scanning {
                ("正在扫描乐谱…", "稍候片刻，正在读取乐谱文件夹")
            } else if self.library.entries.is_empty() {
                ("乐谱库为空", "点击下方「导入乐谱」添加曲目")
            } else if self.library.only_pinned && self.library.query.trim().is_empty() {
                ("还没有收藏的乐谱", "点击右侧 ☆ 收藏常用曲目")
            } else {
                ("没有找到匹配的乐谱", "试试清空关键词或关闭收藏筛选")
            };
            p.text(
                egui::pos2(list_rect.center().x, list_rect.center().y - 12.0),
                Align2::CENTER_CENTER,
                msg,
                FontId::new(12.5, prop.clone()),
                t.body,
            );
            p.text(
                egui::pos2(list_rect.center().x, list_rect.center().y + 10.0),
                Align2::CENTER_CENTER,
                sub,
                FontId::new(10.5, prop.clone()),
                t.muted,
            );
        } else {
            let entries = &self.library.entries;
            let visible = &self.library.visible;
            let pinned_set = &self.library.pinned_set;
            let cur_rel = self.current_rel.clone();
            ui.scope_builder(egui::UiBuilder::new().max_rect(list_rect), |ui| {
                ui.set_clip_rect(list_rect);
                ui.style_mut().visuals.selection.bg_fill = t.accent_soft;
                ui.style_mut().visuals.selection.stroke = Stroke::new(1.0_f32, t.text);
                let mut scroll = egui::ScrollArea::vertical()
                    .id_salt("library_list")
                    .auto_shrink([false, false]);
                if locate {
                    if let Some(row) = visible
                        .iter()
                        .position(|&i| Some(&entries[i].rel_path) == cur_rel.as_ref())
                    {
                        let offset = row as f32 * (LIB_ROW_H + ui.spacing().item_spacing.y)
                            - (list_rect.height() - LIB_ROW_H) * 0.5;
                        scroll = scroll.vertical_scroll_offset(offset.max(0.));
                    }
                } else if reset_list {
                    scroll = scroll.vertical_scroll_offset(0.);
                }
                scroll.show_rows(ui, LIB_ROW_H, visible.len(), |ui, range| {
                    let p = ui
                        .painter()
                        .with_clip_rect(list_rect.intersect(ui.clip_rect()));
                    for vi in range {
                        let idx = visible[vi];
                        let e = &entries[idx];
                        let selected = cur_rel.as_deref() == Some(e.rel_path.as_str());
                        let pinned = pinned_set.contains(&e.rel_path);
                        let row_full = ui
                            .allocate_exact_size(
                                egui::vec2(ui.available_width(), LIB_ROW_H),
                                Sense::hover(),
                            )
                            .0;
                        let row = Rect::from_min_size(
                            row_full.min + egui::vec2(4.0, 0.0),
                            egui::vec2(row_full.width() - 8.0, LIB_ROW_H - 3.0),
                        );
                        let row_resp = ui
                            .interact(
                                row,
                                ui.id().with(("stage_sheet_row", &e.rel_path)),
                                Sense::click(),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        let star_rect = Rect::from_center_size(
                            egui::pos2(row.right() - 16.0, row.top() + 15.0),
                            egui::vec2(22.0, 22.0),
                        );
                        let star_resp = ui
                            .interact(
                                star_rect,
                                ui.id().with(("stage_sheet_pin", &e.rel_path)),
                                Sense::click(),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand);

                        if selected {
                            p.rect_filled(row, Rounding::same(8.0), t.accent_soft);
                            p.rect_stroke(
                                row,
                                Rounding::same(8.0),
                                Stroke::new(1.0_f32, t.accent_soft_border),
                            );
                            p.rect_filled(
                                Rect::from_min_size(
                                    egui::pos2(row.left(), row.top() + 10.0),
                                    egui::vec2(3.0, row.height() - 20.0),
                                ),
                                Rounding::same(1.5),
                                t.accent,
                            );
                        } else if !blocked
                            && (row_resp.hovered()
                                || row_resp.context_menu_opened()
                                || star_resp.context_menu_opened()
                                || star_resp.hovered())
                        {
                            p.rect_filled(row, Rounding::same(8.0), t.surface);
                        }

                        let star_col = if pinned || (star_resp.hovered() && !blocked) {
                            t.gold
                        } else {
                            t.muted
                        };
                        p.text(
                            star_rect.center(),
                            Align2::CENTER_CENTER,
                            if pinned { "★" } else { "☆" },
                            FontId::new(14.0, prop.clone()),
                            star_col,
                        );

                        // Two-line song row: title line on top, `key · BPM` + fit badge below.
                        let live = selected && playing;
                        let title_left = row.left() + if live { 30. } else { 11. };
                        if live {
                            paint_icon_scaled(
                                &p,
                                Icon::Sound,
                                egui::pos2(row.left() + 17., row.top() + 15.),
                                0.78,
                                t.accent,
                            );
                        }
                        let title_col = if selected { t.accent } else { t.text };
                        let title_right = star_rect.left() - 4.0;
                        let tg = truncate_galley(
                            &p,
                            &e.title,
                            FontId::new(13., prop.clone()),
                            title_col,
                            (title_right - title_left).max(30.0),
                        );
                        p.galley(egui::pos2(title_left, row.top() + 6.0), tg, title_col);

                        let fit_txt = if selected && self.dirty {
                            "未保存".to_owned()
                        } else if e.encrypted {
                            "加密".to_string()
                        } else if e.parse_ok {
                            e.fit_pct.clone()
                        } else {
                            "异常".to_string()
                        };
                        let fit_col = if selected && self.dirty {
                            t.warn
                        } else if e.encrypted {
                            t.gold
                        } else if e.fit_full {
                            t.success
                        } else {
                            t.warn
                        };
                        let fg = p.layout_no_wrap(fit_txt, FontId::new(10., prop.clone()), fit_col);
                        let fit_left = row.right() - 10. - fg.size().x - 12.;
                        let chip = Rect::from_min_size(
                            egui::pos2(fit_left, row.top() + 29.),
                            egui::vec2(fg.size().x + 12., 18.),
                        );
                        p.rect_filled(
                            chip,
                            Rounding::same(5.),
                            lerp_color(
                                if selected { t.accent_soft } else { t.sidebar },
                                fit_col,
                                0.12,
                            ),
                        );
                        p.galley(
                            egui::pos2(fit_left + 6., chip.center().y - fg.size().y / 2.),
                            fg,
                            fit_col,
                        );
                        let meta_key = if e.key.is_empty() {
                            "—".to_string()
                        } else {
                            e.key.clone()
                        };
                        let meta_bpm = if matches!(e.bpm.trim(), "" | "-" | "—") {
                            String::new()
                        } else {
                            format!("  ·  {}", bpm_with_unit(&e.bpm))
                        };
                        let meta_max_w = (fit_left - 6.0 - title_left).max(24.0);
                        paint_runs(
                            &p,
                            title_left,
                            row.top() + 38.0,
                            meta_max_w,
                            &[
                                (
                                    if !self.settings.view.show_format {
                                        "".into()
                                    } else if e.rel_path.to_ascii_lowercase().ends_with(".dms") {
                                        "DMS  ".into()
                                    } else {
                                        "TXT  ".into()
                                    },
                                    FontId::new(10., mono.clone()),
                                    t.muted,
                                ),
                                (meta_key, FontId::new(10.5, mono.clone()), t.body),
                                (meta_bpm, FontId::new(10.5, prop.clone()), t.muted),
                            ],
                        );

                        if !blocked {
                            let choose = |kind| Some((e.rel_path.clone(), kind));
                            if star_resp.clicked() {
                                action = choose(SheetAction::Pin);
                            } else if row_resp.double_clicked()
                                && self.settings.view.double_listen
                                && self.midi_device
                                && e.parse_ok
                                && !self.player.is_playing()
                            {
                                action = choose(SheetAction::Listen);
                            } else if row_resp.clicked() {
                                action = choose(SheetAction::Open);
                            }
                            for resp in [&row_resp, &star_resp] {
                                resp.context_menu(|ui| {
                                    if let Some(kind) = library_menu(
                                        ui,
                                        pinned,
                                        selected && self.is_btn2_playing,
                                        self.midi_device && e.parse_ok && !self.player.is_playing(),
                                        &t,
                                    ) {
                                        action = choose(kind);
                                    }
                                });
                            }
                            star_resp.on_hover_text(if pinned {
                                "取消收藏"
                            } else {
                                "收藏置顶"
                            });
                            if self.settings.view.show_tip {
                                let tip = if self.settings.view.double_listen
                                    && self.midi_device
                                    && e.parse_ok
                                {
                                    "双击试听 · 右键管理"
                                } else {
                                    "右键管理"
                                };
                                row_resp.on_hover_text(format!(
                                    "{}\n{}\n{tip}",
                                    e.rel_path,
                                    e.error.clone().unwrap_or_else(|| format!(
                                        "{} · {} 音符",
                                        e.beats, e.notes
                                    ))
                                ));
                            }
                        }
                    }
                });
            });
        }

        let foot_y = h - STATUSBAR_H - 38.0;
        p.line_segment(
            [
                egui::pos2(sx + 12.0, sy + foot_y - 8.0),
                egui::pos2(sb.right() - 12.0, sy + foot_y - 8.0),
            ],
            Stroke::new(1.0_f32, t.border_soft),
        );
        let fw = (SIDEBAR_W - 24.0 - 60.0 - 12.0) / 2.0;
        let folder_rect = rect(12.0, foot_y, 60., 30.0);
        let import_rect = rect(78., foot_y, fw, 30.0);
        let midi_rect = rect(84. + fw, foot_y, fw, 30.0);
        if draw_button(
            ui,
            egui::Id::new("lib_open_folder"),
            folder_rect,
            "目录",
            Some(Icon::Folder),
            t_secondary(&t),
            !blocked,
            11.5,
            7.0,
        )
        .on_hover_text("在资源管理器中打开乐谱文件夹")
        .clicked()
        {
            let root = self.library.root.clone();
            let _ = std::fs::create_dir_all(&root);
            let _ = std::process::Command::new("explorer").arg(&root).spawn();
        }
        if draw_button(
            ui,
            egui::Id::new("lib_import"),
            import_rect,
            "导入乐谱",
            Some(Icon::Import),
            t_accent_outline(&t),
            !blocked,
            11.5,
            7.0,
        )
        .on_hover_text("选择 .txt / .dms 简谱或 .mid / .midi 文件导入（也可直接拖入窗口）")
        .clicked()
        {
            self.import_any_file(&ctx);
        }
        if draw_button(
            ui,
            egui::Id::new("lib_midi_import"),
            midi_rect,
            "导入 MIDI",
            Some(Icon::Sound),
            t_teal_outline(&t),
            !blocked,
            11.5,
            7.,
        )
        .on_hover_text("打开 MIDI 导入页，选择文件并预览转换结果")
        .clicked()
            && !blocked
        {
            self.btn_midi_import_clicked();
        }

        if !blocked {
            if let Some((rel, kind)) = action {
                match kind {
                    SheetAction::Pin => self.toggle_pin(&rel),
                    SheetAction::Open => self.open_sheet(&rel, true),
                    SheetAction::Listen => {
                        self.open_sheet(&rel, true);
                        if self.current_rel.as_deref() == Some(rel.as_str())
                            && !self.player.is_playing()
                        {
                            self.btn_listen_clicked();
                        }
                    }
                    SheetAction::Recycle => self.ask_recycle_sheet(&rel),
                    SheetAction::Locate => {
                        if let Some(e) = self.library.entry(&rel) {
                            if let Err(error) = std::process::Command::new("explorer.exe")
                                .arg("/select,")
                                .arg(&e.abs_path)
                                .spawn()
                            {
                                self.show_msg("无法打开文件夹", &error.to_string());
                            }
                        }
                    }
                }
            }
        }
        let has_selection = self.current_rel.is_some();

        // ==================================================================
        // Right workspace: compact song header + score card + bottom transport/piano.
        let mx = SIDEBAR_W + 12.0;
        let my = TOPBAR_H + 12.0;
        let mw = w - SIDEBAR_W - 24.0;
        let mh = h - TOPBAR_H - STATUSBAR_H - 24.0;
        let cur: Option<SheetMeta> = self
            .current_rel
            .as_deref()
            .and_then(|r| self.library.entry(r))
            .cloned();

        let prac_h = if self.show_key_preview {
            PRAC_KEYS_H
        } else {
            PRAC_BAR_H
        };
        let ed_h = (mh - STAGE_OV_H - STAGE_GAP - prac_h - STAGE_GAP).max(130.0);
        let ov_rect = rect(mx, my, mw, STAGE_OV_H);
        let ed_rect = rect(mx, my + STAGE_OV_H + STAGE_GAP, mw, ed_h);
        let prac_rect = Rect::from_min_max(
            egui::pos2(ov_rect.left(), ed_rect.bottom() + STAGE_GAP),
            egui::pos2(ov_rect.right(), ed_rect.bottom() + STAGE_GAP + prac_h),
        );

        // ---- Overview card (design's 3-line song-card + right action cluster) ----
        paint_card(&p, ov_rect, 10.0, t.card, Some((t.border_soft, 1.0)), false);

        // Two-state primary play button ("开始演奏"/"停止演奏") to the RIGHT of [试听].
        // Left-to-right order: [音色] [试听] [开始演奏/停止演奏].
        let inst_w = if ov_rect.width() < 680.0 {
            114.0
        } else {
            126.0
        };
        let play_w = 136.0;
        let listen_w = 90.0;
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

        let game_playing = self.player.is_playing();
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

        let (listen_label, listen_icon) = if self.is_btn2_playing {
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
            !blocked && has_selection && self.midi_device,
            12.5,
            8.0,
        );
        if self.midi_device {
            listen_resp = listen_resp.on_hover_text("使用本机 MIDI 音色试听谱面（不需要打开游戏）");
        } else {
            listen_resp = listen_resp.on_hover_text("未检测到可用的 MIDI 输出设备");
        }
        let listen_clicked = listen_resp.clicked();

        // Two-tier instrument selector: small "试听音色" caption above the name.
        let inst_selected_short = midi_data()
            .instruments
            .get(self.instrument as usize)
            .map(|raw| instrument_short_label(raw))
            .unwrap_or_else(|| "平台钢琴".to_string());
        let inst_enabled = !blocked && has_selection && !self.is_btn2_playing;
        let mut inst_changed = false;
        let inst_choices = crate::sheet::selectable_instruments();
        p.rect_filled(inst_rect, Rounding::same(8.0), t.surface);
        p.rect_stroke(
            inst_rect,
            Rounding::same(8.0),
            Stroke::new(1.0_f32, t.border_soft),
        );
        p.text(
            egui::pos2(inst_rect.left() + 10.0, inst_rect.top() + 4.0),
            Align2::LEFT_TOP,
            "试听音色",
            FontId::new(9.0, prop.clone()),
            t.muted,
        );
        let combo_rect = Rect::from_min_size(
            egui::pos2(inst_rect.left() + 7.0, inst_rect.top() + 15.5),
            egui::vec2(inst_w - 12.0, 22.0),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(combo_rect), |ui| {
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
                    .selected_text(&inst_selected_short)
                    .show_ui(ui, |ui| {
                        for (program_idx, raw_label) in &inst_choices {
                            let label = instrument_short_label(raw_label);
                            if ui
                                .selectable_label(self.instrument as usize == *program_idx, label)
                                .clicked()
                            {
                                self.instrument = *program_idx as u8;
                                self.settings.instrument = *program_idx as i32;
                                inst_changed = true;
                            }
                        }
                    });
            });
        });
        if inst_changed {
            let mut ini = IniFile::load(&self.ini_path);
            ini.set("update", "inst", &self.instrument.to_string());
            let _ = ini.save(&self.ini_path);
            self.resolve();
        }

        // Left 3-line info stack: sync eyebrow · folder, title, inline spec summary.
        let info_left = ov_rect.left() + 14.0;
        let title_max_w = (inst_rect.left() - info_left - 14.0).max(80.0);
        if let Some(e) = cur.as_ref() {
            let (sync_txt, sync_col) = if self.sheet_mode == SheetMode::Cipher || e.encrypted {
                ("加密只读", t.gold)
            } else if self.dirty {
                ("有未保存修改", t.warn)
            } else {
                ("已同步到本地文件", t.success)
            };
            let cy_eye = ov_rect.top() + 14.5;
            p.circle_filled(egui::pos2(info_left + 2.5, cy_eye), 2.5, sync_col);
            let cat = sheet_category(&e.rel_path);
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

            let tg = truncate_galley(
                &p,
                &e.title,
                FontId::new(19.0, prop.clone()),
                t.text,
                title_max_w,
            );
            p.galley(egui::pos2(info_left, ov_rect.top() + 34.5), tg, t.text);

            let fit_tail = if e.encrypted {
                "加密只读".to_string()
            } else if e.parse_ok {
                format!("适配 {}", e.fit_pct)
            } else {
                "解析失败".to_string()
            };
            let fit_col = if e.encrypted || !e.parse_ok {
                t.warn
            } else {
                t.body
            };
            paint_runs(
                &p,
                info_left,
                ov_rect.top() + 70.0,
                title_max_w,
                &[
                    (e.key.clone(), FontId::new(11.0, mono.clone()), t.body),
                    (
                        "  ·  ".to_string(),
                        FontId::new(11.0, prop.clone()),
                        t.muted,
                    ),
                    (
                        bpm_with_unit(&e.bpm),
                        FontId::new(11.0, mono.clone()),
                        t.body,
                    ),
                    (
                        "  ·  ".to_string(),
                        FontId::new(11.0, prop.clone()),
                        t.muted,
                    ),
                    (
                        format!("{} 音符", total_note_count(&e.notes)),
                        FontId::new(11.0, prop.clone()),
                        t.body,
                    ),
                    (
                        "  ·  ".to_string(),
                        FontId::new(11.0, prop.clone()),
                        t.muted,
                    ),
                    (fit_tail, FontId::new(11.0, prop.clone()), fit_col),
                ],
            );
            ui.interact(
                Rect::from_min_size(
                    egui::pos2(info_left, ov_rect.top() + 8.0),
                    egui::vec2(title_max_w, 70.0),
                ),
                egui::Id::new("ov_info_tip"),
                Sense::hover(),
            )
            .on_hover_text(format!(
                "文件：{}\n完整路径：{}",
                e.rel_path,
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
                FontId::new(19.0, prop.clone()),
                t.text,
            );
            p.text(
                egui::pos2(info_left, ov_rect.top() + 67.0),
                Align2::LEFT_CENTER,
                "从左侧乐谱库选择曲目，或点击「导入乐谱」导入 .txt / .dms / MIDI 文件",
                FontId::new(11.0, prop.clone()),
                t.muted,
            );
        }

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
            self.score_follow_view,
            &t,
        )
        .clicked()
        {
            self.score_follow_view = true;
            self.score_more_open = false;
        }
        if draw_stage_tab(
            ui,
            &p,
            "score_tab_raw",
            tab2_rect,
            "原谱文本",
            !self.score_follow_view,
            &t,
        )
        .clicked()
        {
            self.score_follow_view = false;
            self.score_more_open = false;
        }

        let mut publish_clicked = false;
        let mut edit_toggle = false;
        let mut save_clicked = false;
        let mut open_file_clicked = false;
        let mut midi_import_clicked = false;
        let mut export_dms_clicked = false;

        // Right header buttons match design: [编辑] [保存] [⋯] (MIDI moved into ⋯).
        let head_btn_y = ed_rect.top() + 7.5;
        let more_btn =
            Rect::from_min_size(egui::pos2(r_hdr - 27.0, head_btn_y), egui::vec2(27.0, 26.0));
        if has_selection && self.sheet_mode == SheetMode::Normal {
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
                if self.dirty {
                    t_primary(&t)
                } else {
                    t_secondary(&t)
                },
                !blocked && self.dirty,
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
                if self.editing { "完成" } else { "编辑" },
                None,
                if self.editing {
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
            if self.score_more_open {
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
        let dot_col = if self.score_more_open {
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
            self.score_more_open = !self.score_more_open;
        }

        // Content surface.
        let content_rect = Rect::from_min_max(
            egui::pos2(l_ed, ed_rect.top() + 50.0),
            egui::pos2(r_ed, ed_rect.bottom() - 10.0),
        );
        let cipher = self.sheet_mode == SheetMode::Cipher;
        let editable = !blocked && !cipher && self.editing && !self.score_follow_view;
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
                open_file_clicked = true;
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
                midi_import_clicked = true;
            }
        } else {
            // Parchment paper sheet in both themes.
            p.rect_filled(content_rect, Rounding::same(8.0), t.paper);
            p.rect_stroke(
                content_rect,
                Rounding::same(8.0),
                Stroke::new(1.0_f32, if self.editing { t.accent } else { t.paper_line }),
            );

            let show_editor = self.editing || !self.score_follow_view;
            if show_editor {
                let editor_inner = content_rect.shrink2(egui::vec2(14.0, 10.0));
                let editor_id =
                    egui::Id::new(("sheet_editor", self.current_rel.clone().unwrap_or_default()));
                ui.scope_builder(egui::UiBuilder::new().max_rect(editor_inner), |ui| {
                    ui.set_clip_rect(editor_inner);
                    ui.style_mut().visuals.selection.bg_fill = Color32::from_rgb(0xE8, 0xB8, 0xC8);
                    ui.style_mut().visuals.selection.stroke = Stroke::new(1.0_f32, t.paper_ink);
                    egui::ScrollArea::vertical()
                        .id_salt("sheet_editor_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let te = egui::TextEdit::multiline(&mut self.plain_content)
                                .id(editor_id)
                                .font(FontId::new(13.0, mono.clone()))
                                .text_color(t.paper_ink)
                                .hint_text(
                                    egui::RichText::new(
                                        "此谱面为空，点击「编辑」后可在此输入简谱…",
                                    )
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
                if !self.editing && self.score_follow_view {
                    // Raw text tab in read-only mode: show a subtle edit hint.
                    let hint = if cipher {
                        "加密谱面 · 只读"
                    } else if self.source_kind == sheet_io::SheetSourceKind::TextDms {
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
            } else {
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

                let playing_game = self.player.is_playing();
                let playing_preview = !playing_game && self.midi.is_playing();
                let pos_ms = if playing_game {
                    self.player.position_ms()
                } else if playing_preview {
                    self.midi.position_ms()
                } else {
                    self.practice.idle_cursor_ms.max(0)
                };
                let transport_live = playing_game || playing_preview;
                let range = self
                    .practice
                    .range_ms(self.parsed.duration_ms, &self.parsed.score);
                let options = self.settings.cues;
                let mut cues = if transport_live {
                    self.keys.configured_cues(
                        pos_ms,
                        range,
                        self.practice.loop_enabled,
                        self.practice.speed,
                        options,
                    )
                } else {
                    practice::KeyCues::default()
                };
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
                } else if self.settings.view.click_seek {
                    format!("{}模式 · 点击音符定位", self.follow_text_mode.label())
                } else {
                    self.follow_text_mode.label().to_owned()
                };
                if options.position == 2 {
                    cues.next_at = None;
                    cues.next.clear();
                }
                let button_w =
                    if self.follow_text_mode == crate::score_view::FollowTextMode::ScoreStyle {
                        let button = Rect::from_min_size(
                            egui::pos2(ruler_rect.right() - 90., ruler_rect.top() + 4.),
                            egui::vec2(80., 23.),
                        );
                        if draw_button(
                            ui,
                            egui::Id::new("jp_stack"),
                            button,
                            if self.stack_chords {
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
                            self.stack_chords = !self.stack_chords;
                            self.follow_last_mi = None;
                            let mut ini = IniFile::load(&self.ini_path);
                            ini.set(
                                "ui",
                                "stackChords",
                                if self.stack_chords { "1" } else { "0" },
                            );
                            if let Err(e) = ini.save(&self.ini_path) {
                                logging::write(&format!("无法保存和弦排版：{e}"), 1);
                            }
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

                if let Some(e) = cur.as_ref() {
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
                let mode = self.follow_text_mode;
                let width = grid_rect.width().floor() as u32;
                let slot = &mut self.previews[mode.index()];
                if slot.as_ref().map(|s| s.0) != Some(width) {
                    *slot = Some((
                        width,
                        Arc::new(crate::score_view::from_score(
                            &self.parsed.score,
                            mode,
                            width as f32,
                            usize::MAX,
                        )),
                    ));
                    self.follow_last_mi = None;
                    self.follow_grid = None;
                }
                let score_preview = Arc::clone(&slot.as_ref().unwrap().1);
                let measures = &score_preview.measures;
                let has_cursor =
                    transport_live || self.cursor_selected || self.practice.idle_cursor_ms > 0;
                let (cur_mi, hl_span_cur, cur_is_rest) = if has_cursor {
                    score_preview.follow_at(pos_ms)
                } else {
                    (usize::MAX, None, false)
                };
                let scroll_to_mi = if has_cursor
                    && (self.follow_last_mi != Some(cur_mi)
                        || (transport_live && !self.follow_was_live))
                {
                    Some(cur_mi)
                } else {
                    None
                };
                self.follow_last_mi = if cur_mi != usize::MAX {
                    Some(cur_mi)
                } else {
                    None
                };
                self.follow_was_live = transport_live;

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
                    let mode_now = self.follow_text_mode;
                    let is_staff_mode = mode_now == crate::score_view::FollowTextMode::Staff;
                    ui.scope_builder(egui::UiBuilder::new().max_rect(grid_rect), |ui| {
                        ui.set_clip_rect(grid_rect);
                        egui::ScrollArea::vertical()
                            .id_salt(("score_measure_grid", mode_now.index()))
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                let avail_w = ui.available_width();
                                let width = avail_w.floor();
                                let reflow = self.follow_grid.as_ref().map_or(true, |g| {
                                    g.width != width
                                        || g.mode != mode_now
                                        || g.stacked != self.stack_chords
                                });
                                if reflow {
                                    self.follow_grid = Some(follow_grid::FollowGrid::new(
                                        &score_preview,
                                        mode_now,
                                        width,
                                        self.stack_chords,
                                    ));
                                }
                                let grid = self.follow_grid.as_ref().unwrap();
                                let (grid_area, _) = ui.allocate_exact_size(
                                    egui::vec2(avail_w, grid.height),
                                    Sense::hover(),
                                );
                                let origin = grid_area.min.to_vec2();
                                let target = scroll_to_mi
                                    .or_else(|| (reflow && has_cursor).then_some(cur_mi));
                                if let Some(card) = target
                                    .filter(|_| self.settings.view.auto_scroll)
                                    .and_then(|mi| grid.cards.get(mi))
                                {
                                    ui.scroll_to_rect(
                                        card.rect.translate(origin).expand2(egui::vec2(0., 4.)),
                                        None,
                                    );
                                }
                                for mi in grid.visible(
                                    grid_rect.top() - origin.y,
                                    grid_rect.bottom() - origin.y,
                                ) {
                                    let m = &measures[mi];
                                    let card = &grid.cards[mi];
                                    let cr = card.rect.translate(origin);
                                    if !cr.intersects(grid_rect) {
                                        continue;
                                    }
                                    let is_cur = mi == cur_mi && cur_mi != usize::MAX;
                                    let live_cur = !is_staff_mode
                                        && is_cur
                                        && transport_live
                                        && hl_span_cur.is_some()
                                        && !cur_is_rest;
                                    let base_card_bg = lerp_color(
                                        t.paper,
                                        Color32::WHITE,
                                        if t.is_dark { 0.30 } else { 0.55 },
                                    );
                                    let card_bg = if live_cur {
                                        lerp_color(
                                            t.paper,
                                            t.accent,
                                            if t.is_dark { 0.18 } else { 0.10 },
                                        )
                                    } else {
                                        base_card_bg
                                    };
                                    let card_p =
                                        ui.painter().with_clip_rect(cr.intersect(grid_rect));
                                    card_p.rect_filled(cr, Rounding::same(6.0), card_bg);
                                    let (border_col, border_w) = if live_cur {
                                        (t.accent, 1.5_f32)
                                    } else if is_cur && !is_staff_mode {
                                        (t.gold, 1.3_f32)
                                    } else {
                                        (lerp_color(base_card_bg, t.paper_ink, 0.10), 1.0_f32)
                                    };
                                    // Inset stroke by half its width (+0.5px) so the
                                    // outer arc sits wholly inside cr and its clip
                                    // rect — clean rounded corners, no outer spikes.
                                    let b_inset = border_w * 0.5 + 0.5;
                                    card_p.rect_stroke(
                                        cr.shrink(b_inset),
                                        Rounding::same((6.0 - b_inset).max(1.0)),
                                        Stroke::new(border_w, border_col),
                                    );

                                    let num_col = if live_cur {
                                        t.accent
                                    } else if is_cur && !is_staff_mode {
                                        t.gold
                                    } else {
                                        t.paper_muted
                                    };
                                    card_p.text(
                                        egui::pos2(cr.left() + 10.0, cr.top() + 6.0),
                                        Align2::LEFT_TOP,
                                        format!(
                                            "{:02}",
                                            if mode_now == crate::score_view::FollowTextMode::KeyMap
                                            {
                                                mi + 1
                                            } else {
                                                m.bar_number
                                            }
                                        ),
                                        FontId::new(10.0, mono.clone()),
                                        num_col,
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
                                            crate::score_view::FollowTextMode::Staff => {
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
                                            crate::score_view::FollowTextMode::KeyMap => {
                                                draw_keymap_measure_card(
                                                    &card_p,
                                                    &mut targets,
                                                    &cues,
                                                    cr,
                                                    &card.strips,
                                                    pm,
                                                    card_hl,
                                                    transport_live,
                                                    is_cur && cur_is_rest,
                                                    base_card_bg,
                                                    &t,
                                                    mono.clone(),
                                                );
                                            }
                                            crate::score_view::FollowTextMode::ScoreStyle => {
                                                draw_jianpu_measure_card(
                                                    &card_p,
                                                    &mut targets,
                                                    cr,
                                                    pm,
                                                    card_hl,
                                                    transport_live,
                                                    cur_is_rest,
                                                    base_card_bg,
                                                    &t,
                                                    prop.clone(),
                                                    mono.clone(),
                                                    self.stack_chords,
                                                );
                                            }
                                        }
                                    }

                                    let tip = if is_staff_mode {
                                        score_preview
                                            .measures
                                            .get(mi)
                                            .map(|pm| {
                                                if pm.raw_source.is_empty() {
                                                    format!(
                                                        "五线谱（固定 8 拍/行） · {}",
                                                        pm.staff_key_label
                                                    )
                                                } else {
                                                    format!(
                                                        "原谱：{}\n五线谱 · {}（8 拍谱表系统）",
                                                        pm.raw_source, pm.staff_key_label
                                                    )
                                                }
                                            })
                                            .unwrap_or_else(|| m.text.clone())
                                    } else {
                                        score_preview
                                            .measures
                                            .get(mi)
                                            .map(|pm| {
                                                let label = match mode_now {
                                                    crate::score_view::FollowTextMode::KeyMap => {
                                                        "按键映射 · 自适应短句"
                                                    }
                                                    _ => "简谱 · 4 小节节段",
                                                };
                                                if pm.raw_source.is_empty()
                                                    || pm.raw_source == pm.text
                                                {
                                                    format!("{}\n{}", label, pm.text)
                                                } else {
                                                    format!(
                                                        "原谱：{}\n{}\n显示：{}",
                                                        pm.raw_source, label, pm.text
                                                    )
                                                }
                                            })
                                            .unwrap_or_else(|| m.text.clone())
                                    };
                                    let response = ui.interact(
                                        cr,
                                        ui.id().with(("measure_card", mode_now.index(), mi)),
                                        if blocked || !self.settings.view.click_seek {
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
                                        at.filter(|_| !blocked && self.settings.view.click_seek)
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
            }
        }

        if let Some(ms) = score_seek {
            self.seek_playback_to(ms);
            ctx.request_repaint();
        }
        if content_changed {
            self.dirty = true;
            self.resolve();
        }
        if edit_toggle {
            if self.editing {
                self.editing = false;
            } else if has_selection && self.sheet_mode == SheetMode::Normal {
                self.editing = true;
                self.score_follow_view = false;
            }
        }
        if save_clicked && self.save_current_sheet() {
            self.request_rescan(&ctx);
        }

        // ---- `⋯` sheet action popup menu ----------------------------------
        if self.score_more_open && !blocked {
            let menu_w = 212.0_f32;
            let menu_pos = egui::pos2(
                (more_btn.right() - menu_w).max(ed_rect.left() + 8.0),
                ed_rect.top() + 43.0,
            );
            let mut close_menu = false;
            let area_out = egui::Area::new(egui::Id::new("sheet_more_menu"))
                .order(egui::Order::Foreground)
                .fixed_pos(menu_pos)
                .show(&ctx, |ui| {
                    egui::Frame::none()
                        .fill(t.surface)
                        .stroke(Stroke::new(1.0_f32, t.border))
                        .rounding(9.0)
                        .inner_margin(egui::Margin::same(5.0))
                        .show(ui, |ui| {
                            ui.set_min_width(196.0);
                            ui.set_max_width(196.0);
                            let can_pub = has_selection && self.sheet_mode == SheetMode::Normal;
                            if stage_menu_item(ui, "导出加密 DMS…", Some(Icon::Lock), can_pub, &t)
                                .on_hover_text(if !has_selection {
                                    "请先选择乐谱"
                                } else if !can_pub {
                                    "当前乐谱已经加密"
                                } else {
                                    "生成 DoMiSo 二进制副本，保留原文件"
                                })
                                .clicked()
                                && can_pub
                            {
                                publish_clicked = true;
                                close_menu = true;
                            }
                            ui.add_space(2.0);
                            if stage_menu_item(
                                ui,
                                "导出未加密 DMS…",
                                Some(Icon::Export),
                                has_selection,
                                &t,
                            )
                            .on_hover_text("生成可编辑的 UTF-8 文本副本，保留原文件")
                            .clicked()
                                && has_selection
                            {
                                export_dms_clicked = true;
                                close_menu = true;
                            }
                            ui.add_space(2.0);
                            if stage_menu_item(ui, "导入 MIDI 谱面…", Some(Icon::Import), true, &t)
                                .clicked()
                            {
                                midi_import_clicked = true;
                                close_menu = true;
                            }
                            ui.add_space(2.0);
                            if stage_menu_item(ui, "导入其他乐谱…", Some(Icon::Folder), true, &t)
                                .clicked()
                            {
                                open_file_clicked = true;
                                close_menu = true;
                            }
                            ui.separator();
                            if stage_menu_item(ui, "打开乐谱目录", Some(Icon::Folder), true, &t)
                                .clicked()
                            {
                                let root = self.library.root.clone();
                                let _ = std::fs::create_dir_all(&root);
                                let _ = std::process::Command::new("explorer").arg(&root).spawn();
                                close_menu = true;
                            }
                        });
                });
            if close_menu || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.score_more_open = false;
            } else if ctx.input(|i| i.pointer.any_pressed()) {
                // Close when clicking outside the popup and its toggle button.
                let menu_rect = area_out.response.rect;
                let inside = ctx.input(|i| {
                    i.pointer
                        .interact_pos()
                        .map(|pos| {
                            menu_rect.expand(6.0).contains(pos)
                                || more_btn.expand(4.0).contains(pos)
                        })
                        .unwrap_or(true)
                });
                if !inside {
                    self.score_more_open = false;
                }
            }
        } else {
            self.score_more_open = false;
        }

        // ---- Practice transport + collapsible 36-key drawer ----------------
        self.ui_stage_practice(ui, prac_rect, blocked, has_selection, &t);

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

        let (state_txt, state_col) = if self.player.is_playing() {
            if self.player.is_paused() {
                ("已暂停", t.warn)
            } else {
                ("演奏中", t.accent)
            }
        } else if self.midi.is_playing() {
            if self.midi.is_paused() {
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
        let song_title = cur.as_ref().map(|e| e.title.as_str()).unwrap_or("");
        let left_txt = if self.player.is_playing() {
            if self.player.is_paused() {
                "演奏已暂停 · 按 F10 继续".to_string()
            } else if !song_title.is_empty() {
                format!("正在演奏《{song_title}》 · 实时谱面跟随中")
            } else {
                "正在自动演奏".to_string()
            }
        } else if self.midi.is_playing() {
            if self.midi.is_paused() {
                "试听已暂停 · 按 F10 继续".to_string()
            } else if !song_title.is_empty() {
                format!("正在试听《{song_title}》 · 高亮随播放联动")
            } else {
                "正在试听乐谱".to_string()
            }
        } else if !has_selection {
            "已就绪 · 请选择乐谱或导入乐谱".to_string()
        } else {
            "已就绪 · 乐谱目录同步正常".to_string()
        };
        let status_max_w = (keys_left - 16.0 - left_x).max(60.0);
        let lg = truncate_galley(
            &p,
            &left_txt,
            FontId::new(10.5, prop.clone()),
            t.muted,
            status_max_w,
        );
        p.galley(egui::pos2(left_x, bcy - lg.size().y / 2.0), lg, t.muted);
        let status_tip = if self.status_text.is_empty() {
            left_txt.clone()
        } else {
            format!("{}\n{}", left_txt, self.status_text)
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

        // ---- deferred actions ---------------------------------------------
        if pin_toggle {
            self.always_on_top = !self.always_on_top;
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(if self.always_on_top {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            }));
        }
        if open_file_clicked {
            self.btn_file_clicked(&ctx);
        }
        if midi_import_clicked {
            self.btn_midi_import_clicked();
        }
        if export_dms_clicked {
            self.open_dms_export(dms_export::Format::Editable);
        } else if publish_clicked {
            self.open_dms_export(dms_export::Format::Encrypted);
        } else if play_clicked {
            if self.player.is_playing() {
                self.do_play_stop();
            } else {
                self.btn_play_clicked();
            }
        } else if listen_clicked {
            self.btn_listen_clicked();
        }
        if settings_clicked {
            self.open_setup();
        }
        if win_min {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        if win_close {
            match close_action(self.tray.is_some(), self.settings.close_to_tray) {
                CloseAction::HideToTray => self.hide_to_tray(&ctx),
                CloseAction::Exit => {
                    self.quitting = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }

    /// Unified picker for `.txt` / `.dms` sheets and `.mid` / `.midi` files.
    fn import_any_file(&mut self, ctx: &egui::Context) {
        if let Some(paths) = rfd::FileDialog::new()
            .set_title("选择要导入的乐谱或 MIDI 文件")
            .add_filter(
                "所有支持的格式 (*.txt; *.dms; *.mid; *.midi)",
                &["txt", "dms", "mid", "midi"],
            )
            .add_filter("乐谱 (*.txt; *.dms)", &["txt", "dms"])
            .add_filter("MIDI (*.mid; *.midi)", &["mid", "midi"])
            .pick_files()
        {
            let mut sheets = Vec::new();
            let mut first_midi: Option<PathBuf> = None;
            for p in paths {
                if is_midi_path(&p) {
                    if first_midi.is_none() {
                        first_midi = Some(p);
                    }
                } else {
                    sheets.push(p);
                }
            }
            if !sheets.is_empty() {
                self.import_paths(&sheets, ctx);
            }
            if let Some(mp) = first_midi {
                self.open_midi_import_dialog(Some(mp));
            }
        }
    }

    /// Compact practice transport row + optional 36-key drawer. Mirrors the
    /// behaviour of `practice_ui::ui_practice_dock` (same egui widget ids and
    /// sync calls) at a smaller height, so practice features are all kept.
    fn ui_stage_practice(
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
        let prop = FontFamily::Proportional;
        let mono = FontFamily::Monospace;
        let l = card.left() + 14.0;
        let rr = card.right() - 14.0;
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

        // Detail page keeps only a pure-icon return-to-start button on the right
        // of the transport row (36-key preview toggle lives in Settings only).
        let reset_rect =
            Rect::from_min_size(egui::pos2(rr - 32.0, row_a_y), egui::vec2(32.0, 26.0));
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

        let (sec_s, sec_e) = self.practice.range_ms(total_ms.max(1), &self.parsed.score);
        let seek_hi = (sec_e - 1).max(sec_s);
        let any_playing = self.player.is_playing() || self.midi.is_playing();
        let any_paused = (self.player.is_playing() && self.player.is_paused())
            || (self.midi.is_playing() && self.midi.is_paused());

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
            self.do_pause_toggle();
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
        if self.practice.section_enabled && total_ms > 0 {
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
        if fill_right > bar_rect.left() {
            p.rect_filled(
                Rect::from_min_max(
                    bar_rect.left_top(),
                    egui::pos2(fill_right, bar_rect.bottom()),
                ),
                Rounding::same(2.0),
                t.accent,
            );
        }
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
                if self.practice.section_enabled {
                    target = target.clamp(sec_s, sec_e.saturating_sub(1).max(sec_s));
                }
                self.seek_playback_to(target);
            }
        }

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
            },
        );
        if speed_changed {
            self.sync_practice_options();
        }

        let loop_rect = Rect::from_min_size(egui::pos2(l + 104.0, row_b_y), egui::vec2(66.0, 25.0));
        if draw_button(
            ui,
            egui::Id::new("practice_loop"),
            loop_rect,
            "循环",
            Some(Icon::Loop),
            if self.practice.loop_enabled {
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
            self.practice.loop_enabled = !self.practice.loop_enabled;
            self.sync_practice_options();
        }

        let sec_btn_rect =
            Rect::from_min_size(egui::pos2(l + 178.0, row_b_y), egui::vec2(88.0, 25.0));
        if draw_button(
            ui,
            egui::Id::new("practice_section_toggle"),
            sec_btn_rect,
            "段落练习",
            Some(Icon::Section),
            if self.practice.section_enabled {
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
                egui::UiBuilder::new()
                    .max_rect(r.shrink2(egui::vec2(4.0, 0.0)))
                    .layout(egui::Layout::centered_and_justified(
                        egui::Direction::LeftToRight,
                    )),
                |ui| {
                    ui.style_mut().visuals.override_text_color = Some(t.text);
                    ui.style_mut().visuals.extreme_bg_color = Color32::TRANSPARENT;
                    ui.add_enabled_ui(enabled, |ui| {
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
                self.sync_practice_options();
            }
        }

        let note_label_x = l + 428.0;
        let avail = (rr - note_label_x).max(0.0);
        if avail > 40.0 {
            let transport_live = playing_game || playing_preview;
            let active = if transport_live {
                self.keys.active(pos_ms)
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

        // ---- Optional 36-key drawer ----------------------------------------
        if self.show_key_preview {
            let kb_rect = Rect::from_min_max(
                egui::pos2(l, card.top() + 82.0),
                egui::pos2(rr, card.bottom() - 10.0),
            );
            let cues = if has_selection && (playing_game || playing_preview) {
                let mut options = self.settings.cues;
                options.predict &= options.position != 1;
                self.keys.configured_cues(
                    pos_ms,
                    (sec_s, sec_e),
                    self.practice.loop_enabled,
                    self.practice.speed,
                    options,
                )
            } else {
                practice::KeyCues::default()
            };
            let mut clicked_pitch: Option<u8> = None;
            let now = std::time::Instant::now();
            let mut flash_key: Option<char> = None;
            if let Some((midi_f, t0)) = self.key_click_flash {
                if now.duration_since(t0).as_millis() < 180 {
                    flash_key = crate::sheet::idv_key(midi_f as i32);
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(30));
                } else {
                    self.key_click_flash = None;
                }
            }

            let key_colors =
                |key: char, base: Color32| piano_colors(&t, &cues, key, flash_key, base);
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
                    self.key_click_flash = Some((midi, now));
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
                    self.key_click_flash = Some((midi, now));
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
                if self.midi_device {
                    self.midi
                        .play_chime(midi_note, self.instrument.clamp(0, 127));
                }
            }
        }
    }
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

fn stage_menu_item(
    ui: &mut egui::Ui,
    label: &str,
    icon: Option<Icon>,
    enabled: bool,
    t: &Palette,
) -> egui::Response {
    let w = ui.available_width().min(200.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 32.0), Sense::hover());
    let resp = ui
        .interact(
            rect,
            ui.id().with(("stage_menu_item", label)),
            if enabled {
                Sense::click()
            } else {
                Sense::hover()
            },
        )
        .on_hover_cursor(if enabled {
            egui::CursorIcon::PointingHand
        } else {
            egui::CursorIcon::NotAllowed
        });
    if enabled && resp.hovered() {
        ui.painter()
            .rect_filled(rect, Rounding::same(7.0), t.accent_soft);
    }
    let fg = if !enabled {
        t.disabled_fg
    } else if resp.hovered() {
        t.text
    } else {
        t.body
    };
    let mut tx = rect.left() + 10.0;
    if let Some(ic) = icon {
        paint_icon_scaled(
            ui.painter(),
            ic,
            egui::pos2(tx + 6.0, rect.center().y),
            0.76,
            fg,
        );
        tx += 19.0;
    }
    ui.painter().text(
        egui::pos2(tx, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::new(12.0, FontFamily::Proportional),
        fg,
    );
    resp
}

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

#[cfg(test)]
mod stage_tests {
    use super::*;
    use crate::sheet::PlayNote;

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

    fn note(delay: i64, ch: char) -> PlayNote {
        PlayNote {
            delay,
            time: 100,
            note: Some(ch),
        }
    }

    #[test]
    fn library_context_menu_targets_the_clicked_row_and_gates_recycle() {
        use egui::{Event, PointerButton};
        let ctx = egui::Context::default();
        setup_fonts(&ctx);
        setup_style(&ctx, UiTheme::WarmPaper);
        let t = palette(UiTheme::WarmPaper);
        let frame = |events: Vec<Event>| {
            let mut action = None;
            let mut opened = None;
            let out = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        for row in 0..2 {
                            let area = Rect::from_min_size(
                                egui::pos2(20., 20. + row as f32 * 60.),
                                egui::vec2(240., 54.),
                            );
                            let resp =
                                ui.interact(area, egui::Id::new(("sheet", row)), Sense::click());
                            resp.context_menu(|ui| {
                                opened = Some(row);
                                if let Some(kind) = library_menu(ui, false, false, true, &t) {
                                    action = Some((row, kind));
                                }
                            });
                        }
                    });
                },
            );
            (opened, action, out.shapes)
        };
        let click = |pos, button, pressed| {
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers: Default::default(),
                },
            ]
        };
        let _ = frame(vec![]);
        let row = egui::pos2(60., 95.);
        let _ = frame(click(row, PointerButton::Secondary, true));
        let (opened, action, _) = frame(click(row, PointerButton::Secondary, false));
        assert_eq!(opened, Some(1));
        assert!(action.is_none());
        let (_, _, shapes) = frame(vec![]);
        let delete = shapes
            .into_iter()
            .find_map(|s| match s.shape {
                egui::Shape::Text(text) if text.galley.text() == "删除乐谱…" => {
                    Some(text.pos + egui::vec2(6., 5.))
                }
                _ => None,
            })
            .unwrap();
        let _ = frame(click(delete, PointerButton::Primary, true));
        let (_, action, _) = frame(click(delete, PointerButton::Primary, false));
        assert!(matches!(action, Some((1, SheetAction::Recycle))));
    }

    #[test]
    fn dense_key_cards_keep_all_caps_visible_and_highlight_overflow_as_one_chord() {
        use crate::score_view::{from_score, FollowTextMode::KeyMap};
        let ctx = egui::Context::default();
        setup_fonts(&ctx);
        let chord = ["-", "", "+"]
            .map(|octave| {
                "1 1# 2 2# 3 4 4# 5 5# 6 6# 7"
                    .split_whitespace()
                    .map(|n| format!("{octave}{n}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .join(" ");
        let p = parse_sheet(
            &format!(
                "( {chord} ) | {} | 1/ 2/ 3/ 4/ | {{ 1 2 3 }} -------1 | ( {chord} )",
                "( -1 -3 1 2 3 4 5 +1 )// ".repeat(6)
            ),
            0,
        );
        for width in [176., 380., 560., 699., 700., 840., 1150.] {
            let v = from_score(&p.score, KeyMap, width, usize::MAX);
            let grid = follow_grid::FollowGrid::new(&v, KeyMap, width - 10., false);
            let (last, span, _) = v.follow_at(p.duration_ms - 1);
            assert_eq!(last + 1, grid.cards.len());
            assert!(span.is_some());
            assert!(grid.visible(grid.height - 64., grid.height).contains(&last));
            if width < 1000. {
                assert!(grid.cards[0].strips.len() > 1);
                assert!(grid.cards[0].rect.height() > 64.);
            }
            for (i, card) in grid.cards.iter().enumerate() {
                let m = &v.measures[i];
                assert!(card.rect.right() <= width - 9.99);
                assert!(grid
                    .visible(card.rect.top(), card.rect.bottom())
                    .contains(&i));
                let indices = card.strips.iter().flat_map(|s| s.start..=s.end);
                assert!(indices.eq(0..m.text.split_whitespace().count()));
                let first = &m.groups[0];
                let hl = Some((first.tok_start, first.tok_end));
                let r = Rect::from_min_size(egui::pos2(50., 50.), card.rect.size());
                for theme in [UiTheme::ManorDark, UiTheme::WarmPaper] {
                    let t = palette(theme);
                    let mut targets = ScoreTargets::default();
                    let out = ctx.run(egui::RawInput::default(), |ctx| {
                        draw_keymap_measure_card(
                            &ctx.debug_painter(),
                            &mut targets,
                            &practice::KeyCues::default(),
                            r,
                            &card.strips,
                            m,
                            hl,
                            true,
                            first.is_rest,
                            t.paper,
                            &t,
                            FontFamily::Monospace,
                        );
                    });
                    let mut lit = 0;
                    for shape in out.shapes {
                        let bounds = shape.shape.visual_bounding_rect();
                        assert!(
                            r.contains_rect(bounds),
                            "width={width} {bounds:?} outside {r:?}, {}",
                            m.text
                        );
                        if matches!(shape.shape, egui::Shape::Rect(ref rect) if rect.fill == t.accent)
                        {
                            lit += 1;
                        }
                    }
                    if i == 0 || i == last {
                        assert_eq!(lit, 36);
                        assert_eq!(targets.0.len(), card.strips.len());
                        for (bounds, _) in &targets.0 {
                            assert_eq!(targets.at(bounds.center()), Some(first.start_ms as i64));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn all_score_modes_seek_at_actual_drawn_positions_and_preview_only_attacks() {
        use crate::score_view::{from_score, FollowTextMode::*};
        let ctx = egui::Context::default();
        setup_fonts(&ctx);
        let p = parse_sheet(
            "bpm=120\n1 ( & 1 3 ) ( & 1 5 ) -------1\nbpm=60\n{ 1 2 3 } ( 1 3 5 )",
            0,
        );
        let cues = practice::KeyIndex::new(&p.notes).cues(500, (0, p.duration_ms), false);
        let t = palette(UiTheme::ManorDark);
        assert_eq!(cues.next_at, Some(1000));
        assert_eq!(cues.next, ['B']);
        for (mode, stack) in [
            (Staff, false),
            (KeyMap, false),
            (ScoreStyle, false),
            (ScoreStyle, true),
        ] {
            for width in [380., 840.] {
                let v = from_score(&p.score, mode, width, usize::MAX);
                let grid = follow_grid::FollowGrid::new(&v, mode, width, stack);
                let mut found = Vec::new();
                let mut cue_colors = [0; 3];
                for (i, m) in v.measures.iter().enumerate() {
                    let card = &grid.cards[i];
                    let rect = card.rect.translate(egui::vec2(10., 30.));
                    let mut hits = ScoreTargets::default();
                    let output = ctx.run(egui::RawInput::default(), |ctx| {
                        let paint = ctx.debug_painter();
                        let hl = v.active_on(i, 500);
                        match mode {
                            Staff => draw_staff_measure_card(
                                &paint,
                                &mut hits,
                                rect,
                                m,
                                hl,
                                t.paper,
                                &t,
                                FontFamily::Proportional,
                            ),
                            KeyMap => draw_keymap_measure_card(
                                &paint,
                                &mut hits,
                                &cues,
                                rect,
                                &card.strips,
                                m,
                                hl,
                                true,
                                false,
                                t.paper,
                                &t,
                                FontFamily::Monospace,
                            ),
                            ScoreStyle => draw_jianpu_measure_card(
                                &paint,
                                &mut hits,
                                rect,
                                m,
                                hl,
                                true,
                                false,
                                t.paper,
                                &t,
                                FontFamily::Proportional,
                                FontFamily::Monospace,
                                stack,
                            ),
                        }
                    });
                    assert_eq!(hits.0.len(), m.groups.len());
                    for (r, at) in &hits.0 {
                        assert_eq!(hits.at(r.center()), Some(*at));
                        found.push(*at);
                    }
                    if mode == KeyMap {
                        for shape in output.shapes {
                            if let egui::Shape::Rect(r) = shape.shape {
                                for (j, col) in [
                                    t.accent,
                                    lerp_color(Color32::WHITE, t.accent, 0.32),
                                    lerp_color(Color32::WHITE, t.gold, 0.28),
                                ]
                                .iter()
                                .enumerate()
                                {
                                    cue_colors[j] += usize::from(r.fill == *col);
                                }
                            }
                        }
                    }
                }
                assert_eq!(found, [0, 500, 1000, 1500, 2000, 2333, 2667, 3000]);
                if mode == KeyMap {
                    assert_eq!(cue_colors, [1, 1, 1]);
                }
            }
        }
    }

    #[test]
    fn staff_cursor_only_recolors_existing_shapes() {
        use crate::score_view::{from_score, FollowTextMode::Staff};
        let ctx = egui::Context::default();
        setup_fonts(&ctx);
        let p = parse_sheet("( -1 1 3 )/ -------1/ 5- 6---", 0);
        let v = from_score(&p.score, Staff, 720., usize::MAX);
        let m = &v.measures[0];
        let r = Rect::from_min_size(egui::pos2(20., 20.), egui::vec2(720., 112.));
        for theme in [UiTheme::ManorDark, UiTheme::WarmPaper] {
            let t = palette(theme);
            let draw = |hl| {
                ctx.run(egui::RawInput::default(), |ctx| {
                    draw_staff_measure_card(
                        &ctx.debug_painter(),
                        &mut ScoreTargets::default(),
                        r,
                        m,
                        hl,
                        t.paper,
                        &t,
                        FontFamily::Proportional,
                    );
                })
                .shapes
            };
            let idle = draw(None);
            for (i, event) in m.staff_events.iter().enumerate() {
                let live = draw(Some((i, i)));
                assert_eq!(live.len(), idle.len());
                assert!(
                    live.iter()
                        .zip(&idle)
                        .all(|(a, b)| a.shape.visual_bounding_rect()
                            == b.shape.visual_bounding_rect())
                );
                if event.is_rest {
                    assert!(live
                        .iter()
                        .any(|s| matches!(&s.shape,egui::Shape::Circle(c) if c.fill == t.gold)));
                } else {
                    let accent = egui::epaint::PathStroke::new(1_f32, t.accent).color;
                    assert!(live.iter().any(|s| {
                        matches!(&s.shape, egui::Shape::Path(p) if p.closed && p.stroke.color == accent)
                    }));
                }
            }
        }
    }

    #[test]
    fn engraved_bounds_dark_light_narrow_and_wide() {
        use crate::score_view::{from_score, FollowTextMode::*};
        let ctx = egui::Context::default();
        setup_fonts(&ctx);
        let p=parse_sheet("meter=4/4\n1=C\n( -1 1 3 +7 )/ ( & -1 4 6 )// -------1/ 1# 1 1. | { 3 4 5 } 1/// 2//// 3// 4// 5/ 6/ 7/",0);
        for theme in [UiTheme::ManorDark, UiTheme::WarmPaper] {
            let t = palette(theme);
            for width in [380., 840.] {
                for (mode, stack) in [(Staff, false), (ScoreStyle, false), (ScoreStyle, true)] {
                    let v = from_score(&p.score, mode, width, usize::MAX);
                    let h = if mode == Staff {
                        112.
                    } else if stack {
                        62. + 30. * (v.stack_size - 1) as f32
                    } else {
                        62.
                    };
                    let r = Rect::from_min_size(egui::pos2(50., 50.), egui::vec2(width, h));
                    for m in &v.measures {
                        let out = ctx.run(egui::RawInput::default(), |ctx| {
                            let paint = ctx.debug_painter();
                            let hl = Some((m.groups[0].tok_start, m.groups[0].tok_end));
                            if mode == Staff {
                                draw_staff_measure_card(
                                    &paint,
                                    &mut ScoreTargets::default(),
                                    r,
                                    m,
                                    hl,
                                    t.paper,
                                    &t,
                                    FontFamily::Proportional,
                                );
                            } else {
                                draw_jianpu_measure_card(
                                    &paint,
                                    &mut ScoreTargets::default(),
                                    r,
                                    m,
                                    hl,
                                    true,
                                    false,
                                    t.paper,
                                    &t,
                                    FontFamily::Proportional,
                                    FontFamily::Monospace,
                                    stack,
                                );
                            }
                        });
                        assert!(!out.shapes.is_empty());
                        for shape in out.shapes {
                            let bounds = shape.shape.visual_bounding_rect();
                            assert!(
                                r.expand(1.).contains_rect(bounds),
                                "{mode:?}, stack={stack}, {:?} outside {r:?} for {}",
                                bounds,
                                m.text
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn builtin_scores_keep_low_notes_rests_and_short_chords_visible() {
        use crate::score_view::{from_score, FollowTextMode::*};
        let mut count = (0, 0, 0);
        for (_, _, dms) in BUILTIN_SHEETS {
            let p = parse_sheet(&sheet_io::playable_body(dms), 0);
            for width in [420., 960.] {
                let st = from_score(&p.score, Staff, width, usize::MAX);
                let jp = from_score(&p.score, ScoreStyle, width, usize::MAX);
                let mut groups = jp
                    .measures
                    .iter()
                    .flat_map(|m| m.groups.iter().map(move |g| (m, g)));
                for m in &st.measures {
                    let (step, bottom) = staff_geometry(&m.staff_events, 112.);
                    for e in &m.staff_events {
                        let (j, g) = groups.next().unwrap();
                        assert_eq!(e.is_rest, g.is_rest);
                        if e.is_rest {
                            assert!(e.heads.is_empty());
                            count.0 += 1;
                        }
                        for h in &e.heads {
                            let y = staff_step_y(bottom, step, h.step);
                            assert!((6.0..=106.).contains(&y));
                            if h.step <= -8 {
                                count.1 += 1;
                            }
                        }
                        if e.heads.len() > 1 && e.dur_beats < 0.99999 {
                            assert!(j.jp_under[g.tok_start] > 0, "{}", j.text);
                            count.2 += 1;
                        }
                    }
                }
                assert!(groups.next().is_none());
            }
        }
        assert!(
            count.0 >= 28 && count.1 >= 338 && count.2 >= 1906,
            "{count:?}"
        );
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
        assert_eq!(sheet_category("根目录曲目.txt"), "游戏音乐");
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

    #[test]
    fn pack_unit_indices_never_splits_or_drops_units() {
        // 5 units of 20px, gap 10px: row capacity 85px fits 3 units (20+10+20+10+20 = 80).
        let widths = [20.0, 20.0, 20.0, 20.0, 20.0];
        let rows = pack_unit_indices(&widths, 85.0, 10.0);
        assert_eq!(rows, vec![vec![0, 1, 2], vec![3, 4]]);
        // Wide atomic chord unit wider than max_w sits alone on its row and is never dropped.
        let wide = pack_unit_indices(&[40.0, 140.0, 30.0], 100.0, 10.0);
        assert_eq!(wide, vec![vec![0], vec![1], vec![2]]);
        assert!(pack_unit_indices(&[], 100.0, 10.0).is_empty());
        // Narrow KeyMap card wraps chord/multiplet units as whole blocks.
        let wrapped = pack_unit_indices(&[80.0, 50.0, 45.0], 130.0, 8.0);
        assert_eq!(wrapped, vec![vec![0], vec![1, 2]]);
    }
}

// ---------------------------------------------------------------------------
// Five-line staff (五线谱) vector engraving for the follow score grid
// ---------------------------------------------------------------------------

fn staff_step_y(bottom_line: f32, line_sp: f32, step: i32) -> f32 {
    bottom_line - (step as f32) * (line_sp * 0.5)
}

fn staff_polyline(p: &egui::Painter, pts: Vec<egui::Pos2>, w: f32, col: egui::Color32) {
    if pts.len() < 2 {
        return;
    }
    p.add(egui::Shape::line(
        pts,
        egui::epaint::PathStroke::new(w, col).middle(),
    ));
}

fn staff_catmull_rom(pts: &[(f32, f32)], origin: egui::Pos2, samples: usize) -> Vec<egui::Pos2> {
    if pts.len() < 2 {
        return Vec::new();
    }
    let p = |i: isize| -> (f32, f32) {
        let idx = i.clamp(0, pts.len() as isize - 1) as usize;
        (origin.x + pts[idx].0, origin.y + pts[idx].1)
    };
    let mut out = Vec::new();
    for i in 0..pts.len() - 1 {
        let (x0, y0) = p(i as isize - 1);
        let (x1, y1) = p(i as isize);
        let (x2, y2) = p(i as isize + 1);
        let (x3, y3) = p(i as isize + 2);
        for s in 0..samples {
            let t = s as f32 / samples as f32;
            let t2 = t * t;
            let t3 = t2 * t;
            let x = 0.5
                * ((2.0 * x1)
                    + (-x0 + x2) * t
                    + (2.0 * x0 - 5.0 * x1 + 4.0 * x2 - x3) * t2
                    + (-x0 + 3.0 * x1 - 3.0 * x2 + x3) * t3);
            let y = 0.5
                * ((2.0 * y1)
                    + (-y0 + y2) * t
                    + (2.0 * y0 - 5.0 * y1 + 4.0 * y2 - y3) * t2
                    + (-y0 + 3.0 * y1 - 3.0 * y2 + y3) * t3);
            out.push(egui::pos2(x, y));
        }
    }
    let (lx, ly) = pts[pts.len() - 1];
    out.push(egui::pos2(origin.x + lx, origin.y + ly));
    out
}

fn draw_treble_clef(p: &egui::Painter, cx: f32, gy: f32, col: egui::Color32) {
    // Spine descending from the top loop into the bottom tail hook.
    let spine = staff_catmull_rom(
        &[
            (1.0, -39.0),
            (2.2, -22.0),
            (1.8, -4.0),
            (1.0, 10.0),
            (3.5, 17.5),
            (7.5, 16.0),
            (5.0, 11.0),
        ],
        egui::pos2(cx, gy),
        10,
    );
    staff_polyline(p, spine, 2.0, col);
    // Upper hook + wide belly enclosing the G line + inner spiral.
    let loop_pts = staff_catmull_rom(
        &[
            (-3.5, -40.0),
            (0.5, -45.5),
            (5.5, -43.0),
            (6.5, -35.0),
            (2.5, -25.0),
            (-3.5, -17.0),
            (-9.5, -10.0),
            (-11.0, -1.0),
            (-7.5, 7.0),
            (0.0, 9.5),
            (7.5, 7.0),
            (9.5, 0.5),
            (5.5, -4.5),
            (-1.5, -3.5),
            (-4.0, 1.5),
            (0.0, 3.0),
        ],
        egui::pos2(cx, gy),
        8,
    );
    staff_polyline(p, loop_pts, 2.1, col);
}

fn draw_sharp_glyph(p: &egui::Painter, x: f32, y: f32, col: egui::Color32) {
    staff_polyline(
        p,
        vec![egui::pos2(x - 2.0, y - 6.0), egui::pos2(x - 3.0, y + 6.0)],
        1.2,
        col,
    );
    staff_polyline(
        p,
        vec![egui::pos2(x + 2.2, y - 6.0), egui::pos2(x + 1.2, y + 6.0)],
        1.2,
        col,
    );
    staff_polyline(
        p,
        vec![egui::pos2(x - 4.5, y - 1.8), egui::pos2(x + 4.5, y - 3.0)],
        1.9,
        col,
    );
    staff_polyline(
        p,
        vec![egui::pos2(x - 4.5, y + 2.6), egui::pos2(x + 4.5, y + 1.4)],
        1.9,
        col,
    );
}

fn draw_flat_glyph(p: &egui::Painter, x: f32, y: f32, col: egui::Color32) {
    staff_polyline(
        p,
        vec![egui::pos2(x - 1.5, y - 7.5), egui::pos2(x - 1.5, y + 5.0)],
        1.3,
        col,
    );
    let belly = staff_catmull_rom(
        &[(-1.5, -1.5), (2.8, 0.2), (2.8, 3.6), (-1.5, 5.0)],
        egui::pos2(x, y),
        6,
    );
    staff_polyline(p, belly, 1.4, col);
}

fn draw_natural_glyph(p: &egui::Painter, x: f32, y: f32, col: egui::Color32) {
    staff_polyline(
        p,
        vec![egui::pos2(x - 2.4, y - 6.0), egui::pos2(x - 2.4, y + 4.0)],
        1.3,
        col,
    );
    staff_polyline(
        p,
        vec![egui::pos2(x + 2.4, y - 4.0), egui::pos2(x + 2.4, y + 6.0)],
        1.3,
        col,
    );
    staff_polyline(
        p,
        vec![egui::pos2(x - 2.4, y - 2.2), egui::pos2(x + 2.4, y - 3.4)],
        1.7,
        col,
    );
    staff_polyline(
        p,
        vec![egui::pos2(x - 2.4, y + 2.8), egui::pos2(x + 2.4, y + 1.6)],
        1.7,
        col,
    );
}

fn draw_staff_accidental(p: &egui::Painter, acc: i32, x: f32, y: f32, col: egui::Color32) {
    match acc {
        1 => draw_sharp_glyph(p, x, y, col),
        -1 => draw_flat_glyph(p, x, y, col),
        2 => draw_natural_glyph(p, x, y, col),
        3 => {
            for d in [-1., 1.] {
                p.line_segment(
                    [
                        egui::pos2(x - 3., y - 3. * d),
                        egui::pos2(x + 3., y + 3. * d),
                    ],
                    egui::Stroke::new(2_f32, col),
                );
            }
        }
        -3 => {
            draw_flat_glyph(p, x - 5., y, col);
            draw_flat_glyph(p, x, y, col);
        }
        _ => {}
    }
}

fn draw_notehead(
    p: &egui::Painter,
    center: egui::Pos2,
    hollow: bool,
    fill_bg: egui::Color32,
    col: egui::Color32,
) {
    let mut pts = Vec::with_capacity(20);
    let rot = -0.22_f32;
    let (cr, sr) = (rot.cos(), rot.sin());
    for i in 0..20 {
        let a = (i as f32 / 20.0) * std::f32::consts::TAU;
        let (ux, uy) = (5.1 * a.cos(), 3.6 * a.sin());
        pts.push(egui::pos2(
            center.x + ux * cr - uy * sr,
            center.y + ux * sr + uy * cr,
        ));
    }
    let stroke =
        egui::epaint::PathStroke::new(if hollow { 1.5_f32 } else { 0.5_f32 }, col).middle();
    let fill = if hollow { fill_bg } else { col };
    p.add(egui::Shape::Path(egui::epaint::PathShape {
        points: pts,
        closed: true,
        fill,
        stroke,
    }));
}

fn draw_staff_rest(
    p: &egui::Painter,
    ex: f32,
    mid_y: f32,
    top_line: f32,
    line_sp: f32,
    rhythm: crate::score_view::Rhythm,
    col: egui::Color32,
) {
    let dur_beats = rhythm.base;
    if rhythm.flags > 0 {
        let n = rhythm.flags;
        let y = mid_y - 5. - (n as f32 - 1.) * 3.;
        let x = ex + 4.;
        p.line_segment(
            [
                egui::pos2(x, y),
                egui::pos2(x - 5., y + 13. + (n - 1) as f32 * 5.),
            ],
            egui::Stroke::new(1.5_f32, col),
        );
        for k in 0..n {
            let yy = y + k as f32 * 5.;
            let xx = x - k as f32 * 0.8;
            p.circle_filled(egui::pos2(xx - 6., yy), 2., col);
            staff_polyline(
                p,
                vec![
                    egui::pos2(xx - 6., yy + 1.),
                    egui::pos2(xx - 3., yy + 2.),
                    egui::pos2(xx, yy),
                ],
                1.35,
                col,
            );
        }
    } else if dur_beats >= 3.5 {
        // Whole-bar rest hangs below the fourth line from bottom.
        let y = top_line + line_sp;
        p.rect_filled(
            egui::Rect::from_min_max(egui::pos2(ex - 5.5, y), egui::pos2(ex + 5.5, y + 4.2)),
            0.5,
            col,
        );
    } else if dur_beats >= 1.6 {
        // Half rest sits on the middle line.
        p.rect_filled(
            egui::Rect::from_min_max(
                egui::pos2(ex - 5.5, mid_y - 4.2),
                egui::pos2(ex + 5.5, mid_y),
            ),
            0.5,
            col,
        );
    } else {
        // Quarter-style rest lightning silhouette.
        let pts = staff_catmull_rom(
            &[
                (-2.5, -10.5),
                (2.5, -9.0),
                (-1.5, -2.5),
                (3.5, -1.0),
                (-2.0, 6.0),
                (0.5, 8.5),
                (-2.5, 11.0),
            ],
            egui::pos2(ex, mid_y),
            5,
        );
        staff_polyline(p, pts, 2.3, col);
        staff_polyline(
            p,
            vec![
                egui::pos2(ex - 2.8, mid_y - 9.5),
                egui::pos2(ex + 2.8, mid_y - 7.5),
            ],
            3.2,
            col,
        );
    }
}

/// 留出加线、符头和谱号的边距。36 键范围使用完整线距，更宽的外部谱按音域压缩。
fn staff_geometry(events: &[crate::score_view::StaffEvent], height: f32) -> (f32, f32) {
    let (mut low, mut high) = (0, 8);
    for h in events.iter().flat_map(|e| &e.heads) {
        low = low.min(h.step);
        high = high.max(h.step);
    }
    let sp = 8f32
        .min((height - 26.) * 2. / (high - low) as f32)
        .min((height - 70.) * 2. / (-low).max(1) as f32);
    let bottom = (height - 10. + low as f32 * sp * 0.5)
        .min(82.)
        .max(16. + high as f32 * sp * 0.5);
    (sp, bottom)
}

/// 记录绘制阶段的最终区域。换行、纵排和弦及速度变化无需再次推算拍位。
#[derive(Default)]
struct ScoreTargets(Vec<(Rect, i64)>);
impl ScoreTargets {
    fn at(&self, pos: Pos2) -> Option<i64> {
        self.0
            .iter()
            .filter(|(r, _)| r.contains(pos))
            .min_by(|(a, _), (b, _)| {
                (pos.x - a.center().x)
                    .abs()
                    .total_cmp(&(pos.x - b.center().x).abs())
            })
            .map(|(_, ms)| *ms)
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_staff_measure_card(
    p: &egui::Painter,
    targets: &mut ScoreTargets,
    cr: egui::Rect,
    m: &crate::score_view::PreviewMeasure,
    hl: Option<(usize, usize)>,
    base_card_bg: egui::Color32,
    t: &Palette,
    font: egui::FontFamily,
) {
    let (line_sp, bottom) = staff_geometry(&m.staff_events, cr.height());
    let bottom_line = cr.top() + bottom;
    let top_line = bottom_line - 4. * line_sp;
    let mid_y = top_line + 2.0 * line_sp;
    let events = &m.staff_events;
    if events.is_empty() {
        return;
    }

    let ks_abs = m.staff_key_sig.unsigned_abs().min(7) as f32;
    let music_left = cr.left() + 52.0 + ks_abs * 8.5 + if m.meter.is_some() { 19. } else { 0. };
    if let Some((n, d)) = m.meter {
        for (num, y) in [(n, mid_y - line_sp), (d, mid_y + line_sp)] {
            p.text(
                egui::pos2(music_left - 14., y),
                egui::Align2::CENTER_CENTER,
                num.to_string(),
                egui::FontId::new(13., font.clone()),
                t.paper_ink,
            );
        }
    }
    let music_right = cr.right() - 26.0;
    let xs: Vec<f32> = events
        .iter()
        .map(|e| music_left + e.x_frac * (music_right - music_left))
        .collect();

    for (&x, g) in xs.iter().zip(&m.groups) {
        targets.0.push((
            Rect::from_center_size(egui::pos2(x, cr.center().y), egui::vec2(36., cr.height())),
            g.start_ms as i64,
        ));
    }
    let is_ev_hl = |idx: usize| -> bool {
        match hl {
            Some((s, e)) => idx >= s && idx <= e,
            None => false,
        }
    };

    // 五线谱只给当前音符和休止符着色，保留原有符头、符干和加线轮廓。
    let line_col = lerp_color(
        base_card_bg,
        t.paper_ink,
        if t.is_dark { 0.55 } else { 0.48 },
    );
    let l_left = cr.left() + 10.0;
    let l_right = cr.right() - 12.0;
    for k in 0..5 {
        let y = top_line + k as f32 * line_sp;
        p.line_segment(
            [egui::pos2(l_left, y), egui::pos2(l_right, y)],
            egui::Stroke::new(1.0_f32, line_col),
        );
    }
    for &bf in &m.staff_bar_fracs {
        let bx = music_left + bf * (music_right - music_left);
        p.line_segment(
            [egui::pos2(bx, top_line), egui::pos2(bx, bottom_line)],
            egui::Stroke::new(1.15_f32, lerp_color(line_col, t.paper_ink, 0.25)),
        );
    }
    p.line_segment(
        [
            egui::pos2(l_left, top_line),
            egui::pos2(l_left, bottom_line),
        ],
        egui::Stroke::new(1.2_f32, line_col),
    );
    p.line_segment(
        [
            egui::pos2(l_right - 3.0, top_line),
            egui::pos2(l_right - 3.0, bottom_line),
        ],
        egui::Stroke::new(1.0_f32, line_col),
    );
    p.line_segment(
        [
            egui::pos2(l_right, top_line),
            egui::pos2(l_right, bottom_line),
        ],
        egui::Stroke::new(2.4_f32, t.paper_ink),
    );

    // Treble clef and key signature.
    let clef_col = t.paper_ink;
    draw_treble_clef(p, cr.left() + 28.0, bottom_line - line_sp, clef_col);
    if m.staff_key_sig > 0 {
        const SHARP_STEPS: [i32; 7] = [8, 5, 9, 6, 3, 7, 4];
        for (i, &st) in SHARP_STEPS
            .iter()
            .take((m.staff_key_sig as usize).min(7))
            .enumerate()
        {
            let sx = cr.left() + 46.0 + i as f32 * 8.5;
            draw_sharp_glyph(p, sx, staff_step_y(bottom_line, line_sp, st), clef_col);
        }
    } else if m.staff_key_sig < 0 {
        const FLAT_STEPS: [i32; 7] = [4, 7, 3, 6, 2, 5, 1];
        for (i, &st) in FLAT_STEPS
            .iter()
            .take(((-m.staff_key_sig) as usize).min(7))
            .enumerate()
        {
            let sx = cr.left() + 47.0 + i as f32 * 8.5;
            draw_flat_glyph(p, sx, staff_step_y(bottom_line, line_sp, st), clef_col);
        }
    }

    // Key label badge at top-right.
    p.text(
        egui::pos2(cr.right() - 12.0, cr.top() + 5.0),
        egui::Align2::RIGHT_TOP,
        &m.staff_key_label,
        egui::FontId::new(10.0, font.clone()),
        t.paper_muted,
    );

    // 按拍号、同一小节及实际起音分组。复拍子以附点四分音符为一组。
    let pulse = match m.meter {
        Some((n, 8)) if n >= 6 && n % 3 == 0 => 1.5,
        Some((_, d)) => 4. / d as f64,
        None => 1.,
    };
    let can_beam =
        |e: &crate::score_view::StaffEvent| !e.is_rest && !e.heads.is_empty() && e.rhythm.flags > 0;
    let mut beam_override = vec![None; events.len()];
    let mut stem_xs = vec![0.; events.len()];
    let mut runs = Vec::new();
    let mut first = 0;
    while first < events.len() {
        let mut stop = first + 1;
        let start = &events[first];
        while stop < events.len()
            && can_beam(start)
            && can_beam(&events[stop])
            && events[stop].bar == start.bar
            && ((start.onset_beats + 1e-6) / pulse).floor()
                == ((events[stop].onset_beats + 1e-6) / pulse).floor()
            && (events[stop].onset_beats
                - events[stop - 1].onset_beats
                - events[stop - 1].dur_beats)
                .abs()
                < 0.01
        {
            stop += 1;
        }
        if stop > first + 1 {
            let mut lo = i32::MAX;
            let mut hi = i32::MIN;
            for h in events[first..stop].iter().flat_map(|e| &e.heads) {
                lo = lo.min(h.step);
                hi = hi.max(h.step);
            }
            let up = lo + hi < 8;
            let edge = staff_step_y(bottom_line, line_sp, if up { hi } else { lo });
            let y = (edge + if up { -25. } else { 25. }).clamp(cr.top() + 13., cr.bottom() - 8.);
            for slot in &mut beam_override[first..stop] {
                *slot = Some((up, y));
            }
            runs.push((first, stop, up, y));
        }
        first = stop;
    }

    // Notes and rests.
    for (i, ev) in events.iter().enumerate() {
        let ex = xs[i];
        let active = is_ev_hl(i);
        if ev.is_rest {
            let col = if active { t.gold } else { t.paper_ink };
            draw_staff_rest(p, ex, mid_y, top_line, line_sp, ev.rhythm, col);
            for dot in 0..ev.rhythm.dots {
                p.circle_filled(
                    egui::pos2(ex + 10.0 + dot as f32 * 4., mid_y - 4.0),
                    1.6,
                    col,
                );
            }
            continue;
        }
        if ev.heads.is_empty() {
            continue;
        }

        let col = if active { t.accent } else { t.paper_ink };
        let min_step = ev.heads.first().map(|h| h.step).unwrap_or(0);
        let max_step = ev.heads.last().map(|h| h.step).unwrap_or(0);
        let avg_step =
            (ev.heads.iter().map(|h| h.step).sum::<i32>() as f32) / ev.heads.len() as f32;
        let beam_info = beam_override[i];
        let stem_up = beam_info.map(|b| b.0).unwrap_or(avg_step < 4.0);
        let side = if stem_up { 1.0 } else { -1.0 };
        let whole = ev.rhythm.base >= 4.;
        let hollow = ev.rhythm.base >= 2.;

        // Ledger lines outside the five staff lines (E4 step 0 .. F5 step 8).
        let mut drawn_ledgers: Vec<i32> = Vec::new();
        for h in &ev.heads {
            let step = h.step;
            if step <= -2 {
                let mut ls = -2;
                while ls >= step {
                    drawn_ledgers.push(ls);
                    ls -= 2;
                }
            } else if step >= 10 {
                let mut ls = 10;
                while ls <= step {
                    drawn_ledgers.push(ls);
                    ls += 2;
                }
            }
        }
        drawn_ledgers.sort();
        drawn_ledgers.dedup();
        for ls in drawn_ledgers {
            let ly = staff_step_y(bottom_line, line_sp, ls);
            p.line_segment(
                [egui::pos2(ex - 9.0, ly), egui::pos2(ex + 9.0, ly)],
                egui::Stroke::new(1.2_f32, col),
            );
        }

        // Horizontal offsets for noteheads a second apart (interval cluster).
        let mut offsets = vec![0.; ev.heads.len()];
        let mut last = None;
        for k in 0..ev.heads.len() {
            let j = if stem_up { k } else { ev.heads.len() - 1 - k };
            let step = ev.heads[j].step;
            if let Some((old, dx)) = last {
                if i32::abs(old - step) <= 1 && dx == 0. {
                    offsets[j] = side * 9.2;
                }
            }
            last = Some((step, offsets[j]));
        }

        let mut stem_end = None;
        if !whole {
            let start_y = staff_step_y(
                bottom_line,
                line_sp,
                if stem_up { min_step } else { max_step },
            );
            let edge = staff_step_y(
                bottom_line,
                line_sp,
                if stem_up { max_step } else { min_step },
            );
            let x_stem = ex + side * 4.6;
            let raw_end = edge - side * (25. + ev.rhythm.flags.saturating_sub(2) as f32 * 4.);
            let end_y = beam_info
                .map(|b| b.1)
                .unwrap_or(raw_end.clamp(cr.top() + 12.0, cr.bottom() - 10.0));
            p.line_segment(
                [egui::pos2(x_stem, start_y), egui::pos2(x_stem, end_y)],
                egui::Stroke::new(1.4_f32, col),
            );
            if beam_info.is_some() {
                stem_xs[i] = x_stem;
            } else {
                stem_end = Some((x_stem, end_y));
            }
        }

        // Accidentals to the left of noteheads (stagger close chord accidentals).
        let mut prev_acc_step: Option<i32> = None;
        let mut acc_shift = 0.0_f32;
        for h in &ev.heads {
            if h.accidental != 0 {
                if prev_acc_step
                    .map(|ps| (h.step - ps).abs() < 4)
                    .unwrap_or(false)
                {
                    acc_shift -= 8.0;
                } else {
                    acc_shift = 0.0;
                }
                prev_acc_step = Some(h.step);
                let hy = staff_step_y(bottom_line, line_sp, h.step);
                draw_staff_accidental(
                    p,
                    h.accidental,
                    ex + offsets.iter().copied().fold(0., f32::min) - 11.5 + acc_shift,
                    hy,
                    col,
                );
            }
        }

        // Noteheads.
        for (j, h) in ev.heads.iter().enumerate() {
            let hy = staff_step_y(bottom_line, line_sp, h.step);
            if h.tied {
                let start = if i > 0 {
                    xs[i - 1] + 4.
                } else {
                    (ex - 20.).max(music_left - 6.)
                };
                let end = ex + offsets[j] - 4.;
                let bow = if hy > cr.bottom() - 14. { -1. } else { 1. };
                staff_polyline(
                    p,
                    staff_catmull_rom(
                        &[
                            (start, hy + bow * 3.),
                            ((start + end) * 0.5, hy + bow * 8.),
                            (end, hy + bow * 3.),
                        ],
                        egui::pos2(0., 0.),
                        8,
                    ),
                    1.25,
                    col,
                );
            }
            draw_notehead(
                p,
                egui::pos2(ex + offsets[j], hy),
                hollow,
                base_card_bg,
                col,
            );
        }

        // Flags for eighth / shorter notes.
        if let Some((sx, ey)) = stem_end {
            if ev.rhythm.flags > 0 {
                let dir = if stem_up { 1.0 } else { -1.0 };
                let flag = |y_off: f32| -> Vec<egui::Pos2> {
                    vec![
                        egui::pos2(sx, ey + y_off),
                        egui::pos2(sx + 4.5, ey + y_off + dir * 4.5),
                        egui::pos2(sx + 6.5, ey + y_off + dir * 9.0),
                        egui::pos2(sx + 5.0, ey + y_off + dir * 13.0),
                    ]
                };
                for k in 0..ev.rhythm.flags {
                    staff_polyline(p, flag(dir * k as f32 * 4.5), 1.7, col);
                }
            }
        }
        for dot in 0..ev.rhythm.dots {
            let hy = staff_step_y(
                bottom_line,
                line_sp,
                max_step + if max_step % 2 == 0 { 1 } else { 0 },
            );
            p.circle_filled(
                egui::pos2(
                    ex + offsets.iter().copied().fold(0., f32::max) + 10. + dot as f32 * 4.5,
                    hy,
                ),
                1.65,
                col,
            );
        }
    }

    for (a, b, up, y) in runs {
        for i in a..b {
            for level in 0..events[i].rhythm.flags {
                let yy = y + level as f32 * 5. * if up { 1. } else { -1. };
                let next = i + 1 < b && events[i + 1].rhythm.flags > level;
                let prev = i > a && events[i - 1].rhythm.flags > level;
                if !next && prev {
                    continue;
                }
                let x = stem_xs[i];
                let x2 = if next {
                    stem_xs[i + 1]
                } else if i > a {
                    x - 6.
                } else {
                    x + 6.
                };
                let c = if is_ev_hl(i) || (next && is_ev_hl(i + 1)) {
                    t.accent
                } else {
                    t.paper_ink
                };
                p.line_segment(
                    [egui::pos2(x, yy), egui::pos2(x2, yy)],
                    egui::Stroke::new(3_f32, c),
                );
            }
        }
    }
    for (i, e) in events.iter().enumerate() {
        if let Some((0, n)) = e.tuplet {
            let right = xs[(i + n - 1).min(xs.len() - 1)] + 5.;
            let left = xs[i] - 5.;
            let mid = (left + right) * 0.5;
            let y = cr.top() + 9.;
            for (x, to) in [(left, mid - 6.), (right, mid + 6.)] {
                staff_polyline(
                    p,
                    vec![egui::pos2(x, y + 4.), egui::pos2(x, y), egui::pos2(to, y)],
                    1.,
                    t.paper_ink,
                );
            }
            p.text(
                egui::pos2(mid, y),
                egui::Align2::CENTER_CENTER,
                n.to_string(),
                egui::FontId::new(11., font.clone()),
                t.paper_ink,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_keymap_measure_card(
    p: &egui::Painter,
    targets: &mut ScoreTargets,
    cues: &practice::KeyCues,
    cr: egui::Rect,
    strips: &[follow_grid::KeyStrip],
    m: &crate::score_view::PreviewMeasure,
    hl: Option<(usize, usize)>,
    transport_live: bool,
    cur_is_rest: bool,
    base_card_bg: egui::Color32,
    t: &Palette,
    mono: egui::FontFamily,
) {
    let toks: Vec<&str> = m.text.split_whitespace().collect();
    if toks.is_empty() {
        return;
    }
    let is_tok_hl = |ti: usize| -> bool {
        match hl {
            Some((s, e)) => ti >= s && ti <= e,
            None => false,
        }
    };
    let unit_lit = |us: usize, ue: usize| -> bool {
        match hl {
            Some((s, e)) => ue >= s && us <= e,
            None => false,
        }
    };

    let cap_fs = 13.;
    let kh = 22.;
    for strip in strips {
        let (us, ue) = (strip.start, strip.end);
        let x = cr.left() + strip.x;
        let cy = cr.top() + strip.y;
        let u_w = strip.width;
        let group = m
            .groups
            .iter()
            .find(|g| g.tok_start <= ue && us <= g.tok_end);
        if let Some(g) = group {
            let area = Rect::from_min_max(
                egui::pos2(x - 3., cy - 14.),
                egui::pos2(x + u_w + 3., cy + 14.),
            );
            targets.0.push((area, g.start_ms as i64));
        }
        let next = group.is_some_and(|g| !g.is_rest && Some(g.start_ms as i64) == cues.next_at);
        let lit_u = unit_lit(us, ue);
        if lit_u {
            let halo = egui::Rect::from_min_max(
                egui::pos2(x - 3.0, cy - kh * 0.5 - 3.0),
                egui::pos2(x + u_w + 3.0, cy + kh * 0.5 + 3.0),
            );
            if cur_is_rest {
                egui_pill_fill_stroke(
                    p,
                    halo,
                    5.0,
                    lerp_color(base_card_bg, t.gold, 0.15),
                    t.gold,
                    1.2,
                );
            } else if transport_live {
                p.rect_filled(
                    halo,
                    egui::Rounding::same(5.0),
                    lerp_color(base_card_bg, t.accent, if t.is_dark { 0.24 } else { 0.15 }),
                );
            } else {
                egui_pill_fill_stroke(
                    p,
                    halo,
                    5.0,
                    lerp_color(base_card_bg, t.gold, 0.08),
                    t.gold,
                    1.1,
                );
            }
        }

        let mut kx = x;
        for ti in us..=ue {
            let tok = toks[ti];
            let kw = follow_grid::token_width(tok);
            if matches!(tok, "(" | ")" | "{" | "}") {
                let col = if lit_u && transport_live && !cur_is_rest {
                    t.accent_deep
                } else {
                    t.paper_muted
                };
                p.text(
                    egui::pos2(kx + kw * 0.5, cy),
                    egui::Align2::CENTER_CENTER,
                    tok,
                    egui::FontId::new(14., mono.clone()),
                    col,
                );
            } else {
                let cap =
                    egui::Rect::from_center_size(egui::pos2(kx + kw * 0.5, cy), egui::vec2(kw, kh));
                let tok_hl = is_tok_hl(ti);
                let key = tok.chars().next().unwrap_or('·');
                let tied = m.tied_tokens.binary_search(&ti).is_ok();
                let held =
                    cues.split_held && (tied || cues.held.contains(&key.to_ascii_lowercase()));
                let upcoming = next && !tied && cues.next.contains(&key);
                let is_rest_tok = tok == "0"
                    && m.groups
                        .iter()
                        .any(|g| g.is_rest && ti >= g.tok_start && ti <= g.tok_end);

                let (fill, border, b_w, txt_col, shadow) = if tok_hl && (cur_is_rest || is_rest_tok)
                {
                    // Rest highlight: gold outline + soft gold wash, never rose.
                    (
                        lerp_color(base_card_bg, t.gold, if t.is_dark { 0.28 } else { 0.14 }),
                        t.gold,
                        1.4_f32,
                        if t.is_dark {
                            t.paper_ink
                        } else {
                            egui::Color32::from_rgb(0x6E, 0x5A, 0x34)
                        },
                        None,
                    )
                } else if tok_hl && transport_live && held {
                    (
                        lerp_color(Color32::WHITE, t.accent, 0.32),
                        t.accent,
                        1.2,
                        rgb(0x34, 0x21, 0x31),
                        None,
                    )
                } else if tok_hl && transport_live {
                    (
                        t.accent,
                        t.accent_deep,
                        1.0_f32,
                        egui::Color32::WHITE,
                        Some(t.accent_deep),
                    )
                } else if tok_hl {
                    (
                        egui::Color32::from_rgb(0xEC, 0xE5, 0xD8),
                        t.gold,
                        1.4_f32,
                        egui::Color32::from_rgb(0x2F, 0x29, 0x35),
                        Some(egui::Color32::from_rgb(0xCF, 0xC4, 0xB0)),
                    )
                } else if upcoming {
                    (
                        lerp_color(Color32::WHITE, t.gold, 0.28),
                        t.gold,
                        1.6,
                        rgb(0x47, 0x36, 0x22),
                        None,
                    )
                } else if is_rest_tok {
                    (
                        egui::Color32::from_rgb(0xF4, 0xEF, 0xE6),
                        egui::Color32::from_rgb(0xD6, 0xCC, 0xBA),
                        1.0_f32,
                        egui::Color32::from_rgb(0x7C, 0x72, 0x80),
                        None,
                    )
                } else {
                    (
                        egui::Color32::from_rgb(0xEC, 0xE5, 0xD8),
                        egui::Color32::from_rgb(0xD6, 0xCC, 0xBA),
                        1.0_f32,
                        egui::Color32::from_rgb(0x2F, 0x29, 0x35),
                        Some(egui::Color32::from_rgb(0xCF, 0xC4, 0xB0)),
                    )
                };

                if let Some(sc) = shadow {
                    p.rect_filled(
                        egui::Rect::from_min_max(
                            egui::pos2(cap.left() + 2.0, cap.bottom() - 1.5),
                            egui::pos2(cap.right() - 2.0, cap.bottom() + 1.5),
                        ),
                        1.0,
                        sc,
                    );
                }
                p.rect_filled(cap, egui::Rounding::same(5.0), fill);
                p.rect_stroke(
                    cap.shrink(0.5),
                    egui::Rounding::same(4.5),
                    egui::Stroke::new(b_w, border),
                );
                let lg = p.layout_no_wrap(
                    tok.to_string(),
                    egui::FontId::new(cap_fs, mono.clone()),
                    txt_col,
                );
                p.galley(
                    egui::pos2(
                        cap.center().x - lg.size().x * 0.5,
                        cap.center().y - lg.size().y * 0.5,
                    ),
                    lg,
                    txt_col,
                );
            }
            kx += kw + crate::score_view::KEY_GAP;
        }
    }
}

fn egui_pill_fill_stroke(
    p: &egui::Painter,
    r: egui::Rect,
    radius: f32,
    fill: egui::Color32,
    stroke_col: egui::Color32,
    sw: f32,
) {
    p.rect_filled(r, egui::Rounding::same(radius), fill);
    p.rect_stroke(
        r.shrink(sw * 0.5),
        egui::Rounding::same((radius - sw * 0.5).max(1.0)),
        egui::Stroke::new(sw, stroke_col),
    );
}

// ---------------------------------------------------------------------------
// ScoreStyle / 简谱 (乐谱样式) single-column full-width phrase rows — design v2
// Vector duration underlines, extension dashes and octave dots; never `…`.
// ---------------------------------------------------------------------------

/// Splits a jianpu label like `"#4"` into `(full_w, pre_slot_w, digit_w)` so the
/// accidental prefix is drawn slightly smaller on the left (`.acc-pre` in design)
/// and octave dots center on the digit itself.
fn jp_label_metrics(
    p: &egui::Painter,
    tok: &str,
    fs: f32,
    prop: &egui::FontFamily,
) -> (f32, f32, f32) {
    let has_pre = tok.starts_with('#')
        || (tok.starts_with('b') && tok.len() >= 2 && tok.as_bytes()[1].is_ascii_digit());
    if has_pre {
        let pre_s = &tok[..1];
        let dig_s = &tok[1..];
        let pw = p
            .layout_no_wrap(
                pre_s.to_string(),
                egui::FontId::new(fs * 0.72, prop.clone()),
                egui::Color32::WHITE,
            )
            .size()
            .x;
        let dw = p
            .layout_no_wrap(
                dig_s.to_string(),
                egui::FontId::new(fs, prop.clone()),
                egui::Color32::WHITE,
            )
            .size()
            .x;
        (pw + 1.0 + dw, pw + 1.0, dw)
    } else {
        let dw = p
            .layout_no_wrap(
                tok.to_string(),
                egui::FontId::new(fs, prop.clone()),
                egui::Color32::WHITE,
            )
            .size()
            .x;
        (dw, 0.0, dw)
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_jianpu_measure_card(
    p: &egui::Painter,
    targets: &mut ScoreTargets,
    cr: egui::Rect,
    m: &crate::score_view::PreviewMeasure,
    hl: Option<(usize, usize)>,
    transport_live: bool,
    cur_is_rest: bool,
    base_card_bg: egui::Color32,
    t: &Palette,
    prop: egui::FontFamily,
    mono: egui::FontFamily,
    stacked: bool,
) {
    let toks: Vec<&str> = m.text.split_whitespace().collect();
    if toks.is_empty() {
        return;
    }
    let units: Vec<(usize, usize)> = m
        .wrap_units
        .iter()
        .copied()
        .filter(|&(us, ue)| us <= ue && ue < toks.len())
        .collect();
    if units.is_empty() {
        return;
    }

    let jp_under = |ti: usize| -> usize { m.jp_under.get(ti).copied().unwrap_or(0) as usize };
    let mut chord_under = vec![0; toks.len()];
    let mut stack = vec![None; toks.len()];
    let mut chord = None;
    for (i, &tok) in toks.iter().enumerate() {
        if tok == "(" {
            chord = Some(i);
        } else if tok == ")" {
            if let Some(a) = chord.take() {
                for k in a + 1..i {
                    chord_under[k] = jp_under(a);
                }
                if stacked && i > a + 1 && i - a - 1 <= 6 {
                    for k in a..=i {
                        stack[k] = Some((a, i));
                    }
                }
            }
        }
    }
    let jp_up = |ti: usize| -> usize { m.jp_up_dots.get(ti).copied().unwrap_or(0) as usize };
    let jp_dn = |ti: usize| -> usize { m.jp_dn_dots.get(ti).copied().unwrap_or(0) as usize };

    if let Some((n, d)) = m.meter {
        p.text(
            egui::pos2(cr.left() + 7., cr.top() + 23.),
            egui::Align2::LEFT_TOP,
            format!("{n}/{d}"),
            egui::FontId::new(10., mono.clone()),
            t.paper_muted,
        );
    }
    let tok_width = |ti: usize, fs: f32| -> f32 {
        if let Some((a, b)) = stack[ti] {
            if ti != a {
                return 0.;
            }
            return (a + 1..b)
                .map(|i| jp_label_metrics(p, toks[i], fs, &prop).0)
                .fold(0., f32::max)
                + 6.;
        }
        let t = toks[ti];
        if t == "-" {
            10.5 * (fs / 19.0)
        } else if t == "|" {
            p.layout_no_wrap(
                "|".to_string(),
                egui::FontId::new(fs * 0.86, mono.clone()),
                egui::Color32::WHITE,
            )
            .size()
            .x + 2.0
        } else if t == "(" || t == ")" {
            p.layout_no_wrap(
                t.to_string(),
                egui::FontId::new(fs * 0.88, prop.clone()),
                egui::Color32::WHITE,
            )
            .size()
            .x + 2.0
        } else {
            jp_label_metrics(p, t, fs, &prop).0
        }
    };
    let inner_gap = |prev: &str, cur: &str, scale: f32| -> f32 {
        if cur == "|" {
            9.0 * scale
        } else if prev == "|" {
            7.0 * scale
        } else if prev == "(" || cur == ")" {
            2.5 * scale
        } else if cur == "(" || prev == ")" {
            3.5 * scale
        } else if cur == "-" || prev == "-" {
            4.0 * scale
        } else if prev == "{" || cur == "}" {
            2.5 * scale
        } else if cur == "{" || prev == "}" {
            3.5 * scale
        } else {
            5.5 * scale
        }
    };
    let unit_width = |us: usize, ue: usize, fs: f32, scale: f32| -> f32 {
        let mut w = 0.0_f32;
        for ti in us..=ue {
            w += tok_width(ti, fs);
            if ti > us && stack[ti].is_none() {
                w += inner_gap(toks[ti - 1], toks[ti], scale);
            }
        }
        w
    };

    let start_x = cr.left() + 39.0;
    let max_w = (cr.right() - 12.0 - start_x).max(60.0);

    // 小节分段后测量实际字宽，按可用空间收紧间距，保证上下八度点和减时线留在卡内。
    let mut fs = 19.0_f32;
    let mut uw = Vec::new();
    let gaps = units.len().saturating_sub(1).max(1) as f32;
    loop {
        uw.clear();
        uw.extend(units.iter().map(|&(a, b)| unit_width(a, b, fs, fs / 19.)));
        if uw.iter().sum::<f32>() + gaps * 8. <= max_w || fs <= 9. {
            break;
        }
        fs -= 1.;
    }
    let scale = fs / 19.;
    let ugap = ((max_w - uw.iter().sum::<f32>()) / gaps).clamp(0., 22.);
    let rows = pack_unit_indices(&uw, max_w, ugap);
    let pitch = cr.height() / rows.len().max(1) as f32;
    let y0 = cr.top() + pitch * 0.5 - fs * 0.72;

    let sample_lg = p.layout_no_wrap(
        "8".to_string(),
        egui::FontId::new(fs, prop.clone()),
        egui::Color32::WHITE,
    );
    let gh = sample_lg.size().y;

    for (ri, row_units) in rows.iter().enumerate() {
        let y_digit = y0 + ri as f32 * pitch;
        let digit_bottom = y_digit + gh - 2.0;
        let ul0 = digit_bottom + 0.8;

        let mut tok_x = vec![0.0_f32; toks.len()];
        let mut tok_w = vec![0.0_f32; toks.len()];
        let mut in_row = vec![false; toks.len()];
        let mut row_min_ti = toks.len();
        let mut row_max_ti = 0usize;
        let mut x = start_x;
        for &u_idx in row_units {
            let (us, ue) = units[u_idx];
            for ti in us..=ue {
                if let Some((a, b)) = stack[ti] {
                    if ti != a {
                        tok_x[ti] = if ti == b {
                            tok_x[a] + tok_w[a]
                        } else {
                            tok_x[a] + (tok_w[a] - jp_label_metrics(p, toks[ti], fs, &prop).0) * 0.5
                        };
                        tok_w[ti] = if ti == b {
                            0.
                        } else {
                            jp_label_metrics(p, toks[ti], fs, &prop).0
                        };
                        in_row[ti] = true;
                        row_max_ti = ti;
                        continue;
                    }
                }
                if ti > us {
                    x += inner_gap(toks[ti - 1], toks[ti], scale);
                }
                tok_x[ti] = x;
                tok_w[ti] = tok_width(ti, fs);
                in_row[ti] = true;
                row_min_ti = row_min_ti.min(ti);
                row_max_ti = row_max_ti.max(ti);
                x += tok_w[ti];
            }
            x += ugap;
        }
        if row_min_ti > row_max_ti {
            continue;
        }

        for g in &m.groups {
            let a = g.tok_start.max(row_min_ti);
            let b = g.tok_end.min(row_max_ti);
            if a > b {
                continue;
            }
            let left = (a..=b).map(|i| tok_x[i]).fold(f32::INFINITY, f32::min);
            let right = (a..=b)
                .map(|i| tok_x[i] + tok_w[i])
                .fold(f32::NEG_INFINITY, f32::max);
            let row_top = cr.top() + ri as f32 * pitch;
            let area = Rect::from_min_max(
                egui::pos2(left - 4., row_top),
                egui::pos2(right + 4., row_top + pitch),
            );
            targets.0.push((area, g.start_ms as i64));
        }
        let offset = |ti: usize| -> f32 {
            if let Some((a, b)) = stack[ti] {
                if ti == a {
                    return (b - a - 2) as f32 * 15.;
                }
                if ti == b {
                    return 0.;
                }
                return (a as f32 + b as f32 - 2. * ti as f32) * 15.;
            }
            0.
        };
        let bottom_of_token = |ti: usize| -> f32 {
            let mut b = digit_bottom + 2.0;
            let u = jp_under(ti).max(chord_under[ti]);
            let ul_last = if u > 0 {
                ul0 + (u - 1) as f32 * 3.2
            } else {
                digit_bottom
            };
            if u > 0 {
                b = b.max(ul_last + 2.0);
            }
            let dn = jp_dn(ti);
            if dn > 0 && toks[ti] != "|" && toks[ti] != "(" && toks[ti] != ")" {
                let dot0 = if u > 0 {
                    ul_last + 4.8
                } else {
                    digit_bottom + 4.2
                };
                b = b.max(dot0 + (dn - 1) as f32 * 4.4 + 1.8);
            }
            b + offset(ti)
        };

        let is_in_hl = |ti: usize| -> bool {
            match hl {
                Some((s, e)) => ti >= s && ti <= e,
                None => false,
            }
        };

        // Subtle non-highlight chord backdrop behind `(...)` token groups.
        let mut ci = row_min_ti;
        while ci <= row_max_ti {
            if in_row[ci] && toks[ci] == "(" && stack[ci].is_none() {
                let mut cj = ci + 1;
                while cj <= row_max_ti {
                    if in_row[cj] && toks[cj] == ")" {
                        break;
                    }
                    cj += 1;
                }
                if cj <= row_max_ti && in_row[cj] {
                    let cr_bg = egui::Rect::from_min_max(
                        egui::pos2(tok_x[ci] - 3.0, y_digit - 2.5),
                        egui::pos2(tok_x[cj] + tok_w[cj] + 3.0, digit_bottom + 3.0),
                    );
                    p.rect_filled(
                        cr_bg,
                        egui::Rounding::same(5.0),
                        lerp_color(base_card_bg, t.paper_ink, 0.055),
                    );
                    ci = cj;
                }
            }
            ci += 1;
        }

        // Highlight pills: one continuous capsule per active group within this row.
        let on_rose = transport_live && !cur_is_rest;
        let mut ti = row_min_ti;
        while ti <= row_max_ti {
            if !in_row[ti] || !is_in_hl(ti) {
                ti += 1;
                continue;
            }
            let rs = ti;
            while ti + 1 <= row_max_ti && in_row[ti + 1] && is_in_hl(ti + 1) {
                ti += 1;
            }
            let re = ti;
            ti += 1;

            let max_up = (rs..=re).map(|k| jp_up(k)).max().unwrap_or(0);
            let pill_top = y_digit + (rs..=re).map(offset).fold(0., f32::min)
                - 3.5
                - if max_up > 0 {
                    (max_up - 1) as f32 * 4.4 + 2.8
                } else {
                    0.0
                };
            let mut pill_bot = digit_bottom + 2.5;
            for k in rs..=re {
                pill_bot = pill_bot.max(bottom_of_token(k));
            }
            pill_bot += 1.5;
            let pill = egui::Rect::from_min_max(
                egui::pos2(tok_x[rs] - 4.5, pill_top),
                egui::pos2(tok_x[re] + tok_w[re] + 4.5, pill_bot),
            );
            if on_rose {
                p.rect_filled(pill, egui::Rounding::same(5.0), t.accent);
            } else {
                // Rest position or idle cursor: gold frame only, no rose fill.
                egui_pill_fill_stroke(
                    p,
                    pill,
                    5.0,
                    lerp_color(base_card_bg, t.gold, if t.is_dark { 0.24 } else { 0.15 }),
                    t.gold,
                    1.3,
                );
            }
        }

        // Glyphs, extension dashes, underlines and octave dots on top.
        for ti in row_min_ti..=row_max_ti {
            if !in_row[ti] {
                continue;
            }
            let y_digit = y_digit + offset(ti);
            let digit_bottom = digit_bottom + offset(ti);
            let ul0 = ul0 + offset(ti);
            let tok = toks[ti];
            let hl_ti = is_in_hl(ti);
            let lit_white = hl_ti && on_rose;
            let col = if lit_white {
                egui::Color32::WHITE
            } else {
                t.paper_ink
            };
            let tx = tok_x[ti];
            let tw = tok_w[ti];

            if tok == "|" {
                p.text(
                    egui::pos2(tx, y_digit + gh * 0.44),
                    egui::Align2::LEFT_CENTER,
                    "|",
                    egui::FontId::new(fs * 0.86, mono.clone()),
                    t.paper_muted,
                );
            } else if tok == "-" {
                let dy = y_digit + gh * 0.42;
                p.line_segment(
                    [egui::pos2(tx + 0.5, dy), egui::pos2(tx + tw - 2.0, dy)],
                    egui::Stroke::new(1.7_f32, col),
                );
            } else if tok == "(" || tok == ")" {
                if stack[ti].is_none() {
                    let pcol = if lit_white {
                        egui::Color32::WHITE
                    } else if t.is_dark {
                        lerp_color(t.paper_ink, t.paper_muted, 0.35)
                    } else {
                        egui::Color32::from_rgb(0x6E, 0x63, 0x75)
                    };
                    p.text(
                        egui::pos2(tx, y_digit + gh * 0.45),
                        egui::Align2::LEFT_CENTER,
                        tok,
                        egui::FontId::new(fs * 0.88, prop.clone()),
                        pcol,
                    );
                }
            } else {
                let (fw, pre_w, _dw) = jp_label_metrics(p, tok, fs, &prop);
                let _ = fw;
                if pre_w > 0.0 {
                    p.text(
                        egui::pos2(tx, y_digit + fs * 0.24),
                        egui::Align2::LEFT_TOP,
                        &tok[..1],
                        egui::FontId::new(fs * 0.72, prop.clone()),
                        col,
                    );
                }
                let dig_s = if pre_w > 0.0 { &tok[1..] } else { tok };
                let lg =
                    p.layout_no_wrap(dig_s.to_string(), egui::FontId::new(fs, prop.clone()), col);
                p.galley(egui::pos2(tx + pre_w, y_digit), lg, col);
            }

            if m.tied_tokens.binary_search(&ti).is_ok() {
                let y = y_digit - 4. - jp_up(ti) as f32 * 4.4;
                staff_polyline(
                    p,
                    vec![
                        egui::pos2(tx - 4., y + 2.),
                        egui::pos2(tx + tw * 0.3, y - 1.),
                        egui::pos2(tx + tw * 0.8, y + 2.),
                    ],
                    1.35,
                    col,
                );
            }
            // Duration underlines (chord underline spans the whole chord).
            let u = jp_under(ti);
            if u > 0 && tok != "-" && tok != "|" {
                let (ux0, ux1) = if tok == "(" {
                    let mut cj = ti + 1;
                    while cj <= row_max_ti && !(in_row[cj] && toks[cj] == ")") {
                        cj += 1;
                    }
                    if cj <= row_max_ti && in_row[cj] {
                        (tx + 1.0, tok_x[cj] + tok_w[cj] - 1.0)
                    } else {
                        (tx, tx + tw.max(8.0))
                    }
                } else {
                    (tx, tx + tw.max(8.0))
                };
                for k in 0..u {
                    let uy = ul0 + k as f32 * 3.2;
                    p.line_segment(
                        [egui::pos2(ux0, uy), egui::pos2(ux1, uy)],
                        egui::Stroke::new(1.6_f32, col),
                    );
                }
            }

            // Octave dots above and below the digit (below all underlines).
            if tok != "|" && tok != "(" && tok != ")" && tok != "-" {
                let cx = if tok.starts_with('#')
                    || (tok.starts_with('b')
                        && tok.len() >= 2
                        && tok.as_bytes()[1].is_ascii_digit())
                {
                    let (_, pre_w, dw) = jp_label_metrics(p, tok, fs, &prop);
                    tx + pre_w + dw * 0.5
                } else {
                    tx + tw * 0.5
                };
                let up_n = jp_up(ti);
                for k in 0..up_n {
                    let cy = y_digit - 2.8 - k as f32 * 4.4;
                    p.circle_filled(egui::pos2(cx, cy), 1.7, col);
                }
                let dn_n = jp_dn(ti);
                if dn_n > 0 {
                    let u = if stack[ti].is_some_and(|(a, _)| ti != a + 1) {
                        u
                    } else {
                        u.max(chord_under[ti])
                    };
                    let ul_last = if u > 0 {
                        ul0 + (u - 1) as f32 * 3.2
                    } else {
                        digit_bottom
                    };
                    let dot0 = if u > 0 {
                        ul_last + 4.8
                    } else {
                        digit_bottom + 4.2
                    };
                    for k in 0..dn_n {
                        let cy = dot0 + k as f32 * 4.4;
                        p.circle_filled(egui::pos2(cx, cy), 1.7, col);
                    }
                }
            }
        }
    }
}
