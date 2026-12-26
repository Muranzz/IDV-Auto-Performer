use super::*;
use crate::domain::score::parse_sheet;

#[test]
fn rests_inline_headers_tail_and_legacy_zero() {
    let p = parse_sheet("bpm=120 1 -------1 3 -------1", 0);
    assert_eq!(p.duration_ms, 2000);
    assert_eq!(p.note_count, 2);
    for mode in [FollowTextMode::Staff, FollowTextMode::ScoreStyle] {
        let v = from_score(&p.score, mode, 640., usize::MAX);
        for ms in [500, 750, 999, 1500, 1999] {
            let (_, span, rest) = v.follow_at(ms);
            assert!(rest && span.is_some());
        }
        assert!(!v.follow_at(1000).2);
        assert!(v.follow_at(2000).1.is_none());
        assert!(v.measures[0].text.contains('0'));
    }
    assert_eq!(parse_sheet("0", 0).note_count, 1);
}
#[test]
fn tempo_lines_keep_measure_and_compound_lengths_split_only_for_display() {
    let p = parse_sheet("meter=3/4\nbpm=120\n1#\nbpm=60\n1 2- 3//-////", 0);
    let st = from_score(&p.score, FollowTextMode::Staff, 900., usize::MAX);
    assert_eq!(st.measures.len(), 1);
    assert_eq!(st.measures[0].staff_bar_fracs.len(), 1);
    let notes: Vec<_> = st.measures.iter().flat_map(|m| &m.staff_events).collect();
    assert_eq!(
        notes.iter().map(|e| e.bar).collect::<Vec<_>>(),
        [1, 1, 1, 2, 2, 2]
    );
    assert_eq!(notes[1].heads[0].accidental, 2);
    assert!(notes[3].heads[0].tied && notes[5].heads[0].tied);
    assert_eq!((notes[4].rhythm.flags, notes[5].rhythm.flags), (2, 4));
    assert_eq!(p.notes.len(), 4);
    assert_eq!(p.notes[2].time, 2000);
    let jp = from_score(&p.score, FollowTextMode::ScoreStyle, 900., usize::MAX);
    assert_eq!(jp.measures.len(), 1);
    assert_eq!(jp.measures[0].text.matches('|').count(), 2);
    assert_eq!(jp.measures[0].raw_source, "1# 1 2- 3//-////");
}

#[test]
fn dense_tempo_changes_preserve_layout_and_follow_times() {
    let dense = parse_sheet(
        &format!("meter=4/4\n{}", "bpm=120\n1/\nbpm=60\n& 1/\n".repeat(16)),
        0,
    );
    let plain = parse_sheet(&format!("meter=4/4\n{}", "1 ".repeat(16)), 0);
    assert_eq!(dense.note_count, 16);
    assert_eq!(dense.duration_ms, 12000);
    for mode in [FollowTextMode::Staff, FollowTextMode::ScoreStyle] {
        for width in [380., 1200.] {
            let v = from_score(&dense.score, mode, width, usize::MAX);
            let reference = from_score(&plain.score, mode, width, usize::MAX);
            assert_eq!(v.texts(), reference.texts());
            assert_eq!(v.index.len(), 16);
            assert_eq!(v.measures[0].groups[0].end_ms, 750.);
            for (card, m) in v.measures.iter().enumerate() {
                for g in &m.groups {
                    let expected = (card, Some((g.tok_start, g.tok_end)), false);
                    assert_eq!(v.follow_at(g.start_ms as i64), expected);
                    assert_eq!(v.follow_at(g.end_ms as i64 - 1), expected);
                }
            }
        }
    }
}

