//! Color palette, typography, button styles and vector painting helpers.

use super::*;

pub(super) const WIN_W: f32 = 1280.0;
pub(super) const WIN_H: f32 = 860.0;
pub(super) const MIN_WIN_W: f32 = 920.0;
pub(super) const MIN_WIN_H: f32 = 680.0;
pub(super) const TOPBAR_H: f32 = 52.0;
pub(super) const STATUSBAR_H: f32 = 28.0;
pub(super) const SIDEBAR_W: f32 = 272.0;
pub(super) const OVERVIEW_H: f32 = 128.0;
pub(super) const LIST_ROW_H: f32 = 50.0;
/// Corner radius of the main window body.
pub(super) const WIN_RADIUS: f32 = 14.0;
/// Transparent margin around the window body reserved for the soft shadow.
/// Sized to contain `WIN_SHADOW_BLUR / 2 + WIN_SHADOW_OFFSET_Y`.
pub(super) const WIN_SHADOW_PAD: f32 = 12.0;
pub(super) const WIN_SHADOW_BLUR: f32 = 16.0;
pub(super) const WIN_SHADOW_OFFSET_Y: f32 = 4.0;

// ---- palette ---------------------------------------------------------------
#[allow(dead_code)]
pub(super) const BG: Color32 = Color32::from_rgb(0xF2, 0xF4, 0xF8);
pub(super) const BG_TOP: Color32 = Color32::from_rgb(0xFA, 0xF5, 0xF7);
pub(super) const BG_BOTTOM: Color32 = Color32::from_rgb(0xEB, 0xF0, 0xF6);
pub(super) const CARD: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
pub(super) const BORDER: Color32 = Color32::from_rgb(0xE1, 0xE5, 0xEB);
pub(super) const TEXT_DARK: Color32 = Color32::from_rgb(0x1F, 0x29, 0x37);
pub(super) const TEXT_BODY: Color32 = Color32::from_rgb(0x37, 0x41, 0x51);
pub(super) const TEXT_MUTED: Color32 = Color32::from_rgb(0x8A, 0x94, 0xA3);
pub(super) const ACCENT: Color32 = Color32::from_rgb(0xE2, 0x5C, 0x7E);
pub(super) const ACCENT_DEEP: Color32 = Color32::from_rgb(0xC2, 0x44, 0x66);
pub(super) const ACCENT_HOVER: Color32 = Color32::from_rgb(0xEC, 0x74, 0x94);
pub(super) const TEAL: Color32 = Color32::from_rgb(0x2B, 0xA6, 0xA0);
pub(super) const TEAL_DEEP: Color32 = Color32::from_rgb(0x1F, 0x86, 0x81);
pub(super) const GREEN_DEEP: Color32 = Color32::from_rgb(0x25, 0x85, 0x5C);

pub(super) const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

// ---- button styling --------------------------------------------------------

#[derive(Clone, Copy)]
#[allow(dead_code)]
pub(super) enum Icon {
    Play,
    Stop,
    Sound,
    Exit,
    Trash,
    Folder,
    Lock,
    Gear,
    Pin,
    Import,
    Export,
    Reset,
    Loop,
    Section,
    Grid,
    Star,
    Clock,
    Info,
}

