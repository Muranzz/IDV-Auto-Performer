use eframe::egui;
use egui::{Color32, Pos2, Rect, Rounding, Stroke};

#[derive(Clone, Copy)]
#[allow(dead_code)]
pub(in crate::app) enum Icon {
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

pub(in crate::app) fn paint_icon_scaled(
    p: &egui::Painter,
    icon: Icon,
    c: Pos2,
    s: f32,
    color: Color32,
) {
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