#[test]
fn tempo_fragments_merge_only_complete_sustains() {
    let src="meter=4/4\nbpm=120\n( 1 3 )/\nbpm=60\n( & 1 & 3 )/\nbpm=90\n( & 1 3 )/\nbpm=110\n( & 1 3 )/ |";
    let p = parse_sheet(src, 0);
    let st = from_score(&p.score, FollowTextMode::Staff, 720., 10);
    assert_eq!(st.measures[0].groups.len(), 3);
    assert_eq!(st.measures[0].groups[0].end_ms, 750.);
    assert_eq!(st.measures[0].staff_events[0].dur_beats, 1.);
    assert!(st.measures[0].raw_source.contains("( & 1 & 3 )/"));
    assert_eq!(p.note_count, 4);
    let v = build_score_preview(
        "meter=4/4\n-------1/\nbpm=110\n-------1/\nbpm=90\n1/\nbpm=100\n1/ |",
        FollowTextMode::ScoreStyle,
        5,
    );
    assert_eq!(v.measures[0].text, "0 1 1 |");
}

#[test]
fn tempo_continuations_preserve_bars_and_manual_breaks() {
    let src = "1\nbpm=80\n2 |\nbpm=85\n3\n4\nbpm=90\n1=G\n5\nbpm=95\nmeter=3/4\n6\nbpm=100\nrollback=1\n7";
    for mode in [FollowTextMode::Staff, FollowTextMode::ScoreStyle] {
        let v = build_score_preview(src, mode, 20);
        assert_eq!(v.measures.len(), 5);
        assert_eq!(v.measures[0].raw_source, "1 2 | 3");
        assert_eq!(v.measures[1].raw_source, "4");
        assert_eq!(v.measures[2].staff_key_label, "1=G");
        assert_eq!(v.measures[3].meter, Some((3, 4)));
        assert_eq!(v.measures[4].raw_source, "7");
    }
}
#[test]
fn duration_signs_and_tonal_state() {
    let p = parse_sheet("1=C\n( 1 3 5 )/ ( 1 3 5 ). 1. 2/// 3////", 0);
    let jp = from_score(&p.score, FollowTextMode::ScoreStyle, 1200., usize::MAX);
    let m = &jp.measures[0];
    assert_eq!(m.text, "( 1 3 5 ) ( 1 3 5 ) . 1. 2 3");
    assert_eq!(
        m.groups
            .iter()
            .map(|g| m.jp_under[g.tok_start])
            .collect::<Vec<_>>(),
        vec![1, 0, 0, 3, 4]
    );
    let st = from_score(&p.score, FollowTextMode::Staff, 1200., usize::MAX);
    let e = &st.measures[0].staff_events;
    assert_eq!(
        (
            e[1].rhythm.dots,
            e[2].rhythm.dots,
            e[3].rhythm.flags,
            e[4].rhythm.flags
        ),
        (1, 1, 3, 4)
    );
    let st = build_score_preview("1=C\n1# 1 1# | 1 ( 1 1# )", FollowTextMode::Staff, 5);
    let e = &st.measures[0].staff_events;
    assert_eq!((e[1].heads[0].accidental, e[3].heads[0].accidental), (2, 0));
    assert_eq!(e[4].heads.len(), 2);
}
#[test]
fn all_modes_reach_long_score_tail_and_keep_tuplets_whole() {
    for lines in [500, 2_000] {
        let p = parse_sheet(&"1 2 3 4 | 5 6 7 1 |\n".repeat(lines), 0);
        for mode in [FollowTextMode::Staff, FollowTextMode::ScoreStyle] {
            let v = from_score(&p.score, mode, 620., usize::MAX);
            let (i, s, _) = v.follow_at(p.duration_ms - 1);
            assert_eq!(i + 1, v.measures.len());
            assert!(s.is_some());
            assert!(i >= 240);
            assert_eq!(v.index.len(), lines * 8);
            assert!(v.follow_at(p.duration_ms).1.is_none());
            assert_eq!(v.follow_at(0).0, 0);
        }
    }
    let st = build_score_preview("1 2 3 4 5 6 7 1/ { 2 3 4 } 5", FollowTextMode::Staff, 10);
    assert_eq!(st.measures[1].staff_events[0].tuplet, Some((0, 3)));
}

