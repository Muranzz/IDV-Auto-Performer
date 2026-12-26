use super::geometry::*;
use super::ScoreTargets;
use crate::app::design::{lerp_color, Palette};
use eframe::egui;
use egui::{Rect, Stroke};

#[allow(clippy::too_many_arguments)]
pub(in crate::app) fn draw_staff_measure_card(
    p: &egui::Painter,
    targets: &mut ScoreTargets,
    cr: egui::Rect,
    m: &crate::domain::notation::PreviewMeasure,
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
    let meter = m.meter.filter(|_| m.show_meter);
    let meter_width = meter.map_or(0., |(n, d)| if n.max(d) > 9 { 32. } else { 21. });
    let music_left = cr.left() + 50.0 + ks_abs * 8.5 + meter_width;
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
    let line_col = lerp_color(base_card_bg, t.paper_ink, 0.70);
    let l_left = cr.left() + 10.0;
    let l_right = cr.right() - 12.0;
    for k in 0..5 {
        let y = top_line + k as f32 * line_sp;
        p.line_segment(
            [egui::pos2(l_left, y), egui::pos2(l_right, y)],
            egui::Stroke::new(0.85_f32, line_col),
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
    if m.ends_bar {
        if m.final_line {
            p.line_segment(
                [
                    egui::pos2(l_right - 4., top_line),
                    egui::pos2(l_right - 4., bottom_line),
                ],
                Stroke::new(1_f32, t.paper_ink),
            );
        }
        p.line_segment(
            [
                egui::pos2(l_right, top_line),
                egui::pos2(l_right, bottom_line),
            ],
            Stroke::new(if m.final_line { 3_f32 } else { 1_f32 }, t.paper_ink),
        );
    }
    music_symbol(
        p,
        '\u{e050}',
        cr.left() + 27.,
        bottom_line - line_sp,
        line_sp,
        t.paper_ink,
    );
    let steps = if m.staff_key_sig > 0 {
        [8, 5, 9, 6, 3, 7, 4]
    } else {
        [4, 7, 3, 6, 2, 5, 1]
    };
    for (i, st) in steps.into_iter().take(ks_abs as usize).enumerate() {
        music_symbol(
            p,
            accidental_symbol(m.staff_key_sig.signum()),
            cr.left() + 46. + i as f32 * 8.5,
            staff_step_y(bottom_line, line_sp, st),
            line_sp,
            t.paper_ink,
        );
    }
    if let Some((n, d)) = meter {
        let x = music_left - meter_width * 0.5 - 3.;
        meter_digits(p, n, x, mid_y - line_sp, line_sp, t.paper_ink);
        meter_digits(p, d, x, mid_y + line_sp, line_sp, t.paper_ink);
    }

    // 按拍号、同一小节及实际起音分组。复拍子以附点四分音符为一组。
    let can_beam = |e: &crate::domain::notation::StaffEvent| {
        !e.is_rest && !e.heads.is_empty() && e.rhythm.flags > 0
    };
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
            && m.groups[first].pulse == m.groups[stop].pulse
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
            let (glyph, y) = if ev.rhythm.base >= 4. {
                ('\u{e4e3}', mid_y - line_sp)
            } else if ev.rhythm.base >= 2. {
                ('\u{e4e4}', mid_y)
            } else {
                (
                    char::from_u32(0xe4e5 + ev.rhythm.flags as u32).unwrap(),
                    mid_y,
                )
            };
            music_symbol(p, glyph, ex, y, line_sp, col);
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
                music_symbol(
                    p,
                    accidental_symbol(h.accidental),
                    ex + offsets.iter().copied().fold(0., f32::min) - 11.5 + acc_shift,
                    hy,
                    line_sp,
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
            let glyph = if whole {
                '\u{e0a2}'
            } else if hollow {
                '\u{e0a3}'
            } else {
                '\u{e0a4}'
            };
            music_symbol(p, glyph, ex + offsets[j], hy, line_sp, col);
        }

        // Flags for eighth / shorter notes.
        if let Some((sx, ey)) = stem_end {
            if ev.rhythm.flags > 0 {
                let code = 0xe240 + 2 * (ev.rhythm.flags as u32 - 1) + u32::from(!stem_up);
                music_symbol(
                    p,
                    char::from_u32(code).unwrap(),
                    sx + line_sp * 0.48,
                    ey,
                    line_sp,
                    col,
                );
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
