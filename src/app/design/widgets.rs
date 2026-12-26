use crate::app::design::{lerp_color, paint_icon_scaled, rgb, Icon, Palette, BORDER, TEAL_DEEP};
use eframe::egui;
use egui::{Align2, Color32, FontFamily, FontId, Rect, Rounding, Sense, Stroke};

#[derive(Clone, Copy)]
pub(in crate::app) struct BtnStyle {
    bg: Color32,
    bg_hover: Color32,
    bg_press: Color32,
    fg: Color32,
    border: Option<Color32>,
    border_hover: Option<Color32>,
    disabled_bg: Color32,
    disabled_fg: Color32,
    disabled_border: Option<Color32>,
}

pub(in crate::app) fn filled(bg: Color32, hover: Color32, press: Color32, fg: Color32) -> BtnStyle {
    BtnStyle {
        bg,
        bg_hover: hover,
        bg_press: press,
        fg,
        border: None,
        border_hover: None,
        disabled_bg: rgb(0xE3, 0xE7, 0xED),
        disabled_fg: rgb(0xA8, 0xB0, 0xBC),
        disabled_border: None,
    }
}

pub(in crate::app) fn outlined(
    bg: Color32,
    hover: Color32,
    press: Color32,
    fg: Color32,
    border: Color32,
    border_hover: Color32,
) -> BtnStyle {
    BtnStyle {
        bg,
        bg_hover: hover,
        bg_press: press,
        fg,
        border: Some(border),
        border_hover: Some(border_hover),
        disabled_bg: rgb(0xF5, 0xF6, 0xF8),
        disabled_fg: rgb(0xA8, 0xB0, 0xBC),
        disabled_border: Some(BORDER),
    }
}

impl BtnStyle {
    pub(in crate::app) fn with_disabled(
        mut self,
        bg: Color32,
        fg: Color32,
        border: Option<Color32>,
    ) -> Self {
        self.disabled_bg = bg;
        self.disabled_fg = fg;
        self.disabled_border = border;
        self
    }
}

pub(in crate::app) fn draw_button(
    ui: &egui::Ui,
    id: egui::Id,
    rect: Rect,
    label: &str,
    icon: Option<Icon>,
    style: BtnStyle,
    enabled: bool,
    font_size: f32,
    rounding: f32,
) -> egui::Response {
    let resp = ui.interact(
        rect,
        id,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let resp = if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    };
    let hovered = enabled && resp.hovered();
    let pressed = enabled && resp.is_pointer_button_down_on();
    let (bg, fg, border) = if !enabled {
        (style.disabled_bg, style.disabled_fg, style.disabled_border)
    } else {
        let bg = if pressed {
            style.bg_press
        } else if hovered {
            style.bg_hover
        } else {
            style.bg
        };
        let border = if hovered {
            style.border_hover.or(style.border)
        } else {
            style.border
        };
        (bg, style.fg, border)
    };
    let p = ui.painter();
    let r = rect.translate(egui::vec2(0.0, if pressed { 1.0 } else { 0.0 }));
    if border.is_none() && enabled && !pressed {
        p.rect_filled(
            rect.translate(egui::vec2(0.0, 2.0)),
            Rounding::same(rounding),
            Color32::from_black_alpha(14),
        );
    }
    p.rect_filled(r, Rounding::same(rounding), bg);
    if let Some(bc) = border {
        p.rect_stroke(r, Rounding::same(rounding), Stroke::new(1.0_f32, bc));
    }
    let galley = ui.fonts(|f| {
        f.layout_no_wrap(
            label.to_owned(),
            FontId::new(font_size, FontFamily::Proportional),
            fg,
        )
    });
    let tw = galley.size().x;
    let th = galley.size().y;
    let has_icon = icon.is_some();
    let has_text = !label.is_empty();
    let (iw, gap) = (12.0f32, 4.5f32);
    let icon_w = if has_icon { iw } else { 0.0 };
    let gap_w = if has_icon && has_text { gap } else { 0.0 };
    let total = icon_w + gap_w + tw;
    let start_x = r.center().x - total / 2.0;
    if let Some(ic) = icon {
        paint_icon_scaled(
            p,
            ic,
            egui::pos2(start_x + iw / 2.0, r.center().y),
            0.70,
            fg,
        );
    }
    if has_text {
        let tx = start_x + icon_w + gap_w;
        p.galley(egui::pos2(tx, r.center().y - th / 2.0), galley, fg);
    }
    resp
}

pub(in crate::app) fn t_primary(t: &Palette) -> BtnStyle {
    filled(t.accent, t.accent_hover, t.accent_deep, Color32::WHITE).with_disabled(
        t.disabled_bg,
        t.disabled_fg,
        None,
    )
}

pub(in crate::app) fn t_secondary(t: &Palette) -> BtnStyle {
    outlined(
        t.card,
        t.surface,
        t.inset,
        t.body,
        t.border,
        t.accent_soft_border,
    )
    .with_disabled(t.disabled_bg, t.disabled_fg, Some(t.border_soft))
}

pub(in crate::app) fn t_soft(t: &Palette) -> BtnStyle {
    outlined(t.inset, t.surface, t.track, t.body, t.border_soft, t.border).with_disabled(
        t.disabled_bg,
        t.disabled_fg,
        Some(t.border_soft),
    )
}