#[derive(Clone, Copy)]
pub(super) struct BtnStyle {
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

pub(super) fn filled(bg: Color32, hover: Color32, press: Color32, fg: Color32) -> BtnStyle {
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

pub(super) fn outlined(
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
    pub(super) fn with_disabled(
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

pub(super) fn primary_style() -> BtnStyle {
    filled(ACCENT, ACCENT_HOVER, ACCENT_DEEP, Color32::WHITE)
}

#[allow(dead_code)]
pub(super) fn secondary_style() -> BtnStyle {
    outlined(
        Color32::WHITE,
        rgb(0xF4, 0xF6, 0xFA),
        rgb(0xE8, 0xEC, 0xF2),
        TEXT_BODY,
        rgb(0xD5, 0xDB, 0xE4),
        rgb(0xB9, 0xC2, 0xCE),
    )
}

/// Quiet grey button used for toolbar / footer actions.
pub(super) fn soft_style() -> BtnStyle {
    outlined(
        rgb(0xF3, 0xF5, 0xF8),
        rgb(0xEA, 0xEE, 0xF3),
        rgb(0xE1, 0xE6, 0xED),
        TEXT_BODY,
        rgb(0xE2, 0xE6, 0xEC),
        rgb(0xD2, 0xD8, 0xE1),
    )
}

pub(super) fn accent_outline_style() -> BtnStyle {
    outlined(
        rgb(0xFD, 0xF0, 0xF3),
        rgb(0xFB, 0xE3, 0xE9),
        rgb(0xF8, 0xD4, 0xDE),
        ACCENT_DEEP,
        rgb(0xF6, 0xCD, 0xD9),
        rgb(0xF0, 0xB2, 0xC5),
    )
}

pub(super) fn teal_outline_style() -> BtnStyle {
    outlined(
        Color32::WHITE,
        rgb(0xEA, 0xF7, 0xF6),
        rgb(0xD8, 0xF0, 0xEE),
        TEAL_DEEP,
        rgb(0xBE, 0xE6, 0xE3),
        rgb(0x8F, 0xD8, 0xD3),
    )
}

pub(super) fn green_outline_style() -> BtnStyle {
    outlined(
        rgb(0xF0, 0xFA, 0xF5),
        rgb(0xE3, 0xF6, 0xED),
        rgb(0xD3, 0xEF, 0xE2),
        GREEN_DEEP,
        rgb(0xBF, 0xE4, 0xD3),
        rgb(0x9A, 0xD8, 0xBE),
    )
}

/// Lay out `text` on one line, trimming with an ellipsis when wider than
/// `max_w`. Used for dense list rows / cards so long titles never overflow.
pub(super) fn truncate_galley(
    p: &egui::Painter,
    text: &str,
    font: FontId,
    color: Color32,
    max_w: f32,
) -> std::sync::Arc<egui::Galley> {
    let g = p.layout_no_wrap(text.to_string(), font.clone(), color);
    if g.size().x <= max_w {
        return g;
    }
    let chars: Vec<char> = text.chars().collect();
    let mut lo = 0usize;
    let mut hi = chars.len();
    while lo < hi {
        let mid = lo + (hi - lo).div_ceil(2);
        let mut s: String = chars[..mid].iter().collect();
        s.push('…');
        let w = p.layout_no_wrap(s, font.clone(), color).size().x;
        if w <= max_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let mut s: String = chars[..lo].iter().collect();
    s.push('…');
    p.layout_no_wrap(s, font, color)
}

pub(super) fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

/// Vertical top→bottom gradient clipped to a rounded rectangle. The first
/// and last `radius` pixels use solid bands with rounded corners (where the
/// gradient barely varies), and the middle is filled with fine strips.
pub(super) fn paint_gradient_rounded(
    p: &egui::Painter,
    rect: Rect,
    radius: f32,
    top: Color32,
    bottom: Color32,
) {
    let r = radius
        .min(rect.width() / 2.0)
        .min(rect.height() / 2.0)
        .max(0.0);
    if r <= 0.0 {
        paint_gradient(p, rect, top, bottom);
        return;
    }
    let h = rect.height().max(1.0);
    // Top rounded band.
    let top_band = Rect::from_min_size(rect.min, egui::vec2(rect.width(), r));
    p.rect_filled(
        top_band,
        Rounding {
            nw: r,
            ne: r,
            sw: 0.0,
            se: 0.0,
        },
        top,
    );
    // Bottom rounded band.
    let bot_band = Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - r), rect.max);
    p.rect_filled(
        bot_band,
        Rounding {
            nw: 0.0,
            ne: 0.0,
            sw: r,
            se: r,
        },
        bottom,
    );
    // Middle strips (square edges).
    let mid_top = rect.top() + r;
    let mid_h = (h - 2.0 * r).max(0.0);
    let steps = 64;
    let step_h = mid_h / steps as f32;
    for i in 0..steps {
        let t = (r + (i as f32 + 0.5) * step_h) / h;
        let c = lerp_color(top, bottom, t.clamp(0.0, 1.0));
        let rr = Rect::from_min_size(
            egui::pos2(rect.left(), mid_top + i as f32 * step_h),
            egui::vec2(rect.width(), step_h + 0.6),
        );
        p.rect_filled(rr, 0.0, c);
    }
}

pub(super) fn paint_gradient(p: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    let steps = 64;
    let h = rect.height() / steps as f32;
    for i in 0..steps {
        let t = i as f32 / (steps - 1) as f32;
        let c = lerp_color(top, bottom, t);
        let r = Rect::from_min_size(
            egui::pos2(rect.left(), rect.top() + i as f32 * h),
            egui::vec2(rect.width(), h + 0.6),
        );
        p.rect_filled(r, 0.0, c);
    }
}

pub(super) fn paint_card(
    p: &egui::Painter,
    rect: Rect,
    rounding: f32,
    fill: Color32,
    border: Option<(Color32, f32)>,
    shadow: bool,
) {
    if shadow {
        for (dy, alpha) in [(1.5f32, 9u8), (3.5, 7), (6.5, 4)] {
            let r = Rect::from_min_max(
                egui::pos2(rect.left(), rect.top() + dy),
                egui::pos2(rect.right(), rect.bottom() + dy),
            );
            p.rect_filled(
                r,
                Rounding::same(rounding),
                Color32::from_black_alpha(alpha),
            );
        }
    }
    p.rect_filled(rect, Rounding::same(rounding), fill);
    if let Some((bc, bw)) = border {
        p.rect_stroke(rect, Rounding::same(rounding), Stroke::new(bw, bc));
    }
}

pub(super) fn paint_icon(p: &egui::Painter, icon: Icon, c: Pos2, color: Color32) {
    paint_icon_scaled(p, icon, c, 1.0, color);
}

struct ScaledIconPainter<'a> {
    inner: &'a egui::Painter,
    c: Pos2,
    s: f32,
}
impl<'a> ScaledIconPainter<'a> {
    fn pt(&self, q: Pos2) -> Pos2 {
        egui::pos2(
            self.c.x + (q.x - self.c.x) * self.s,
            self.c.y + (q.y - self.c.y) * self.s,
        )
    }
    fn rect(&self, r: Rect) -> Rect {
        Rect::from_min_max(self.pt(r.min), self.pt(r.max))
    }
    fn add(&self, shape: egui::Shape) {
        let out = match shape {
            egui::Shape::Path(mut path) => {
                for q in &mut path.points {
                    *q = self.pt(*q);
                }
                path.stroke.width *= self.s;
                egui::Shape::Path(path)
            }
            other => other,
        };
        self.inner.add(out);
    }
    fn circle_filled(&self, center: Pos2, radius: f32, color: Color32) {
        self.inner
            .circle_filled(self.pt(center), radius * self.s, color);
    }
    fn circle_stroke(&self, center: Pos2, radius: f32, stroke: Stroke) {
        self.inner
            .circle_stroke(self.pt(center), radius * self.s, stroke);
    }
    fn line_segment(&self, pts: [Pos2; 2], stroke: Stroke) {
        self.inner.line_segment(
            [self.pt(pts[0]), self.pt(pts[1])],
            Stroke::new(stroke.width * self.s, stroke.color),
        );
    }
    fn rect_filled(&self, r: Rect, rounding: Rounding, color: Color32) {
        self.inner.rect_filled(self.rect(r), rounding, color);
    }
}

pub(super) fn paint_icon_scaled(p: &egui::Painter, icon: Icon, c: Pos2, s: f32, color: Color32) {
    let p = ScaledIconPainter { inner: p, c, s };
    let line = |pts: &[Pos2], w: f32| {
        p.add(egui::Shape::line(pts.to_vec(), Stroke::new(w, color)));
    };
    match icon {
        Icon::Play => {
            p.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(c.x - 4.5, c.y - 8.0),
                    egui::pos2(c.x - 4.5, c.y + 8.0),
                    egui::pos2(c.x + 8.5, c.y),
                ],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Stop => {
            p.rect_filled(
                Rect::from_center_size(c, egui::vec2(13.0, 13.0)),
                Rounding::same(3.0),
                color,
            );
        }
        Icon::Sound => {
            p.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(c.x - 10.0, c.y - 3.5),
                    egui::pos2(c.x - 5.5, c.y - 3.5),
                    egui::pos2(c.x - 0.5, c.y - 8.0),
                    egui::pos2(c.x - 0.5, c.y + 8.0),
                    egui::pos2(c.x - 5.5, c.y + 3.5),
                    egui::pos2(c.x - 10.0, c.y + 3.5),
                ],
                color,
                Stroke::NONE,
            ));
            for &radius in &[5.5f32, 9.5f32] {
                let mut pts = Vec::new();
                for i in 0..=10 {
                    let t = -0.9 + 1.8 * (i as f32 / 10.0);
                    pts.push(egui::pos2(
                        c.x + 0.5 + radius * t.cos(),
                        c.y + radius * t.sin(),
                    ));
                }
                line(&pts, 2.0);
            }
        }
        Icon::Trash => {
            let (x, y) = (c.x, c.y);
            let pt = |dx, dy| egui::pos2(x + dx, y + dy);
            line(&[pt(-8., -5.), pt(8., -5.)], 1.8);
            line(&[pt(-3., -5.), pt(-3., -8.), pt(3., -8.), pt(3., -5.)], 1.6);
            line(&[pt(-6., -4.), pt(-5., 8.), pt(5., 8.), pt(6., -4.)], 1.7);
            for dx in [-2., 2.] {
                line(&[pt(dx, -1.), pt(dx, 5.)], 1.5);
            }
        }
        Icon::Exit => {
            let e = 8.0;
            let x = c.x;
            let y = c.y;
            line(
                &[
                    egui::pos2(x - 1.0, y - e),
                    egui::pos2(x - e, y - e),
                    egui::pos2(x - e, y + e),
                    egui::pos2(x - 1.0, y + e),
                ],
                2.0,
            );
            line(&[egui::pos2(x - 3.0, y), egui::pos2(x + e, y)], 2.0);
            line(
                &[
                    egui::pos2(x + 4.0, y - 4.5),
                    egui::pos2(x + e, y),
                    egui::pos2(x + 4.0, y + 4.5),
                ],
                2.0,
            );
        }
        Icon::Folder => {
            p.rect_filled(
                Rect::from_min_size(egui::pos2(c.x - 9.5, c.y - 8.0), egui::vec2(11.0, 6.0)),
                Rounding::same(2.0),
                color,
            );
            p.rect_filled(
                Rect::from_min_size(egui::pos2(c.x - 9.5, c.y - 5.0), egui::vec2(19.0, 13.0)),
                Rounding::same(3.0),
                color,
            );
        }
        Icon::Lock => {
            let x = c.x;
            let y = c.y;
            let mut pts = Vec::new();
            for i in 0..=12 {
                let a = std::f32::consts::PI * (i as f32 / 12.0);
                pts.push(egui::pos2(x + 5.2 * a.cos(), y - 1.0 - 5.2 * a.sin()));
            }
            line(&pts, 2.2);
            p.rect_filled(
                Rect::from_min_size(egui::pos2(x - 8.0, y - 1.5), egui::vec2(16.0, 11.5)),
                Rounding::same(2.5),
                color,
            );
        }
        Icon::Gear => {
            let x = c.x;
            let y = c.y;
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                let (s, co) = a.sin_cos();
                line(
                    &[
                        egui::pos2(x + 5.8 * co, y + 5.8 * s),
                        egui::pos2(x + 8.4 * co, y + 8.4 * s),
                    ],
                    2.4,
                );
            }
            p.circle_stroke(egui::pos2(x, y), 4.6, Stroke::new(2.2_f32, color));
            p.circle_filled(egui::pos2(x, y), 1.6, color);
        }
        Icon::Pin => {
            // Pushpin: round head, tapered collar and short needle.
            let x = c.x;
            let y = c.y - 0.5;
            p.circle_filled(egui::pos2(x, y - 3.6), 4.0, color);
            p.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(x - 3.6, y - 0.2),
                    egui::pos2(x + 3.6, y - 0.2),
                    egui::pos2(x + 0.8, y + 4.4),
                    egui::pos2(x - 0.8, y + 4.4),
                ],
                color,
                Stroke::NONE,
            ));
            p.line_segment(
                [egui::pos2(x, y + 4.2), egui::pos2(x, y + 8.2)],
                Stroke::new(1.9_f32, color),
            );
        }
        Icon::Import => {
            line(
                &[egui::pos2(c.x, c.y - 8.0), egui::pos2(c.x, c.y + 3.0)],
                2.0,
            );
            line(
                &[
                    egui::pos2(c.x - 4.2, c.y - 0.8),
                    egui::pos2(c.x, c.y + 3.4),
                    egui::pos2(c.x + 4.2, c.y - 0.8),
                ],
                2.0,
            );
            line(
                &[
                    egui::pos2(c.x - 8.0, c.y + 3.5),
                    egui::pos2(c.x - 8.0, c.y + 8.0),
                    egui::pos2(c.x + 8.0, c.y + 8.0),
                    egui::pos2(c.x + 8.0, c.y + 3.5),
                ],
                2.0,
            );
        }
        Icon::Export => {
            line(
                &[egui::pos2(c.x, c.y + 8.0), egui::pos2(c.x, c.y - 3.0)],
                2.0,
            );
            line(
                &[
                    egui::pos2(c.x - 4.2, c.y + 0.8),
                    egui::pos2(c.x, c.y - 3.4),
                    egui::pos2(c.x + 4.2, c.y + 0.8),
                ],
                2.0,
            );
            line(
                &[
                    egui::pos2(c.x - 8.0, c.y - 3.5),
                    egui::pos2(c.x - 8.0, c.y - 8.0),
                    egui::pos2(c.x + 8.0, c.y - 8.0),
                    egui::pos2(c.x + 8.0, c.y - 3.5),
                ],
                2.0,
            );
        }
        Icon::Reset => {
            // Return-to-start: left bar + left-pointing triangle (归位).
            let x = c.x;
            let y = c.y;
            line(
                &[egui::pos2(x - 7.0, y - 7.0), egui::pos2(x - 7.0, y + 7.0)],
                2.2,
            );
            p.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(x + 7.5, y - 6.8),
                    egui::pos2(x + 7.5, y + 6.8),
                    egui::pos2(x - 3.8, y),
                ],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Loop => {
            // Repeat: opposing horizontal arrows.
            line(
                &[
                    egui::pos2(c.x - 7.5, c.y - 3.5),
                    egui::pos2(c.x + 6.0, c.y - 3.5),
                ],
                1.8,
            );
            line(
                &[
                    egui::pos2(c.x + 2.2, c.y - 6.5),
                    egui::pos2(c.x + 6.5, c.y - 3.5),
                    egui::pos2(c.x + 2.2, c.y - 0.5),
                ],
                1.8,
            );
            line(
                &[
                    egui::pos2(c.x + 7.5, c.y + 3.5),
                    egui::pos2(c.x - 6.0, c.y + 3.5),
                ],
                1.8,
            );
            line(
                &[
                    egui::pos2(c.x - 2.2, c.y + 0.5),
                    egui::pos2(c.x - 6.5, c.y + 3.5),
                    egui::pos2(c.x - 2.2, c.y + 6.5),
                ],
                1.8,
            );
        }
        Icon::Section => {
            // Section range: paired brackets with inner segment.
            line(
                &[
                    egui::pos2(c.x - 3.5, c.y - 7.5),
                    egui::pos2(c.x - 7.5, c.y - 7.5),
                    egui::pos2(c.x - 7.5, c.y + 7.5),
                    egui::pos2(c.x - 3.5, c.y + 7.5),
                ],
                1.8,
            );
            line(
                &[
                    egui::pos2(c.x + 3.5, c.y - 7.5),
                    egui::pos2(c.x + 7.5, c.y - 7.5),
                    egui::pos2(c.x + 7.5, c.y + 7.5),
                    egui::pos2(c.x + 3.5, c.y + 7.5),
                ],
                1.8,
            );
            line(
                &[egui::pos2(c.x - 3.0, c.y), egui::pos2(c.x + 3.0, c.y)],
                1.8,
            );
        }
        Icon::Grid => {
            for (ox, oy) in [(-8.0, -8.0), (1.0, -8.0), (-8.0, 1.0), (1.0, 1.0)] {
                p.rect_filled(
                    Rect::from_min_size(egui::pos2(c.x + ox, c.y + oy), egui::vec2(7.0, 7.0)),
                    Rounding::same(1.8),
                    color,
                );
            }
        }
        Icon::Star => {
            // Build the concave 5-point star from 10 non-overlapping triangles
            // sharing the centre vertex (fan-from-centre is exact for stars).
            let mut pts = Vec::with_capacity(10);
            for i in 0..10 {
                let r = if i % 2 == 0 { 8.4 } else { 3.6 };
                let a = -std::f32::consts::FRAC_PI_2 + (i as f32) * std::f32::consts::PI / 5.0;
                pts.push(egui::pos2(c.x + r * a.cos(), c.y + r * a.sin()));
            }
            for i in 0..10 {
                let a = pts[i];
                let b = pts[(i + 1) % 10];
                p.add(egui::Shape::convex_polygon(
                    vec![c, a, b],
                    color,
                    Stroke::NONE,
                ));
            }
        }
        Icon::Info => {
            p.circle_stroke(c, 7.5, Stroke::new(1.8_f32, color));
            line(
                &[egui::pos2(c.x, c.y - 0.6), egui::pos2(c.x, c.y + 4.5)],
                1.8,
            );
            p.circle_filled(egui::pos2(c.x, c.y - 4.0), 1.15, color);
        }
        Icon::Clock => {
            p.circle_stroke(c, 7.5, Stroke::new(1.8_f32, color));
            line(
                &[
                    c,
                    egui::pos2(c.x, c.y - 4.5),
                    egui::pos2(c.x + 3.4, c.y + 1.4),
                ],
                1.8,
            );
        }
    }
}