fn sim_and_real_match(content: &str) {
    let p = parse_sheet(content, 0);
    let real: Vec<(i64, Option<char>)> = p.notes.iter().map(|n| (n.delay, n.note)).collect();
    assert_eq!(
        p.score
            .events
            .iter()
            .flat_map(|e| e.notes.iter().filter_map(move |n| {
                if n.nt.tied
                    || (e.kind != EventKind::MpItem
                        && crate::domain::score::midi_note_byte(n.tune).is_none())
                {
                    None
                } else {
                    Some((e.start_ms.round_ties_even() as i64, idv_key(n.tune)))
                }
            }))
            .collect::<Vec<_>>(),
        real,
        "score notes diverged from parse_sheet for:\n{content}"
    );
}

#[test]
fn metadata_lines_produce_no_cards_and_short_noise_joins_bar() {
    let src = "Title: 测试谱\n1=C\nbpm=120\n# 注释行\n| 1 2 3 4 | ( 1 -3 5 ) 2 |\n";
    // ScoreStyle groups complete bars into 4-bar phrase rows: 2 bars => 1 jianpu card.
    let p = build_score_preview(src, FollowTextMode::ScoreStyle, 60);
    assert_eq!(
        p.measures.len(),
        1,
        "2 bars fit one 4-bar jianpu phrase card"
    );
    assert!(p.measures[0].raw_source.contains("1 2 3 4"));
    assert!(p.measures[0].raw_source.contains("( 1 -3 5 )"));
    assert!(
        p.measures[0].text.contains('|'),
        "explicit bar separator shown"
    );
    let q = build_score_preview("1 2 #1 3 4\n", FollowTextMode::ScoreStyle, 60);
    assert_eq!(q.measures.len(), 1, "short no-bar line fits one jianpu row");
}

#[test]
fn shared_score_events_match_playback_across_syntax() {
    let samples = [
        "( 1 3 5 ) ( 2 4 6 ) 5/ 3//",
        "1=C\n( 1 3 5 ) -6#------- | ~1 ~3 ~5 | { 1 2 3 } 0 0-",
        "bpm=120 1=F#\n(1/ -4/ )// (135) 7\n( 2 b4 6 )/ | +1 -1 0 |",
        "1=A\n~2 ~4 ~7 | ( +3 #4 -6 )- 0/ | 1 -1 +2 -7b",
        "( 1 2 3\n未闭合 { 5 6 7\n下一行 1 2 3",
        "{ 1 3 5 7 }/ 0 ( 4 6 1 ) . 12345678901234567890",
    ];
    for s in samples {
        sim_and_real_match(s);
    }
}

