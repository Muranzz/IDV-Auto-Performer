use super::*;

fn notes_of(p: &ParsedSheet) -> Vec<(i64, i64, Option<char>)> {
    p.notes.iter().map(|n| (n.delay, n.time, n.note)).collect()
}

#[test]
fn default_tempo_and_key() {
    let p = parse_sheet("1", 0);
    // default bpm 80 => 750 ms, base 60 => C5 => Identity V mid 'z'
    assert_eq!(notes_of(&p), vec![(0, 750, Some('z'))]);
    assert_eq!(p.total_beats, 1.0);
    assert_eq!(p.note_count, 1);
    assert_eq!(p.fit_count, 1);
    assert_eq!(p.status_text(), "1 拍 · 1/1 音符 · 100% 适配游戏");
}

#[test]
fn bpm_and_key_markers() {
    let p = parse_sheet("bpm=120\n1=F#\n1 5", 0);
    // 500 ms per beat; F#5 = 66 -> black key 'g'; "5" = 66+7=73 -> '2'
    assert_eq!(
        notes_of(&p),
        vec![(0, 500, Some('g')), (500, 500, Some('2'))]
    );
    assert_eq!(p.note_count, 2);
    assert_eq!(p.fit_count, 2);
}

#[test]
fn bpm_out_of_range_is_ignored() {
    let p = parse_sheet("bpm=20\n1\nbpm=600\n1", 0);
    // both ignored -> 750ms
    assert_eq!(
        notes_of(&p),
        vec![(0, 750, Some('z')), (750, 750, Some('z'))]
    );
}

#[test]
fn duration_markers() {
    // "/" halves, "-" full beat, "." adds half of previous segment
    let p = parse_sheet("1/ 1- 1. 1.. 1/-", 0);
    let times: Vec<i64> = p.notes.iter().map(|n| n.time).collect();
    // beat=750: 1/ => 375; 1- => 750+750=1500; 1. => 750+375=1125; 1.. => 750+375+187.5=1312.5 -> 1312 (ties even)
    // 1/-: "/" run -> 375 (lastBase=375), "-" run -> +750 => 1125
    assert_eq!(times, vec![375, 1500, 1125, 1312, 1125]);
}

#[test]
fn octaves_and_semitones() {
    // +1 => +12: 72 => q ; -1 => -12: 48 => ',' ; 3b => 64-1=63 => 'd' ; 4# => 65+1=66 => 'g'
    let p = parse_sheet("+1 -1 3b 4#", 0);
    let keys: Vec<Option<char>> = p.notes.iter().map(|n| n.note).collect();
    assert_eq!(keys, vec![Some('q'), Some(','), Some('d'), Some('g')]);
}

#[test]
fn zero_is_played_like_original_quirk() {
    let p = parse_sheet("0", 0);
    assert_eq!(notes_of(&p), vec![(0, 750, Some('z'))]);
}

#[test]
fn chord_timing_and_duration() {
    let p = parse_sheet("( 1 3- 5 )", 0);
    // base chord time = max(750, 1500, 750) = 1500
    assert_eq!(
        notes_of(&p),
        vec![
            (0, 1500, Some('z')),
            (0, 1500, Some('c')),
            (0, 1500, Some('b'))
        ]
    );
    assert_eq!(p.total_beats, 2.0);

    let p2 = parse_sheet("( 1 3/ 5 )/", 0);
    // base time = max(750,375,750)=750, then "/" => 375
    assert_eq!(
        notes_of(&p2),
        vec![
            (0, 375, Some('z')),
            (0, 375, Some('c')),
            (0, 375, Some('b'))
        ]
    );
    assert_eq!(p2.total_beats, 0.5);
}

#[test]
fn multiplet_distributes_durations() {
    let p = parse_sheet("{ 1 3 5 }", 0);
    let times: Vec<i64> = p.notes.iter().map(|n| n.time).collect();
    // 1 beat split over 3 equal parts: 250 each, delays 0,250,500
    assert_eq!(times, vec![250, 250, 250]);
    let delays: Vec<i64> = p.notes.iter().map(|n| n.delay).collect();
    assert_eq!(delays, vec![0, 250, 500]);
    assert_eq!(p.total_beats, 1.0);

    let p2 = parse_sheet("{ 1 3/ 5 +1/ +5 }", 0);
    // time weights 1, .5, 1, .5, 1 sum=4 ; mk = 750/4=187.5
    let durs: Vec<f64> = p2.notes.iter().map(|n| n.time as f64).collect();
    assert_eq!(durs, vec![188.0, 94.0, 188.0, 94.0, 188.0]);
}

