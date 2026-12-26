use eframe::egui;
use egui::{Color32, FontId, Rect, Rounding, Stroke};

/// Lay out `text` on one line, trimming with an ellipsis when wider than
/// `max_w`. Used for dense list rows / cards so long titles never overflow.
pub(in crate::app) fn truncate_galley(
    p: &egui::Painter,
    text: &str,
    font: FontId,
    color: Color32,
    max_w: f32,
) -> std::sync::Arc<egui::Galley> {
    if max_w < font.size * 0.8 {
        return p.layout_no_wrap(String::new(), font, color);
    }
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

pub(in crate::app) fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

/// Vertical top→bottom gradient clipped to a rounded rectangle. The first
/// and last `radius` pixels use solid bands with rounded corners (where the
/// gradient barely varies), and the middle is filled with fine strips.
pub(in crate::app) fn paint_gradient_rounded(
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

pub(in crate::app) fn paint_gradient(p: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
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

pub(in crate::app) fn paint_card(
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

/// Paint inline text runs left-to-right on a vertical centre line, ellipsizing
/// any overflowing run. Returns the final pen x.
pub(in crate::app) fn paint_runs(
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