pub(super) fn draw_button(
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

/// Draws a small pill/window button, returns its click response.
pub(super) fn draw_window_button(
    ui: &egui::Ui,
    rect: Rect,
    id: &str,
    close: bool,
) -> egui::Response {
    let resp = ui.interact(rect, egui::Id::new(id), Sense::click());
    let c = rect.center();
    let p = ui.painter();
    let hovered = resp.hovered();
    let bg = if close && hovered {
        rgb(0xE5, 0x48, 0x4D)
    } else if hovered {
        rgb(0xE2, 0xE6, 0xEC)
    } else {
        rgb(0xEC, 0xEF, 0xF3)
    };
    let fg = if close && hovered {
        Color32::WHITE
    } else {
        rgb(0x5B, 0x64, 0x72)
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

/// Draws a rounded chip with text vertically centered, returns its width.
#[allow(dead_code)]
pub(super) fn draw_chip(
    p: &egui::Painter,
    pos: Pos2,
    text: &str,
    fill: Color32,
    border: Color32,
    color: Color32,
) -> f32 {
    let font = FontId::new(12.0, FontFamily::Proportional);
    let galley = p.layout_no_wrap(text.to_owned(), font, color);
    let w = galley.size().x + 20.0;
    let h = galley.size().y + 10.0;
    let rect = Rect::from_min_size(pos, egui::vec2(w, h));
    p.rect_filled(rect, Rounding::same(h / 2.0), fill);
    p.rect_stroke(rect, Rounding::same(h / 2.0), Stroke::new(1.0_f32, border));
    let gs = galley.size();
    p.galley(
        egui::pos2(rect.center().x - gs.x / 2.0, rect.center().y - gs.y / 2.0),
        galley,
        color,
    );
    w
}

/// Full-window modal layer: dims the main UI, draws a centered rounded card
/// and runs `add` inside the card's padded content rect.
#[allow(dead_code)]
pub(super) fn modal_card<R>(
    ctx: &egui::Context,
    id: &str,
    size: egui::Vec2,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let screen = ctx.screen_rect();
    // Dim only the rounded window body (leave the transparent shadow margin
    // untouched so it still composites over the desktop).
    let body = screen.shrink(WIN_SHADOW_PAD);
    let mut result: Option<R> = None;
    egui::Area::new(egui::Id::new(id))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let _ = ui.allocate_exact_size(screen.size(), Sense::click());
            let card = Rect::from_center_size(body.center(), size);
            {
                let p = ui.painter();
                p.rect_filled(
                    body,
                    Rounding::same(WIN_RADIUS),
                    Color32::from_rgba_unmultiplied(15, 23, 42, 110),
                );
                paint_card(
                    p,
                    card,
                    16.0,
                    Color32::WHITE,
                    Some((rgb(0xE6, 0xEA, 0xF0), 1.0)),
                    true,
                );
            }
            let inner = card.shrink(24.0);
            let resp = ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| add(ui));
            result = Some(resp.inner);
        });
    result.expect("modal_card closure must run")
}