#[test]
fn arpeggio_delays_and_shortens_notes() {
    let p = parse_sheet("1-- ~3-- ~5--", 0);
    // "--" adds two full beats to the base beat: 750 + 1500 = 2250 ms.
    // ~3--: delay 40, time 2250-40=2210; ~5--: delay 80, time 2250-80=2170
    assert_eq!(
        notes_of(&p),
        vec![
            (0, 2250, Some('z')),
            (40, 2210, Some('c')),
            (80, 2170, Some('b'))
        ]
    );
    // arpeggio notes don't add to total beats (only the first non-arpeggio does)
    assert_eq!(p.total_beats, 3.0);
}

#[test]
fn rollback_rewinds_position() {
    let p = parse_sheet("1 2 3\nrollback=2\n-1 -2", 0);
    // 1@0, 2@750, 3@1500 -> offset 2250; rollback 2 beats (1500) -> 750
    // -1 => 48 ',' @750, -2 => 50 '.' @1500
    let v: Vec<(i64, Option<char>)> = p.notes.iter().map(|n| (n.delay, n.note)).collect();
    assert_eq!(v[0], (0, Some('z')));
    assert_eq!(v[1], (750, Some('x')));
    assert_eq!(v[2], (1500, Some('c')));
    assert_eq!(v[3], (750, Some(',')));
    assert_eq!(v[4], (1500, Some('.')));
    assert_eq!(p.total_beats, 3.);
    assert_eq!(p.duration_ms, 2250);
    let sorted = p.sorted_notes();
    let delays: Vec<i64> = sorted.iter().map(|n| n.delay).collect();
    assert_eq!(delays, vec![0, 750, 750, 1500, 1500]);
}

#[test]
fn rollback_beyond_start_resets_to_zero() {
    let p = parse_sheet("1\nrollback=999\n2", 0);
    // `else` branch: Offset := 0 and note_delay := 0
    assert_eq!(notes_of(&p), vec![(0, 750, Some('z')), (0, 750, Some('x'))]);
}

#[test]
fn chords_do_not_span_lines() {
    let p = parse_sheet("( 1\n2 )", 0);
    // line 2 resets chord state: the unclosed chord is dropped, ")" does
    // nothing, so only the normal note "2" at position 0 is emitted.
    assert_eq!(notes_of(&p), vec![(0, 750, Some('x'))]);
    assert_eq!(p.total_beats, 1.0);
}

#[test]
fn timeline_matches_notes_and_instrument() {
    let p = parse_sheet("bpm=120\n1 2", 7);
    assert_eq!(p.timeline.map.get(&0).unwrap()[0], MidiEvent::Instrument(7));
    assert!(p
        .timeline
        .map
        .get(&0)
        .unwrap()
        .contains(&MidiEvent::NoteOn {
            index: 60,
            velocity: 50
        }));
    assert!(p
        .timeline
        .map
        .get(&500)
        .unwrap()
        .contains(&MidiEvent::NoteOff {
            index: 60,
            velocity: 50
        }));
    assert!(p
        .timeline
        .map
        .get(&500)
        .unwrap()
        .contains(&MidiEvent::NoteOn {
            index: 62,
            velocity: 50
        }));
    assert!(p
        .timeline
        .map
        .get(&1000)
        .unwrap()
        .contains(&MidiEvent::NoteOff {
            index: 62,
            velocity: 50
        }));
}

