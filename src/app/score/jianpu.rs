use super::geometry::*;
use super::ScoreTargets;
use crate::app::design::Palette;
use eframe::egui;
use egui::{Align2, FontFamily, FontId, Rect, Stroke};

/// 一个音组占用一个节奏位置，数字、延长线和小节线各自预留空间。
pub(in crate::app) fn draw_jianpu_measure_card(
    p: &egui::Painter,
    targets: &mut ScoreTargets,
    cr: Rect,
    m: &crate::domain::notation::PreviewMeasure,
    hl: Option<(usize, usize)>,
    t: &Palette,
    stacked: bool,
) {
    let tokens: Vec<_> = m.text.split_whitespace().collect();
    let family = FontFamily::Name("Jianpu".into());
    let ink = t.paper_ink;
    let mut left = cr.left() + 24.;
    let extra = if stacked {
        m.stacked_rows.saturating_sub(1) as f32 * 32.
    } else {
        0.
    };
    let y = cr.center().y + extra * 0.5 - 3.;
    if m.show_meter {
        if let Some((n, d)) = m.meter {
            let x = left + 8.;
            meter_digits(p, n, x, y - 8., 6.5, ink);
            meter_digits(p, d, x, y + 8., 6.5, ink);
            p.line_segment(
                [egui::pos2(x - 10., y), egui::pos2(x + 10., y)],
                Stroke::new(1_f32, ink),
            );
            left += 28.;
        }
    }
    let room = (cr.right() - left - 14.).max(1.);
    struct Column {
        first: usize,
        count: usize,
        vertical: bool,
        dashes: usize,
        dots: usize,
        bar: bool,
        width: f32,
        weight: f32,
        x: f32,
        right: f32,
    }
    let mut cols = Vec::with_capacity(m.groups.len());
    for (i, g) in m.groups.iter().enumerate() {
        let a = g.tok_start;
        let slice = &tokens[a..=g.tok_end];
        let chord = tokens[a] == "(";
        let first = a + usize::from(chord);
        let count = if chord {
            slice.iter().position(|&s| s == ")").unwrap() - 1
        } else {
            1
        };
        let vertical = stacked && chord && count <= 6;
        let dashes = slice.iter().filter(|&&s| s == "-").count();
        let dots = slice.iter().map(|s| s.matches('.').count()).sum();
        let bar = m
            .groups
            .get(i + 1)
            .map_or(m.ends_bar, |next| next.pulse.0 != g.pulse.0);
        let mut width = 0_f32;
        for tok in &tokens[first..first + count] {
            let w = if tok.starts_with(['b', '#']) {
                24.
            } else {
                16.
            };
            width = if vertical { width.max(w) } else { width + w };
        }
        width += if chord && !vertical { 14. } else { 0. };
        width += 18. * dashes as f32 + 5. * dots as f32 + if bar { 14. } else { 0. };
        let weight = (g.beats as f32).clamp(0.125, 4.).sqrt();
        cols.push(Column {
            first,
            count,
            vertical,
            dashes,
            dots,
            bar,
            width,
            weight,
            x: 0.,
            right: 0.,
        });
    }
    let min_width = cols.iter().map(|c| c.width).sum::<f32>().max(1.);
    let scale = (room / min_width).min(1.);
    let spring = ((room - min_width) / cols.iter().map(|c| c.weight).sum::<f32>().max(1.))
        .clamp(0., if cols.len() < 5 { 80. } else { 220. });
    let mut x = left;
    for (g, c) in m.groups.iter().zip(&mut cols) {
        let end = x + c.width * scale + spring * c.weight;
        c.x = x + spring * c.weight * 0.35;
        c.right = c.x
            + (c.width - 18. * c.dashes as f32 - 5. * c.dots as f32 - if c.bar { 14. } else { 0. })
                * scale;
        targets.0.push((
            Rect::from_min_max(egui::pos2(x, cr.top()), egui::pos2(end, cr.bottom())),
            g.start_ms as i64,
        ));
        if c.bar {
            let bx = end - 4.;
            let line = |x, sw| {
                p.line_segment(
                    [egui::pos2(x, y - 13. - extra), egui::pos2(x, y + 14.)],
                    Stroke::new(sw, ink),
                )
            };
            if m.final_line && g.tok_end == m.groups.last().unwrap().tok_end {
                line(bx - 4., 1_f32);
                line(bx, 2.7_f32);
            } else {
                line(bx, 1.1_f32);
            }
        }
        x = end;
    }
    let fs = 23. * scale;
    let flags = |i: usize| m.jp_under[m.groups[i].tok_start];
    for (i, (g, c)) in m.groups.iter().zip(&cols).enumerate() {
        let col = if hl == Some((g.tok_start, g.tok_end)) {
            if g.is_rest {
                t.gold
            } else {
                t.accent
            }
        } else {
            ink
        };
        let horizontal = !c.vertical && tokens[g.tok_start] == "(";
        if horizontal {
            for (x, ch) in [(c.x + 3. * scale, "("), (c.right - 3. * scale, ")")] {
                p.text(
                    egui::pos2(x, y),
                    Align2::CENTER_CENTER,
                    ch,
                    FontId::new(fs * 0.88, family.clone()),
                    col,
                );
            }
        }
        let mut tx = c.x + if horizontal { 7. * scale } else { 0. };
        for j in 0..c.count {
            let k = c.first + j;
            let token = tokens[k].trim_end_matches('.');
            let acc = match token.as_bytes()[0] {
                b'#' => 1,
                b'b' => -1,
                _ => 0,
            };
            let dy = if c.vertical { j as f32 * 32. } else { 0. };
            let center = if c.vertical {
                c.right - 8. * scale
            } else {
                tx + (if acc != 0 { 16. } else { 8. }) * scale
            };
            if acc != 0 {
                music_symbol(
                    p,
                    accidental_symbol(acc),
                    center - 10. * scale,
                    y - dy - 5. * scale,
                    5.4 * scale,
                    col,
                );
            }
            let digit = &token[usize::from(acc != 0)..];
            let galley = p.layout_no_wrap(digit.into(), FontId::new(fs, family.clone()), col);
            let anchor = egui::pos2(center, y - dy);
            p.galley(anchor - galley.mesh_bounds.center().to_vec2(), galley, col);
            for dot in 0..m.jp_up_dots[k] {
                p.circle_filled(
                    anchor - egui::vec2(0., (11. + dot as f32 * 4.) * scale),
                    1.55 * scale,
                    col,
                );
            }
            let under = if !c.vertical || j == 0 { flags(i) } else { 0 };
            for dot in 0..m.jp_dn_dots[k] {
                p.circle_filled(
                    anchor + egui::vec2(0., (12. + under as f32 * 3.3 + dot as f32 * 4.) * scale),
                    1.55 * scale,
                    col,
                );
            }
            if m.tied_tokens.binary_search(&k).is_ok() {
                let top = y - dy - (13. + m.jp_up_dots[k] as f32 * 4.) * scale;
                let from = if i > 0
                    && !horizontal
                    && j < cols[i - 1].count
                    && tokens[cols[i - 1].first + j].trim_end_matches('.') == token
                    && m.jp_up_dots[cols[i - 1].first + j] == m.jp_up_dots[k]
                    && m.jp_dn_dots[cols[i - 1].first + j] == m.jp_dn_dots[k]
                {
                    cols[i - 1].right - 6. * scale
                } else {
                    center - 12. * scale
                };
                staff_polyline(
                    p,
                    staff_catmull_rom(
                        &[
                            (from, top),
                            ((from + center) * 0.5, top - 4. * scale),
                            (center, top),
                        ],
                        egui::pos2(0., 0.),
                        6,
                    ),
                    1.15,
                    col,
                );
            }
            tx = center + 8. * scale;
        }
        for dot in 0..c.dots {
            p.circle_filled(
                egui::pos2(c.right + (2. + 5. * dot as f32) * scale, y),
                1.7 * scale,
                col,
            );
        }
        for dash in 0..c.dashes {
            let x = c.right + (c.dots as f32 * 5. + dash as f32 * 18. + 9.) * scale;
            p.line_segment(
                [egui::pos2(x - 6. * scale, y), egui::pos2(x + 6. * scale, y)],
                Stroke::new(1.5_f32, col),
            );
        }
        for level in 0..flags(i) {
            let linked = |k: usize| g.pulse == m.groups[k].pulse && flags(k) > level;
            let x0 = if i > 0 && linked(i - 1) {
                (cols[i - 1].right + c.x) * 0.5
            } else {
                c.x + scale
            };
            let x1 = if i + 1 < cols.len() && linked(i + 1) {
                (c.right + cols[i + 1].x) * 0.5
            } else {
                c.right - scale
            };
            let uy = y + (11. + 3.3 * level as f32) * scale;
            p.line_segment(
                [egui::pos2(x0, uy), egui::pos2(x1, uy)],
                Stroke::new(1.3_f32, col),
            );
        }
        if let Some((0, n)) = g.tuplet {
            let right = cols[(i + n - 1).min(cols.len() - 1)].right;
            let mid = (c.x + right) * 0.5;
            let top = cr.top() + 9.;
            for (x, to) in [(c.x, mid - 6.), (right, mid + 6.)] {
                staff_polyline(
                    p,
                    vec![
                        egui::pos2(x, top + 4.),
                        egui::pos2(x, top),
                        egui::pos2(to, top),
                    ],
                    1.,
                    ink,
                );
            }
            p.text(
                egui::pos2(mid, top),
                Align2::CENTER_CENTER,
                n.to_string(),
                FontId::new(13., family.clone()),
                ink,
            );
        }
    }
}