pub(super) fn b01(v: bool) -> &'static str {
    if v {
        "1"
    } else {
        "0"
    }
}

/// `"012.Vibraphone|颤音琴"` -> `"012 · 颤音琴"`
pub(super) fn instrument_label(index: usize, raw: &str) -> String {
    let name = match raw.split_once('|') {
        Some((_, zh)) if !zh.trim().is_empty() => zh.trim(),
        _ => raw,
    };
    format!("{:03} · {}", index, name)
}

// ---------------------------------------------------------------------------
// Style, fonts, tray, sample sheet
// ---------------------------------------------------------------------------

pub(super) fn setup_style(ctx: &egui::Context, theme: UiTheme) {
    let t = palette(theme);
    let mut style = (*ctx.style()).clone();
    let mut v = if theme.is_dark() {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.panel_fill = t.card;
    v.window_fill = t.card;
    v.window_stroke = Stroke::new(1.0_f32, t.border);
    v.window_rounding = Rounding::same(14.0);
    v.menu_rounding = Rounding::same(10.0);
    v.extreme_bg_color = t.inset;
    v.faint_bg_color = t.surface;
    v.override_text_color = Some(t.body);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, t.body);
    v.selection.bg_fill = t.accent;
    v.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);

    v.widgets.inactive.bg_fill = t.inset;
    v.widgets.inactive.weak_bg_fill = t.inset;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, t.border);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, t.body);
    v.widgets.inactive.rounding = Rounding::same(7.0);
    v.widgets.inactive.expansion = 0.0;

    v.widgets.hovered.bg_fill = t.surface;
    v.widgets.hovered.weak_bg_fill = t.surface;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, t.border);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, t.text);
    v.widgets.hovered.rounding = Rounding::same(7.0);
    v.widgets.hovered.expansion = 0.0;

    v.widgets.active.bg_fill = t.accent_soft;
    v.widgets.active.weak_bg_fill = t.accent_soft;
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, t.accent);
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, t.text);
    v.widgets.active.rounding = Rounding::same(7.0);
    v.widgets.active.expansion = 0.0;

    v.widgets.open = v.widgets.active;
    v.window_shadow = egui::epaint::Shadow {
        offset: egui::vec2(0.0, 6.0),
        blur: 24.0,
        spread: 0.0,
        color: Color32::from_black_alpha(if theme.is_dark() { 110 } else { 40 }),
    };
    v.popup_shadow = egui::epaint::Shadow {
        offset: egui::vec2(0.0, 4.0),
        blur: 16.0,
        spread: 0.0,
        color: Color32::from_black_alpha(if theme.is_dark() { 90 } else { 36 }),
    };
    style.visuals = v;
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    // Pin the theme preference explicitly so eframe never re-applies OS light
    // mode on top of our custom palette.
    ctx.set_theme(if theme.is_dark() {
        egui::ThemePreference::Dark
    } else {
        egui::ThemePreference::Light
    });
    ctx.all_styles_mut(|s| *s = style.clone());
}