#[test]
fn midi_data_parses() {
    let d = midi_data();
    assert_eq!(d.instruments.len(), 128);
    // Index integrity: removing from dropdown must never shift GM program indices.
    assert_eq!(d.instruments[125], "126.Helicopter|直升机");
    assert_eq!(d.instruments[127], "128.Gunshot|枪声");
    assert_eq!(d.instruments[0], "001.Acoustic Grand Piano|平台钢琴");
    let choices: Vec<_> = selectable_instruments().collect();
    assert_eq!(choices.len(), 128);
    for (idx, label) in choices {
        assert_eq!(label, d.instruments[idx]);
        assert!(label.starts_with(&format!("{:03}.", idx + 1)));
    }
    assert_eq!(note_base_for_key("C"), Some(60));
    assert_eq!(note_base_for_key("F#"), Some(66));
    assert_eq!(note_base_for_key("F5#"), Some(66));
    assert_eq!(note_base_for_key("C5"), Some(60));
    assert_eq!(note_base_for_key("C6"), Some(72));
    // Original quirk: the lookup is case-sensitive and the last NoteData
    // line ("71 B") has no trailing whitespace, so these never match.
    assert_eq!(note_base_for_key("c"), None);
    assert_eq!(note_base_for_key("b"), None);
    assert_eq!(note_base_for_key("B"), None);
    // "Bb" never reaches the lookup (the marker regex captures only "B"),
    // but the raw table lookup would find the "70 Bb" line.
    assert_eq!(note_base_for_key("Bb"), Some(70));
}

#[test]
fn lowercase_or_last_line_key_markers_do_not_change_base() {
    // base stays 60 (C) instead of becoming B5=71 or failing loudly
    let p = parse_sheet("1=B\n1\n1=b\n2", 0);
    let keys: Vec<Option<char>> = p.notes.iter().map(|n| n.note).collect();
    assert_eq!(keys, vec![Some('z'), Some('x')]);
}

#[test]
fn sharp_and_flat_map_directly_inside_chords_and_multiplets() {
    let sheet = "( 1# 5 ) { 3b 5 }";
    let p = parse_sheet(sheet, 0);
    assert_eq!(
        p.notes.iter().map(|n| n.note).collect::<Vec<_>>(),
        vec![Some('s'), Some('b'), Some('d'), Some('b')]
    );
    assert_eq!(p.fit_count, 4);
    assert_eq!(p.note_count, 4);
}

#[test]
fn identityv_layout_covers_all_36_keys() {
    // Every MIDI pitch in 48–83 maps to exactly one key.
    for note in 48..=83 {
        assert!(idv_key(note).is_some(), "missing key for MIDI {note}");
    }
    assert_eq!(idv_key(47), None);
    assert_eq!(idv_key(84), None);

    // Default 1=C, base 60 (C4). Low octave: degrees 1..7 with sharps.
    let low = parse_sheet("-1 -1# -2 -2# -3 -4 -4# -5 -5# -6 -6# -7", 0);
    assert_eq!(
        low.notes.iter().map(|n| n.note).collect::<Vec<_>>(),
        vec![
            Some(','),
            Some('l'),
            Some('.'),
            Some(';'),
            Some('/'),
            Some('i'),
            Some('9'),
            Some('o'),
            Some('0'),
            Some('p'),
            Some('-'),
            Some('['),
        ]
    );
    // Mid octave: Z X C V B N M, black keys S D G H J.
    let mid = parse_sheet("1 1# 2 2# 3 4 4# 5 5# 6 6# 7", 0);
    assert_eq!(
        mid.notes.iter().map(|n| n.note).collect::<Vec<_>>(),
        vec![
            Some('z'),
            Some('s'),
            Some('x'),
            Some('d'),
            Some('c'),
            Some('v'),
            Some('g'),
            Some('b'),
            Some('h'),
            Some('n'),
            Some('j'),
            Some('m'),
        ]
    );
    // High octave: Q W E R T Y U, black keys 2 3 5 6 7.
    let high = parse_sheet("+1 +1# +2 +2# +3 +4 +4# +5 +5# +6 +6# +7", 0);
    assert_eq!(
        high.notes.iter().map(|n| n.note).collect::<Vec<_>>(),
        vec![
            Some('q'),
            Some('2'),
            Some('w'),
            Some('3'),
            Some('e'),
            Some('r'),
            Some('5'),
            Some('t'),
            Some('6'),
            Some('y'),
            Some('7'),
            Some('u'),
        ]
    );
    // All 36 pitches fit.
    assert_eq!(low.fit_count + mid.fit_count + high.fit_count, 36);
    assert_eq!(low.note_count + mid.note_count + high.note_count, 36);
    // Flats resolve directly to the same black keys (e.g. 2b = C#4 -> S).
    let flats = parse_sheet("2b 3b 5b 6b 7b", 0);
    assert_eq!(
        flats.notes.iter().map(|n| n.note).collect::<Vec<_>>(),
        vec![Some('s'), Some('d'), Some('g'), Some('h'), Some('j')]
    );
}