#[test]
fn bracket_groups_never_split_across_measures() {
    let text = "( 1 3 5 ) ( 2 4 6 ) ( 3 5 7 ) ( 1 4 6 ) | ( 2 3 5 ) ( 4 5 7 ) |";
    for mode in [FollowTextMode::Staff, FollowTextMode::ScoreStyle] {
        let prev = build_score_preview(text, mode, 240);
        assert!(!prev.measures.is_empty());
        for m in &prev.measures {
            assert_eq!(
                m.text.matches('(').count(),
                m.text.matches(')').count(),
                "unbalanced parens in {:?} card: {}",
                mode,
                m.text
            );
            for g in &m.groups {
                let toks: Vec<&str> = m.text.split_whitespace().collect();
                assert_ne!(toks[g.tok_start], "{");
                assert_ne!(toks[g.tok_end], "}");
            }
        }
        if mode == FollowTextMode::ScoreStyle {
            for m in &prev.measures {
                let toks: Vec<_> = m.text.split_whitespace().collect();
                for g in &m.groups {
                    let slice = &toks[g.tok_start..=g.tok_end];
                    assert_eq!(
                        slice.iter().filter(|t| **t == "(").count(),
                        slice.iter().filter(|t| **t == ")").count()
                    );
                }
            }
        }
    }

    let prev_bar = build_score_preview("( 1 3 5 ) 2 | 3", FollowTextMode::ScoreStyle, 240);
    assert_eq!(
        prev_bar.measures.len(),
        1,
        "2 bars group into 1 jianpu phrase card"
    );
    assert_eq!(prev_bar.measures[0].text, "( 1 3 5 ) 2 | 3 |");
    // Jianpu octave dots and underline metadata replace +/- octave prefixes and / slashes.
    let p = build_score_preview("1=C\n-6#- 2 | ~4 +5", FollowTextMode::ScoreStyle, 240);
    let m0 = &p.measures[0];
    let toks: Vec<&str> = m0.text.split_whitespace().collect();
    assert_eq!(
        toks[m0.groups[0].tok_start], "#6",
        "accidental prefix before digit: {:?}",
        toks
    );
    assert_eq!(
        m0.jp_dn_dots[m0.groups[0].tok_start], 1,
        "low octave dot below"
    );
    assert!(
        m0.groups[0].tok_end > m0.groups[0].tok_start,
        "extension dash included in span"
    );
    // Second bar's +5 is in some card with 1 up-dot.
    let up_dot_ok = p
        .measures
        .iter()
        .any(|m| m.jp_up_dots.iter().any(|&d| d == 1));
    assert!(up_dot_ok, "high octave +5 draws one octave dot above");
    // Multi-bar line with 9 bars => ceil(9/4) = 3 jianpu cards.
    let nine_bars = "1 2 3 4 | ".repeat(9);
    let sc9 = build_score_preview(&nine_bars, FollowTextMode::ScoreStyle, 240);
    assert_eq!(sc9.measures.len(), 3, "9 bars -> 4 + 4 + 1 jianpu cards");
    let k9 = build_score_preview(&nine_bars, FollowTextMode::Staff, 2);
    assert_eq!(k9.measures.len(), 2, "max_measures respected");
}

#[test]
fn both_modes_render_staff_and_score_style() {
    let src = "1=C\n( 1 3 5 ) -1// 0 ~2 +4# -6b-";
    let st = build_score_preview(src, FollowTextMode::Staff, 10);
    let sc = build_score_preview(src, FollowTextMode::ScoreStyle, 10);

    assert!(st
        .measures
        .iter()
        .any(|m| m.staff_events.iter().any(|e| e.heads.len() == 3)));
    assert!(st.measures.iter().all(|m| m.staff_key_sig == 0));
    assert!(st
        .measures
        .iter()
        .any(|m| m.staff_events.iter().any(|e| e.is_rest)));

    // ScoreStyle: clean jianpu labels (no '/' or '+' octave text), vector underline/dot data.
    let sc_txt = sc.texts().join(" ");
    assert!(sc_txt.contains("( 1 3 5 )"), "jianpu chord: {sc_txt}");
    assert!(!sc_txt.contains('~'));
    assert!(
        !sc_txt.contains('/'),
        "slashes replaced by underline bars: {sc_txt}"
    );
    assert!(
        !sc_txt.contains('+'),
        "octave prefixes replaced by dots: {sc_txt}"
    );
    let has_eighth_low_dot = sc.measures.iter().any(|m| {
        let toks: Vec<&str> = m.text.split_whitespace().collect();
        m.groups.iter().any(|g| {
            (g.tok_start..=g.tok_end).any(|ti| {
                toks.get(ti) == Some(&"1") && m.jp_under[ti] >= 2 && m.jp_dn_dots[ti] == 1
            })
        })
    });
    assert!(
        has_eighth_low_dot,
        "-1// renders 2 underlines and 1 low dot: {sc_txt}"
    );
    let has_sharp_high = sc.measures.iter().any(|m| {
        m.groups.iter().any(|g| {
            let toks: Vec<&str> = m.text.split_whitespace().collect();
            (g.tok_start..=g.tok_end).any(|ti| toks.get(ti) == Some(&"#4") && m.jp_up_dots[ti] == 1)
        })
    });
    assert!(has_sharp_high, "+4# renders #4 with 1 high dot: {sc_txt}");
    // Source grammar is suffix accidental (`4#`, `7b`) -> rendered label uses
    // conventional jianpu prefix (`#4`, `b7`), with duration underline bars.
    let suf = build_score_preview("1=C\n| 4#/ 7b// |", FollowTextMode::ScoreStyle, 5);
    let mt = &suf.measures[0];
    let stoks: Vec<&str> = mt.text.split_whitespace().collect();
    assert_eq!(stoks[mt.groups[0].tok_start], "#4", "suffix 4# -> label #4");
    assert_eq!(
        mt.jp_under[mt.groups[0].tok_start], 1,
        "4#/ has one underline bar"
    );
    assert_eq!(stoks[mt.groups[1].tok_start], "b7", "suffix 7b -> label b7");
    assert_eq!(
        mt.jp_under[mt.groups[1].tok_start], 2,
        "7b// has two underline bars"
    );
}