// ---------------------------------------------------------------------------
// Themed palette ("庄园剧场" dark & "暖纸剧场" light)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum UiTheme {
    /// 深色「庄园剧场」: dark plum theatre stage with rose and bronze accents.
    ManorDark,
    /// 浅色「暖纸剧场」: warm paper cream surfaces with rose accents.
    WarmPaper,
}

impl UiTheme {
    pub(super) fn from_ini(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "light" | "warm" | "warm_paper" => Self::WarmPaper,
            _ => Self::ManorDark,
        }
    }

    pub(super) fn ini_str(self) -> &'static str {
        match self {
            Self::ManorDark => "dark",
            Self::WarmPaper => "light",
        }
    }

    pub(super) fn is_dark(self) -> bool {
        self == Self::ManorDark
    }
}

#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub(super) is_dark: bool,
    pub(super) bg_top: Color32,
    pub(super) bg_bot: Color32,
    pub(super) topbar: Color32,
    pub(super) sidebar: Color32,
    pub(super) card: Color32,
    pub(super) surface: Color32,
    pub(super) inset: Color32,
    pub(super) border: Color32,
    pub(super) border_soft: Color32,
    pub(super) text: Color32,
    pub(super) body: Color32,
    pub(super) muted: Color32,
    pub(super) accent: Color32,
    pub(super) accent_hover: Color32,
    pub(super) accent_deep: Color32,
    pub(super) accent_soft: Color32,
    pub(super) accent_soft_border: Color32,
    pub(super) gold: Color32,
    pub(super) paper: Color32,
    pub(super) paper_ink: Color32,
    pub(super) paper_muted: Color32,
    pub(super) paper_line: Color32,
    pub(super) paper_alt: Color32,
    pub(super) success: Color32,
    pub(super) success_bg: Color32,
    pub(super) success_border: Color32,
    pub(super) warn: Color32,
    pub(super) warn_bg: Color32,
    pub(super) warn_border: Color32,
    pub(super) track: Color32,
    pub(super) seg_bg: Color32,
    pub(super) seg_sel_bg: Color32,
    pub(super) seg_sel_fg: Color32,
    pub(super) seg_text: Color32,
    pub(super) switch_off: Color32,
    pub(super) key_white: Color32,
    pub(super) key_white_border: Color32,
    pub(super) key_black: Color32,
    pub(super) kbd_bg: Color32,
    pub(super) kbd_fg: Color32,
    pub(super) kbd_border: Color32,
    pub(super) overlay: Color32,
    pub(super) disabled_bg: Color32,
    pub(super) disabled_fg: Color32,
}