pub(in crate::app) fn t_accent_outline(t: &Palette) -> BtnStyle {
    outlined(
        t.accent_soft,
        lerp_color(t.accent_soft, t.accent, 0.12),
        lerp_color(t.accent_soft, t.accent, 0.2),
        if t.is_dark {
            rgb(0xF4, 0x9A, 0xB3)
        } else {
            t.accent_deep
        },
        t.accent_soft_border,
        t.accent,
    )
    .with_disabled(t.disabled_bg, t.disabled_fg, Some(t.border_soft))
}

pub(in crate::app) fn t_teal_outline(t: &Palette) -> BtnStyle {
    outlined(
        if t.is_dark {
            rgb(0x23, 0x33, 0x33)
        } else {
            rgb(0xEB, 0xF6, 0xF4)
        },
        if t.is_dark {
            rgb(0x2B, 0x3E, 0x3E)
        } else {
            rgb(0xDE, 0xF1, 0xEE)
        },
        t.track,
        if t.is_dark {
            rgb(0x6F, 0xD6, 0xCC)
        } else {
            TEAL_DEEP
        },
        if t.is_dark {
            rgb(0x35, 0x5C, 0x59)
        } else {
            rgb(0xB7, 0xE2, 0xDE)
        },
        if t.is_dark {
            rgb(0x52, 0x8F, 0x88)
        } else {
            rgb(0x8F, 0xD8, 0xD3)
        },
    )
    .with_disabled(t.disabled_bg, t.disabled_fg, Some(t.border_soft))
}

pub(in crate::app) fn draw_window_button_themed(
    ui: &egui::Ui,
    rect: Rect,
    id: &str,
    close: bool,
    t: &Palette,
) -> egui::Response {
    let resp = ui
        .interact(rect, egui::Id::new(id), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let c = rect.center();
    let p = ui.painter();
    let hovered = resp.hovered();
    let bg = if close && hovered {
        rgb(0xD9, 0x4B, 0x54)
    } else if hovered {
        t.surface
    } else {
        t.inset
    };
    let fg = if close && hovered {
        Color32::WHITE
    } else {
        t.muted
    };
    p.circle_filled(c, 12.5, bg);
    if close {
        let d = 4.2;
        p.line_segment(
            [egui::pos2(c.x - d, c.y - d), egui::pos2(c.x + d, c.y + d)],
            Stroke::new(1.7_f32, fg),
        );
        p.line_segment(
            [egui::pos2(c.x + d, c.y - d), egui::pos2(c.x - d, c.y + d)],
            Stroke::new(1.7_f32, fg),
        );
    } else {
        p.line_segment(
            [egui::pos2(c.x - 4.5, c.y), egui::pos2(c.x + 4.5, c.y)],
            Stroke::new(1.7_f32, fg),
        );
    }
    resp
}

pub(in crate::app) fn draw_segmented_themed(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    id_source: &str,
    rect: Rect,
    options: &[&str],
    selected: Option<usize>,
    t: &Palette,
) -> Option<usize> {
    let n = options.len().max(1);
    p.rect_filled(rect, Rounding::same(8.0), t.seg_bg);
    let each = rect.width() / n as f32;
    let mut clicked = None;
    for i in 0..n {
        let sr = Rect::from_min_size(
            egui::pos2(rect.left() + i as f32 * each + 2.5, rect.top() + 2.5),
            egui::vec2(each - 5.0, rect.height() - 5.0),
        );
        let resp = ui
            .interact(sr, egui::Id::new((id_source, i)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.clicked() {
            clicked = Some(i);
        }
        let is_sel = selected == Some(i);
        if is_sel {
            p.rect_filled(sr, Rounding::same(6.0), t.seg_sel_bg);
        } else if resp.hovered() {
            p.rect_filled(
                sr,
                Rounding::same(6.0),
                Color32::from_white_alpha(if t.is_dark { 12 } else { 90 }),
            );
        }
        p.text(
            sr.center(),
            Align2::CENTER_CENTER,
            options[i],
            FontId::new(11.5, FontFamily::Proportional),
            if is_sel { t.seg_sel_fg } else { t.seg_text },
        );
    }
    clicked
}

pub(in crate::app) fn draw_switch_themed(
    p: &egui::Painter,
    rect: Rect,
    on: bool,
    enabled: bool,
    hovered: bool,
    t: &Palette,
) {
    let track = if !enabled {
        t.track
    } else if on {
        t.accent
    } else if hovered {
        t.muted
    } else {
        t.switch_off
    };
    p.rect_filled(rect, Rounding::same(rect.height() / 2.0), track);
    let r = (rect.height() - 6.0) / 2.0;
    let kx = if on {
        rect.right() - 3.0 - r
    } else {
        rect.left() + 3.0 + r
    };
    p.circle_filled(egui::pos2(kx, rect.center().y), r, Color32::WHITE);
}

pub(in crate::app) fn instrument_short_label(raw: &str) -> String {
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

/// Strip a trailing `BPM` unit from library metadata (`"120 BPM"` -> `"120"`).
pub(in crate::app) fn bpm_value_only(bpm: &str) -> String {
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

pub(in crate::app) fn bpm_with_unit(bpm: &str) -> String {
    let n = bpm_value_only(bpm);
    if n == "—" {
        "— BPM".to_string()
    } else {
        format!("{n} BPM")
    }
}

/// `SheetMeta::notes` stores `"fit/total"`; the design header shows total notes.
pub(in crate::app) fn total_note_count(notes: &str) -> String {
    let s = notes.trim();
    if let Some((_, total)) = s.rsplit_once('/') {
        let t = total.trim();
        if !t.is_empty() {
            return t.to_string();
        }
    }
    s.to_string()
}

pub(in crate::app) fn stage_menu_item(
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