#[test]
fn chord_lights_as_group_while_arpeggio_and_multiplet_step_one_by_one() {
    let src = "( 1 3 5 ) ~1 ~3 ~5 { 2 4 6 }";
    let prev = build_score_preview(src, FollowTextMode::ScoreStyle, 20);
    assert_eq!(
        prev.measures.len(),
        1,
        "short no-bar line fits one jianpu card"
    );
    let m = &prev.measures[0];
    let g0 = &m.groups[0];
    assert_eq!((g0.tok_start, g0.tok_end), (0, 4));
    assert!(!g0.is_rest);

    let (mi, s0, _) = prev.follow_at((g0.start_ms as i64) + 5);
    assert_eq!(mi, 0);
    assert_eq!(s0, Some((0, 4)));

    for g in &m.groups[1..] {
        assert_eq!(
            g.tok_end - g.tok_start,
            0,
            "sequential run item must be single token"
        );
        let (mmi, span, _) = prev.follow_at(g.start_ms as i64 + 1);
        assert_eq!(mmi, 0);
        assert_eq!(span, Some((g.tok_start, g.tok_end)));
    }
    let mut all: Vec<usize> = Vec::new();
    for g in &m.groups {
        for t in g.tok_start..=g.tok_end {
            all.push(t);
        }
    }
    let toks: Vec<&str> = m.text.split_whitespace().collect();
    for &t in &all {
        assert_ne!(toks[t], "{");
        assert_ne!(toks[t], "}");
    }
}

#[test]
fn rest_advances_position_with_rest_flag() {
    let src = "1 0 2";
    let prev = build_score_preview(src, FollowTextMode::ScoreStyle, 5);
    assert_eq!(prev.measures.len(), 1);
    let m0 = &prev.measures[0];
    assert_eq!(m0.text, "1 0 2");
    assert_eq!(m0.groups.len(), 3);
    assert!(m0.groups[1].is_rest);
    assert!(!m0.groups[0].is_rest);
    let mid_rest = ((m0.groups[1].start_ms + m0.groups[1].end_ms) * 0.5) as i64;
    let (mi, span, is_rest) = prev.follow_at(mid_rest);
    assert_eq!(
        (mi, span, is_rest),
        (0, Some((1, 1)), true),
        "cursor inside rest window carries is_rest"
    );

    assert_eq!(
        prev.follow_at(m0.groups[2].start_ms as i64),
        (0, Some((2, 2)), false)
    );
}

#[test]
fn staff_is_default_mode_and_ini_roundtrips() {
    assert_eq!(FollowTextMode::default(), FollowTextMode::Staff);
    assert_eq!(FOLLOW_MODE_LABELS, ["五线谱", "简谱"]);
    assert_eq!(FollowTextMode::from_ini("key"), FollowTextMode::Staff);
    assert_eq!(FollowTextMode::from_ini("2"), FollowTextMode::ScoreStyle);
    assert_eq!(FollowTextMode::from_ini("staff"), FollowTextMode::Staff);
    assert_eq!(
        FollowTextMode::from_ini("raw"),
        FollowTextMode::Staff,
        "legacy raw migrates to staff"
    );
    assert_eq!(FollowTextMode::from_ini("unknown"), FollowTextMode::Staff);
    for m in [FollowTextMode::Staff, FollowTextMode::ScoreStyle] {
        assert_eq!(FollowTextMode::from_ini(m.ini_str()), m);
        assert_eq!(FollowTextMode::from_index(m.index()), m);
        assert_eq!(m.label(), FOLLOW_MODE_LABELS[m.index()]);
    }
}