pub(super) fn palette(theme: UiTheme) -> Palette {
    match theme {
        UiTheme::ManorDark => Palette {
            is_dark: true,
            bg_top: rgb(0x25, 0x20, 0x2E),
            bg_bot: rgb(0x16, 0x14, 0x1C),
            topbar: rgb(0x22, 0x1E, 0x2B),
            sidebar: rgb(0x1F, 0x1B, 0x27),
            card: rgb(0x27, 0x22, 0x30),
            surface: rgb(0x2D, 0x28, 0x38),
            inset: rgb(0x1A, 0x17, 0x21),
            border: rgb(0x3A, 0x33, 0x46),
            border_soft: rgb(0x33, 0x2D, 0x3E),
            text: rgb(0xF3, 0xED, 0xE3),
            body: rgb(0xD8, 0xD0, 0xDC),
            muted: rgb(0x9F, 0x95, 0xAA),
            accent: rgb(0xE2, 0x5C, 0x7E),
            accent_hover: rgb(0xEC, 0x76, 0x95),
            accent_deep: rgb(0xC7, 0x44, 0x66),
            accent_soft: rgb(0x3B, 0x25, 0x34),
            accent_soft_border: rgb(0x6E, 0x3A, 0x52),
            gold: rgb(0xC9, 0xA6, 0x6B),
            paper: rgb(0xF5, 0xF0, 0xE6),
            paper_ink: rgb(0x2F, 0x29, 0x35),
            paper_muted: rgb(0x7C, 0x72, 0x80),
            paper_line: rgb(0xE2, 0xD9, 0xC8),
            paper_alt: rgb(0xEE, 0xE7, 0xDA),
            success: rgb(0x62, 0xC3, 0x92),
            success_bg: rgb(0x22, 0x35, 0x2D),
            success_border: rgb(0x35, 0x5E, 0x4B),
            warn: rgb(0xD5, 0xA3, 0x4C),
            warn_bg: rgb(0x36, 0x2C, 0x1E),
            warn_border: rgb(0x5F, 0x4B, 0x2C),
            track: rgb(0x38, 0x32, 0x44),
            seg_bg: rgb(0x1A, 0x17, 0x21),
            seg_sel_bg: rgb(0x3D, 0x32, 0x47),
            seg_sel_fg: rgb(0xF6, 0xC8, 0xD5),
            seg_text: rgb(0xA7, 0x9D, 0xB2),
            switch_off: rgb(0x4A, 0x43, 0x58),
            key_white: rgb(0xF6, 0xF1, 0xE7),
            key_white_border: rgb(0xC8, 0xBE, 0xAF),
            key_black: rgb(0x21, 0x1D, 0x29),
            kbd_bg: rgb(0x2D, 0x28, 0x38),
            kbd_fg: rgb(0xD8, 0xD0, 0xDC),
            kbd_border: rgb(0x4A, 0x41, 0x58),
            overlay: Color32::from_rgba_unmultiplied(8, 6, 12, 156),
            disabled_bg: rgb(0x2B, 0x26, 0x35),
            disabled_fg: rgb(0x6E, 0x66, 0x7B),
        },
        UiTheme::WarmPaper => Palette {
            is_dark: false,
            bg_top: rgb(0xF6, 0xF2, 0xEC),
            bg_bot: rgb(0xED, 0xE8, 0xDF),
            topbar: rgb(0xFD, 0xFB, 0xF8),
            sidebar: rgb(0xF8, 0xF5, 0xEF),
            card: rgb(0xFF, 0xFD, 0xFA),
            surface: rgb(0xF6, 0xF2, 0xEC),
            inset: rgb(0xF2, 0xED, 0xE5),
            border: rgb(0xE3, 0xDC, 0xD1),
            border_soft: rgb(0xEC, 0xE6, 0xDC),
            text: rgb(0x2C, 0x26, 0x32),
            body: rgb(0x4E, 0x45, 0x56),
            muted: rgb(0x88, 0x7E, 0x8E),
            accent: rgb(0xD9, 0x4F, 0x70),
            accent_hover: rgb(0xE3, 0x65, 0x83),
            accent_deep: rgb(0xBC, 0x3A, 0x5A),
            accent_soft: rgb(0xFB, 0xE8, 0xEE),
            accent_soft_border: rgb(0xF1, 0xC2, 0xD0),
            gold: rgb(0xB4, 0x8A, 0x46),
            paper: rgb(0xFF, 0xFD, 0xF8),
            paper_ink: rgb(0x30, 0x29, 0x36),
            paper_muted: rgb(0x8B, 0x80, 0x88),
            paper_line: rgb(0xE8, 0xE1, 0xD5),
            paper_alt: rgb(0xF7, 0xF2, 0xE8),
            success: rgb(0x2D, 0x8B, 0x5E),
            success_bg: rgb(0xE8, 0xF5, 0xED),
            success_border: rgb(0xB9, 0xE0, 0xC9),
            warn: rgb(0xB7, 0x7C, 0x24),
            warn_bg: rgb(0xFD, 0xF3, 0xDF),
            warn_border: rgb(0xEE, 0xD7, 0xA8),
            track: rgb(0xE8, 0xE1, 0xD7),
            seg_bg: rgb(0xEE, 0xE8, 0xDF),
            seg_sel_bg: Color32::WHITE,
            seg_sel_fg: rgb(0xBC, 0x3A, 0x5A),
            seg_text: rgb(0x7A, 0x70, 0x80),
            switch_off: rgb(0xCF, 0xC7, 0xD6),
            key_white: Color32::WHITE,
            key_white_border: rgb(0xD8, 0xCF, 0xC4),
            key_black: rgb(0x2F, 0x29, 0x36),
            kbd_bg: rgb(0xF5, 0xF0, 0xE7),
            kbd_fg: rgb(0x5C, 0x52, 0x63),
            kbd_border: rgb(0xD9, 0xD0, 0xC4),
            overlay: Color32::from_rgba_unmultiplied(38, 28, 42, 96),
            disabled_bg: rgb(0xF3, 0xEF, 0xEA),
            disabled_fg: rgb(0xB4, 0xAC, 0xB8),
        },
    }
}