#[test]
fn out_of_range_notes_are_unmapped_and_not_counted() {
    // ++1 = MIDI 84 (above B5=83); ---1 = MIDI 24 (below C3=48).
    let high = parse_sheet("++1", 0);
    assert_eq!(high.notes[0].note, None);
    assert_eq!(high.fit_count, 0);
    let low = parse_sheet("---1", 0);
    assert_eq!(low.notes[0].note, None);
    assert_eq!(low.fit_count, 0);
}

#[test]
fn excessive_octave_markers_do_not_wrap_midi_pitch() {
    assert_eq!(midi_note_byte(60), Some(60));
    assert_eq!(midi_note_byte(127), Some(127));
    assert_eq!(midi_note_byte(128), None);
    assert_eq!(midi_note_byte(-1), None);

    // Six '+' markers => 60 + 72 = 132 (>127, previously wrapped to 132-256).
    let high = parse_sheet("++++++1 1", 0);
    assert_eq!(high.note_count, 1);
    assert_eq!(
        high.notes,
        vec![PlayNote {
            delay: 750,
            time: 750,
            note: Some('z'),
        }]
    );
    assert!(high.timeline.map.values().flatten().all(|ev| match ev {
        MidiEvent::NoteOn { index, .. } => *index == 60,
        _ => true,
    }));

    // Excessive '+' markers inside chords / multiplets must not wrap either.
    let chord = parse_sheet("( ++++++1 1 )", 0);
    assert_eq!(chord.note_count, 1);
    assert_eq!(
        chord.notes,
        vec![PlayNote {
            delay: 0,
            time: 750,
            note: Some('z'),
        }]
    );

    let multiplet = parse_sheet("{ ++++++1 1 }", 0);
    assert_eq!(multiplet.note_count, 1);
    assert_eq!(multiplet.notes.len(), 2);
    assert_eq!(multiplet.notes[0].note, None);
    assert_eq!(multiplet.notes[1].note, Some('z'));
    assert!(multiplet
        .timeline
        .map
        .values()
        .flatten()
        .all(|ev| match ev {
            MidiEvent::NoteOn { index, .. } => *index == 60,
            _ => true,
        }));
}

#[test]
fn fit_count_matches_directly_mapped_notes() {
    // -1b = MIDI 47: below the 36-key range, unmapped.
    let p = parse_sheet("-1b", 0);
    assert_eq!(p.notes[0].note, None);
    assert_eq!(p.note_count, 1);
    assert_eq!(p.fit_count, 0);

    // 1# = C#4 (61) maps directly to the black key 's'.
    let sharp = parse_sheet("1#", 0);
    assert_eq!(sharp.notes[0].note, Some('s'));
    assert_eq!(sharp.fit_count, 1);

    // Same rule applies inside a chord.
    let chord = parse_sheet("( -1b 1# )", 0);
    assert_eq!(
        chord.notes.iter().map(|n| n.note).collect::<Vec<_>>(),
        vec![None, Some('s')]
    );
    assert_eq!(chord.note_count, 2);
    assert_eq!(chord.fit_count, 1);
}

#[test]
fn number_formatting_matches_ahk() {
    assert_eq!(ahk_num(750.0, 2), "750");
    assert_eq!(ahk_num(3.5, 2), "3.5");
    assert_eq!(ahk_num(2.0 / 3.0 * 100.0, 2), "66.67");
    assert_eq!(ahk_num(1312.5, 0), "1312"); // banker's rounding
    assert_eq!(ahk_num(1313.5, 0), "1314");
}