#[test]
fn staff_key_signatures_map_steps_and_accidentals_musically() {
    let c = build_score_preview("1=C\n| 1 2 3 4 |", FollowTextMode::Staff, 10);
    assert_eq!(c.measures.len(), 1);
    let m0 = &c.measures[0];
    assert_eq!(m0.staff_key_sig, 0);
    let steps: Vec<i32> = m0.staff_events.iter().map(|e| e.heads[0].step).collect();
    assert_eq!(steps, vec![-2, -1, 0, 1], "C major 1 2 3 4 steps");
    assert!(m0.staff_events.iter().all(|e| e.heads[0].accidental == 0));

    let g = build_score_preview("1=G\n| 1 2 3 4 5 6 7 7b |", FollowTextMode::Staff, 10);
    assert_eq!(g.measures.len(), 1);
    let mg = &g.measures[0];
    assert_eq!(mg.staff_key_sig, 1, "G major has one sharp in key sig");
    assert_eq!(mg.staff_key_label, "1=G");
    assert_eq!(mg.staff_events.len(), 8);
    let g_steps: Vec<i32> = mg.staff_events.iter().map(|e| e.heads[0].step).collect();
    assert_eq!(
        g_steps,
        vec![2, 3, 4, 5, 6, 7, 8, 8],
        "G major scale G4..F#5 steps"
    );
    assert!(
        mg.staff_events[6].heads[0].accidental == 0,
        "F#5 implied by G key signature"
    );
    assert_eq!(
        mg.staff_events[7].heads[0].accidental, 2,
        "F natural must draw natural sign"
    );

    let f = build_score_preview("1=F\n| 1 2 3 4 5 6 7 |", FollowTextMode::Staff, 10);
    let mf = &f.measures[0];
    assert_eq!(mf.staff_key_sig, -1);
    let f_steps: Vec<i32> = mf.staff_events.iter().map(|e| e.heads[0].step).collect();
    assert_eq!(f_steps, vec![1, 2, 3, 4, 5, 6, 7]);
    assert!(
        mf.staff_events.iter().all(|e| e.heads[0].accidental == 0),
        "Bb4 from key sig, no note accidental"
    );
    let fs = build_score_preview("1=F\n| 4# |", FollowTextMode::Staff, 10);
    assert!(fs.measures[0].staff_events[0].heads[0].accidental != 0);

    let follow_src = "bpm=120\n1=G\n( 1 3 5 ) ~2 ~4 { 5 6 7 } 0 1-";
    let prev = build_score_preview(follow_src, FollowTextMode::Staff, 20);
    assert_eq!(prev.measures.len(), 1);
    let mm = &prev.measures[0];
    assert_eq!(
        mm.staff_events[0].heads.len(),
        3,
        "chord is one staff event with 3 heads"
    );
    assert_eq!((mm.groups[0].tok_start, mm.groups[0].tok_end), (0, 0));
    let (mi0, sp0, r0) = prev.follow_at(mm.groups[0].start_ms as i64 + 5);
    assert_eq!((mi0, sp0, r0), (0, Some((0, 0)), false));
    for g in mm.groups.iter().skip(1) {
        let idx = g.tok_start;
        assert_eq!(
            g.tok_end, idx,
            "each sequential item maps to exactly one staff event"
        );
        let (mmi, span, is_rest) = prev.follow_at(((g.start_ms + g.end_ms) * 0.5) as i64);
        assert_eq!(
            (mmi, span, is_rest),
            (mmi.min(0), Some((idx, idx)), mm.staff_events[idx].is_rest)
        );
        assert_eq!(mmi, 0);
    }
}