pub(super) fn t_primary(t: &Palette) -> BtnStyle {
    filled(t.accent, t.accent_hover, t.accent_deep, Color32::WHITE).with_disabled(
        t.disabled_bg,
        t.disabled_fg,
        None,
    )
}

pub(super) fn t_secondary(t: &Palette) -> BtnStyle {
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

pub(super) fn t_soft(t: &Palette) -> BtnStyle {
    outlined(t.inset, t.surface, t.track, t.body, t.border_soft, t.border).with_disabled(
        t.disabled_bg,
        t.disabled_fg,
        Some(t.border_soft),
    )
}

pub(super) fn t_accent_outline(t: &Palette) -> BtnStyle {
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

pub(super) fn t_teal_outline(t: &Palette) -> BtnStyle {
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

pub(super) fn draw_window_button_themed(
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

pub(super) fn draw_segmented_themed(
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

pub(super) fn draw_switch_themed(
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

#[cfg(test)]
mod theme_tests {
    use super::*;

    #[test]
    fn ui_theme_ini_roundtrip_and_default() {
        assert_eq!(UiTheme::from_ini("dark"), UiTheme::ManorDark);
        assert_eq!(UiTheme::from_ini("light"), UiTheme::WarmPaper);
        assert_eq!(UiTheme::from_ini("unknown"), UiTheme::ManorDark);
        assert_eq!(UiTheme::from_ini(""), UiTheme::ManorDark);
        for th in [UiTheme::ManorDark, UiTheme::WarmPaper] {
            assert_eq!(UiTheme::from_ini(th.ini_str()), th);
        }
    }

    #[test]
    fn monospace_family_advances_digits_and_letters_equally() {
        let ctx = egui::Context::default();
        setup_fonts(&ctx);
        let mut widths = (0.0, 0.0, 0.0);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            let m = |s: &str| {
                ctx.fonts(|f| {
                    f.layout_no_wrap(
                        s.to_string(),
                        FontId::new(13.0, FontFamily::Monospace),
                        Color32::BLACK,
                    )
                    .size()
                    .x
                })
            };
            widths = (m("1"), m("W"), m("-"));
        });
        assert!((widths.0 - widths.1).abs() < 0.05);
        assert!((widths.0 - widths.2).abs() < 0.05);
    }
}

pub(super) const UI_FONT_ID: &str = "huakang_pop_w5";

pub(super) fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    // 乐谱专用字体，保留原有界面与编辑器的字体栈。
    fonts.font_data.insert(
        "Bravura".into(),
        egui::FontData::from_static(include_bytes!("../../assets/fonts/Bravura.otf")),
    );
    fonts
        .families
        .insert(FontFamily::Name("Bravura".into()), vec!["Bravura".into()]);
    let mut digits = fonts.families[&FontFamily::Proportional].clone();
    if let Ok(data) = std::fs::read(r"C:\Windows\Fonts\timesbd.ttf") {
        fonts
            .font_data
            .insert("score_digits".into(), egui::FontData::from_owned(data));
        digits.insert(0, "score_digits".into());
    }
    fonts
        .families
        .insert(FontFamily::Name("Jianpu".into()), digits);

    // Single bundled UI face: 华康POP1体W5-简体 is used for every piece of
    // text (titles, buttons, lists, settings, editor). It is embedded into
    // the exe so rendering never depends on system-installed fonts.
    fonts.font_data.insert(
        UI_FONT_ID.to_string(),
        egui::FontData::from_static(include_bytes!("../../assets/fonts/huakang_pop_w5.ttf")),
    );

    // System CJK font / default fonts remain as fallbacks for rare characters
    // or symbols that the bundled fonts do not cover.
    let mut fallback_ids: Vec<String> = Vec::new();
    for path in [
        "C:\\Windows\\Fonts\\msyh.ttc",
        "C:\\Windows\\Fonts\\simhei.ttf",
        "C:\\Windows\\Fonts\\simsun.ttc",
    ] {
        if let Ok(data) = std::fs::read(path) {
            fonts
                .font_data
                .insert("cjk_fallback".to_string(), egui::FontData::from_owned(data));
            fallback_ids.push("cjk_fallback".to_string());
            break;
        }
    }
    let mut consolas_id: Option<String> = None;
    if let Ok(data) = std::fs::read("C:\\Windows\\Fonts\\consola.ttf") {
        fonts
            .font_data
            .insert("consolas".to_string(), egui::FontData::from_owned(data));
        consolas_id = Some("consolas".to_string());
    }

    let default_prop = fonts
        .families
        .get(&egui::FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let default_mono = fonts
        .families
        .get(&egui::FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();

    let dedup = |mut ids: Vec<String>| -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for id in ids.drain(..) {
            if !out.contains(&id) {
                out.push(id);
            }
        }
        out
    };

    // All UI text: 华康POP1体W5-简体 first, then CJK / emoji fallbacks for
    // glyphs or symbols that the bundled face does not cover.
    let mut prop_ids = vec![UI_FONT_ID.to_string()];
    prop_ids.extend(fallback_ids.clone());
    prop_ids.extend(default_prop);
    fonts
        .families
        .insert(egui::FontFamily::Proportional, dedup(prop_ids));

    // Monospace slots (score editor, beat numbers) put Consolas first so ASCII
    // digits and dashes are genuinely fixed-width; CJK glyphs still fall back
    // to the system CJK face and the bundled POP face.
    let mut mono_ids: Vec<String> = Vec::new();
    if let Some(cid) = consolas_id {
        mono_ids.push(cid);
    }
    mono_ids.extend(default_mono);
    mono_ids.push(UI_FONT_ID.to_string());
    mono_ids.extend(fallback_ids);
    fonts
        .families
        .insert(egui::FontFamily::Monospace, dedup(mono_ids));

    ctx.set_fonts(fonts);
}

pub(super) fn load_icon_rgba() -> Option<(Vec<u8>, u32, u32)> {
    let img = image::load_from_memory(include_bytes!("../../assets/icon.ico"))
        .ok()?
        .to_rgba8();
    let (w, h) = (img.width(), img.height());
    Some((img.into_raw(), w, h))
}

/// 512px transparent PNG used inside the UI (title bar brand mark, empty
/// state, settings header). Falls back to `None` if decoding fails.
pub(super) fn load_icon_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory(include_bytes!("../../assets/icon.png"))
        .ok()?
        .to_rgba8();
    let (w, h) = (img.width() as usize, img.height() as usize);
    let color = egui::ColorImage::from_rgba_unmultiplied([w, h], &img.into_raw());
    Some(ctx.load_texture("app_icon", color, egui::TextureOptions::LINEAR))
}

/// Height of a single option row in the settings modal.
#[allow(dead_code)]
pub(super) const SETTING_ROW_H: f32 = 52.0;
/// Vertical gap between option rows in the settings modal.
#[allow(dead_code)]
pub(super) const SETTING_ROW_GAP: f32 = 8.0;

/// One visual shell shared by every option in the settings modal: rounded card
/// row with the same fill, border, hover and accent-on states.
#[allow(dead_code)]
pub(super) fn paint_setting_row(p: &egui::Painter, row: Rect, hovered: bool, on: bool) {
    p.rect_filled(
        row,
        Rounding::same(12.0),
        if hovered {
            rgb(0xF4, 0xF7, 0xFA)
        } else {
            rgb(0xFA, 0xFB, 0xFD)
        },
    );
    p.rect_stroke(
        row,
        Rounding::same(12.0),
        Stroke::new(
            1.0_f32,
            if hovered {
                rgb(0xD9, 0xE1, 0xEA)
            } else if on {
                rgb(0xEB, 0xD8, 0xDE)
            } else {
                rgb(0xE8, 0xEC, 0xF2)
            },
        ),
    );
}

/// Title + muted description at the left of a setting row (identical offsets
/// for selector rows and switch rows).
#[allow(dead_code)]
pub(super) fn paint_setting_labels(p: &egui::Painter, row: Rect, title: &str, desc: &str) {
    p.text(
        egui::pos2(row.left() + 16.0, row.top() + 18.0),
        Align2::LEFT_CENTER,
        title,
        FontId::new(13.0, FontFamily::Proportional),
        TEXT_DARK,
    );
    p.text(
        egui::pos2(row.left() + 16.0, row.top() + 37.0),
        Align2::LEFT_CENTER,
        desc,
        FontId::new(10.8, FontFamily::Proportional),
        TEXT_MUTED,
    );
}

/// Segmented picker used by multi-choice rows. Returns the index clicked this
/// frame, if any.
#[allow(dead_code)]
pub(super) fn draw_segmented(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    id_source: &str,
    rect: Rect,
    options: &[&str],
    selected: Option<usize>,
) -> Option<usize> {
    let n = options.len().max(1);
    p.rect_filled(rect, Rounding::same(9.0), rgb(0xEE, 0xF1, 0xF6));
    if ui.rect_contains_pointer(rect) {
        p.rect_stroke(
            rect,
            Rounding::same(9.0),
            Stroke::new(1.0_f32, rgb(0xE2, 0xE7, 0xEE)),
        );
    }
    let each = rect.width() / n as f32;
    let mut clicked = None;
    for i in 0..n {
        let sr = Rect::from_min_size(
            egui::pos2(rect.left() + i as f32 * each + 3.0, rect.top() + 3.0),
            egui::vec2(each - 6.0, rect.height() - 6.0),
        );
        let resp = ui
            .interact(sr, egui::Id::new((id_source, i)), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.clicked() {
            clicked = Some(i);
        }
        let is_sel = selected == Some(i);
        if is_sel {
            p.rect_filled(sr, Rounding::same(7.0), Color32::WHITE);
            p.rect_stroke(
                sr,
                Rounding::same(7.0),
                Stroke::new(1.0_f32, rgb(0xDF, 0xE4, 0xEC)),
            );
        } else if resp.hovered() {
            p.rect_filled(
                sr,
                Rounding::same(7.0),
                Color32::from_rgba_unmultiplied(255, 255, 255, 130),
            );
        }
        p.text(
            sr.center(),
            Align2::CENTER_CENTER,
            options[i],
            FontId::new(12.0, FontFamily::Proportional),
            if is_sel {
                ACCENT_DEEP
            } else {
                rgb(0x6B, 0x76, 0x86)
            },
        );
    }
    clicked
}

/// Pill-shaped toggle switch used by the settings modal.
#[allow(dead_code)]
pub(super) fn draw_switch(p: &egui::Painter, rect: Rect, on: bool, enabled: bool, hovered: bool) {
    let track = if !enabled {
        rgb(0xE3, 0xE6, 0xEB)
    } else if on {
        ACCENT
    } else if hovered {
        rgb(0xC2, 0xCA, 0xD5)
    } else {
        rgb(0xCD, 0xD4, 0xDE)
    };
    p.rect_filled(rect, Rounding::same(rect.height() / 2.0), track);
    if enabled && hovered {
        p.rect_stroke(
            rect,
            Rounding::same(rect.height() / 2.0),
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(226, 92, 126, 90)),
        );
    }
    let r = (rect.height() - 6.0) / 2.0;
    let kx = if on {
        rect.right() - 3.0 - r
    } else {
        rect.left() + 3.0 + r
    };
    p.circle_filled(egui::pos2(kx, rect.center().y), r, Color32::WHITE);
}

pub fn load_window_icon() -> Option<egui::IconData> {
    let (rgba, width, height) = load_icon_rgba()?;
    Some(egui::IconData {
        rgba,
        width,
        height,
    })
}
