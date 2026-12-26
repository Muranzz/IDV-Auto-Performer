use eframe::egui;
use egui::{Color32, FontFamily, FontId, Pos2, Rect};

/// 记录绘制阶段的最终区域。换行、纵排和弦及速度变化无需再次推算拍位。
#[derive(Default)]
pub(in crate::app) struct ScoreTargets(pub(in crate::app) Vec<(Rect, i64)>);
impl ScoreTargets {
    pub(in crate::app) fn at(&self, pos: Pos2) -> Option<i64> {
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

// ---------------------------------------------------------------------------
// Five-line staff (五线谱) vector engraving for the follow score grid
// ---------------------------------------------------------------------------

pub(in crate::app) fn staff_step_y(bottom_line: f32, line_sp: f32, step: i32) -> f32 {
    bottom_line - (step as f32) * (line_sp * 0.5)
}

pub(in crate::app) fn staff_polyline(
    p: &egui::Painter,
    pts: Vec<egui::Pos2>,
    w: f32,
    col: egui::Color32,
) {
    if pts.len() < 2 {
        return;
    }
    p.add(egui::Shape::line(
        pts,
        egui::epaint::PathStroke::new(w, col).middle(),
    ));
}

pub(in crate::app) fn staff_catmull_rom(
    pts: &[(f32, f32)],
    origin: egui::Pos2,
    samples: usize,
) -> Vec<egui::Pos2> {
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

/// Bravura 的一个谱间距为四分之一 em。
/// 用字形基线定位，避免把高音谱号、降号的视觉中心误当成音高锚点。
pub(in crate::app) fn music_symbol(
    p: &egui::Painter,
    symbol: char,
    x: f32,
    y: f32,
    space: f32,
    color: Color32,
) {
    let g = p.layout_no_wrap(
        symbol.to_string(),
        FontId::new(space * 4., FontFamily::Name("Bravura".into())),
        color,
    );
    if let Some(first) = g.rows.first().and_then(|row| row.glyphs.first()) {
        p.galley(egui::pos2(x - g.size().x * 0.5, y - first.pos.y), g, color);
    }
}

pub(in crate::app) fn accidental_symbol(acc: i32) -> char {
    match acc {
        -3 => '\u{e264}',
        -1 => '\u{e260}',
        1 => '\u{e262}',
        3 => '\u{e263}',
        _ => '\u{e261}',
    }
}

pub(in crate::app) fn meter_digits(
    p: &egui::Painter,
    num: u8,
    x: f32,
    y: f32,
    sp: f32,
    col: Color32,
) {
    let digits = num.to_string();
    for (i, digit) in digits.bytes().enumerate() {
        let dx = (i as f32 - (digits.len() - 1) as f32 * 0.5) * sp * 1.56;
        music_symbol(
            p,
            char::from_u32(0xe080 + (digit - b'0') as u32).unwrap(),
            x + dx,
            y,
            sp,
            col,
        );
    }
}

/// 留出加线、符头和谱号的边距。36 键范围使用完整线距，更宽的外部谱按音域压缩。
pub(in crate::app) fn staff_geometry(
    events: &[crate::domain::notation::StaffEvent],
    height: f32,
) -> (f32, f32) {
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