#[test]
fn both_modes_have_independent_segmentation_but_identical_timeline() {
    // 4 complete 4-beat bars on one source line.
    let src = "bpm=120\n1=G\n| 1 2 3 4 | 5 6 7 1 | ( 1 3 5 )- 5/ 6/ 7 | 0 2/ 3/ 4 |";
    let st = build_score_preview(src, FollowTextMode::Staff, 60);
    let sc = build_score_preview(src, FollowTextMode::ScoreStyle, 60);

    // Independent segment counts: Staff 4 bars @8-beat systems => 2 cards;
    assert_eq!(
        st.measures.len(),
        2,
        "Staff 8-beat systems combine 2 bars per card: {}",
        st.measures.len()
    );
    assert_eq!(
        sc.measures.len(),
        1,
        "ScoreStyle combines 4 bars into one full-width jianpu row"
    );
    assert_ne!(st.measures.len(), sc.measures.len());

    // Staff 1st system spans bars 1-2: exactly one internal barline and slot-centered x positions.
    let s0 = &st.measures[0];
    assert_eq!(
        s0.staff_bar_fracs.len(),
        1,
        "internal barline between two merged bars"
    );
    assert!(
        s0.staff_bar_fracs[0] > 0.35 && s0.staff_bar_fracs[0] < 0.65,
        "barline near 4/8 middle: {}",
        s0.staff_bar_fracs[0]
    );
    for w in s0.staff_events.windows(2) {
        assert!(
            w[1].x_frac > w[0].x_frac,
            "staff x positions strictly increase"
        );
    }

    // ScoreStyle: explicit | separators (4 bars => 4 trailing | tokens), chord whole group in one unit.
    let toks: Vec<&str> = sc.measures[0].text.split_whitespace().collect();
    assert_eq!(
        toks.iter().filter(|t| **t == "|").count(),
        4,
        "4 bar separators: {:?}",
        toks
    );
    assert!(!sc.measures[0].text.contains('/'), "no raw slash durations");
    let chord_grp = sc.measures[0]
        .groups
        .iter()
        .find(|g| toks[g.tok_start] == "(")
        .expect("chord group");
    assert_eq!(
        toks[chord_grp.tok_end], "-",
        "long chord extension dash included in chord span"
    );

    // Crucial invariant: both modes emit the EXACT same ordered timeline events
    // (start_ms and is_rest), and every group lights inside its own card via follow_at.
    let ev_seq = |p: &ScorePreview| {
        let mut v: Vec<(i64, bool, f64)> = p
            .measures
            .iter()
            .flat_map(|m| {
                m.groups
                    .iter()
                    .map(|g| (g.start_ms.round_ties_even() as i64, g.is_rest, g.end_ms))
            })
            .collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    };
    let (es, ec) = (ev_seq(&st), ev_seq(&sc));
    assert_eq!(es, ec, "Staff and ScoreStyle timelines identical");

    for p in [&st, &sc] {
        for m in p.measures.iter() {
            for g in m.groups.iter() {
                if g.end_ms - g.start_ms >= 4.0 {
                    let mid = ((g.start_ms + g.end_ms) * 0.5) as i64;
                    let (fmi, fspan, frest) = p.follow_at(mid);
                    assert_eq!(frest, g.is_rest);
                    assert!(fmi < p.measures.len());
                    let _ = fspan;
                }
            }
        }
    }
    // Verifying each group's own measure index is what follow_at selects.
    for (mi, m) in st.measures.iter().enumerate() {
        for g in &m.groups {
            let pos = (g.start_ms + (g.end_ms - g.start_ms).min(30.0) * 0.5) as i64;
            let (fmi, _, _) = st.follow_at(pos);
            assert_eq!(fmi, mi, "Staff follow_at points to card owning group");
        }
    }
    for (mi, m) in sc.measures.iter().enumerate() {
        for g in &m.groups {
            let pos = (g.start_ms + 2.0) as i64;
            assert_eq!(sc.follow_at(pos).0, mi);
        }
    }
}
