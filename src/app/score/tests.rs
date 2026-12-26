use crate::app::design::{palette, setup_fonts, UiTheme};
use crate::app::score::grid as follow_grid;
use crate::domain::document::format as sheet_io;
use crate::domain::playback as practice;
use crate::domain::score::parse_sheet;
use crate::services::library::builtin::BUILTIN_SHEETS;
use eframe::egui;
use egui::{FontFamily, Rect};

use super::{
    geometry::{staff_geometry, staff_step_y},
    *,
};

#[test]
fn all_score_modes_seek_at_actual_drawn_positions_and_preview_only_attacks() {
    use crate::domain::notation::FollowTextMode::*;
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
    for (mode, stack) in [(Staff, false), (ScoreStyle, false), (ScoreStyle, true)] {
        for width in [380., 840.] {
            let v = crate::domain::notation::layout(&p.score, mode, width, usize::MAX, stack);
            let grid = follow_grid::FollowGrid::new(&v, mode, width, stack);
            let mut found = Vec::new();
            for (i, m) in v.measures.iter().enumerate() {
                let card = &grid.cards[i];
                let rect = card.rect.translate(egui::vec2(10., 30.));
                let mut hits = ScoreTargets::default();
                let _ = ctx.run(egui::RawInput::default(), |ctx| {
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
                        ScoreStyle => {
                            draw_jianpu_measure_card(&paint, &mut hits, rect, m, hl, &t, stack)
                        }
                    }
                });
                assert_eq!(hits.0.len(), m.groups.len());
                for (r, at) in &hits.0 {
                    assert_eq!(hits.at(r.center()), Some(*at));
                    found.push(*at);
                }
            }
            assert_eq!(found, [0, 500, 1000, 1500, 2000, 2333, 2667, 3000]);
        }
    }
}

#[test]
fn staff_cursor_only_recolors_existing_shapes() {
    use crate::domain::notation::{from_score, FollowTextMode::Staff};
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
            assert!(live
                .iter()
                .zip(&idle)
                .all(|(a, b)| a.shape.visual_bounding_rect() == b.shape.visual_bounding_rect()));
            let color = if event.is_rest { t.gold } else { t.accent };
            assert!(live.iter().any(|s|matches!(&s.shape,egui::Shape::Text(text) if text.galley.job.sections.iter().any(|s|s.format.color==color))));
        }
    }
}

#[test]
fn engraved_bounds_dark_light_narrow_and_wide() {
    use crate::domain::notation::FollowTextMode::*;
    let ctx = egui::Context::default();
    setup_fonts(&ctx);
    let p=parse_sheet("meter=4/4\n1=C\n( -1 1 3 +7 )/ ( & -1 4 6 )// -------1/ 1# 1 1. | { 3 4 5 } 1/// 2//// 3// 4// 5/ 6/ 7/",0);
    for theme in [UiTheme::ManorDark, UiTheme::WarmPaper] {
        let t = palette(theme);
        for width in [380., 840.] {
            for (mode, stack) in [(Staff, false), (ScoreStyle, false), (ScoreStyle, true)] {
                let v = crate::domain::notation::layout(&p.score, mode, width, usize::MAX, stack);
                let grid = follow_grid::FollowGrid::new(&v, mode, width, stack);
                for (m, card) in v.measures.iter().zip(&grid.cards) {
                    let r = Rect::from_min_size(egui::pos2(50., 50.), card.rect.size());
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
                                &t,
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
    use crate::domain::notation::{from_score, FollowTextMode::*};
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
