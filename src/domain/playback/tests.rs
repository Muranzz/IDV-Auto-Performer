use super::*;
use crate::domain::score::PlayNote;

fn note(delay: i64, time: i64, note: Option<char>) -> PlayNote {
    PlayNote { delay, time, note }
}

#[test]
fn cue_distinguishes_retrigger_tie_rest_and_section_wrap() {
    let parsed = crate::domain::score::parse_sheet("bpm=120\n1 ( & 1 3 ) & 1 -------1 1", 0);
    let index = KeyIndex::new(&parsed.notes);
    let a = index.cues(0, (0, 2500), false);
    assert!(a.fresh.contains(&'z'));
    assert_eq!((a.next_at, a.next), (Some(500), vec!['C']));
    let b = index.cues(500, (0, 2500), false);
    assert!(b.held.contains(&'z') && b.fresh.contains(&'c'));
    assert_eq!(b.next_at, Some(2000));
    assert!(index.cues(2000, (0, 2500), false).fresh.contains(&'z'));
    assert_eq!(index.cues(1000, (0, 2000), false).next_at, None);
    assert_eq!(index.cues(1000, (0, 2000), true).next_at, Some(0));
    let rest = index.cues(1800, (0, 2500), false);
    assert!(rest.held.is_empty() && rest.fresh.is_empty());
}

#[test]
fn prediction_uses_real_time_and_counts_loop_silence() {
    let index = KeyIndex::new(&[note(100, 550, Some('a')), note(600, 100, Some('s'))]);
    let opts = CueOptions {
        predict: true,
        lead_ms: 250,
        ..Default::default()
    };
    let cues = |pos, speed| index.configured_cues(pos, (0, 1000), true, speed, opts);
    assert_eq!(cues(100, 2.).next, ['S']);
    assert_eq!(cues(349, 1.).next_at, None);
    assert_eq!(cues(350, 1.).next_at, Some(600));
    assert!(cues(474, 0.5).next.is_empty());
    assert_eq!(cues(475, 0.5).next, ['S']);
    assert_eq!(cues(849, 1.).next_at, None);
    assert_eq!(cues(850, 1.).next_at, Some(100));
}

#[test]
fn disabling_prediction_and_held_colors_preserves_current_keys() {
    let index = KeyIndex::new(&[note(0, 600, Some('a')), note(500, 100, Some('s'))]);
    let mut opts = CueOptions {
        predict: false,
        split_held: true,
        attack_ms: 400,
        ..Default::default()
    };
    let cues = |pos, opt| index.configured_cues(pos, (0, 1000), false, 1., opt);
    assert_eq!(cues(399, opts).fresh, ['a']);
    assert_eq!(cues(400, opts).held, ['a']);
    opts.split_held = false;
    let c = cues(400, opts);
    assert!(c.next_at.is_none() && c.next.is_empty() && c.held.is_empty());
    assert_eq!(c.fresh, ['a']);
}

#[test]
fn normalize_speed_rejects_invalid_and_clamps_bounds() {
    assert_eq!(normalize_speed(1.0), 1.0);
    assert_eq!(normalize_speed(0.0), 1.0);
    assert_eq!(normalize_speed(-3.0), 1.0);
    assert_eq!(normalize_speed(f32::NAN), 1.0);
    assert_eq!(normalize_speed(f32::INFINITY), 1.0);
    assert_eq!(normalize_speed(0.1), MIN_SPEED);
    assert_eq!(normalize_speed(10.0), MAX_SPEED);
    assert_eq!(normalize_speed(2.5), 2.5);
}

#[test]
fn total_duration_ms_takes_max_delay_plus_time() {
    assert_eq!(total_duration_ms(&[]), 0);
    let notes = [
        note(0, 750, Some('z')),
        note(750, 500, Some('x')),
        note(1000, 100, Some('c')),
    ];
    assert_eq!(total_duration_ms(&notes), 1250);
    let negative = [note(100, -400, Some('a'))];
    assert_eq!(total_duration_ms(&negative), 0);
}

#[test]
fn normalize_range_clamps_and_pads_short_windows() {
    // Normal range, end defaults to total.
    assert_eq!(normalize_range(1000, 200, Some(600)), (200, 600));
    assert_eq!(normalize_range(1000, 200, None), (200, 1000));
    // Out-of-range bounds clamp.
    assert_eq!(normalize_range(1000, 1200, Some(-50)), (0, 1000));
    // Inverted range resets to the whole piece.
    assert_eq!(normalize_range(1000, 800, Some(200)), (0, 1000));
    // Short window near the end expands backwards.
    assert_eq!(normalize_range(100, 80, Some(100)), (50, 100));
    assert_eq!(normalize_range(60, 55, Some(60)), (10, 60));
    assert_eq!(normalize_range(50, 49, Some(50)), (0, 50));
    // Tiny total: whole window.
    assert_eq!(normalize_range(30, 5, Some(20)), (0, 30));
    assert_eq!(normalize_range(0, 0, None), (0, 1));
}

#[test]
fn range_progress_is_clamped_ratio() {
    assert_eq!(range_progress(200, 200, 600), 0.0);
    assert_eq!(range_progress(400, 200, 600), 0.5);
    assert_eq!(range_progress(600, 200, 600), 1.0);
    assert_eq!(range_progress(650, 200, 600), 1.0);
    assert_eq!(range_progress(100, 200, 600), 0.0);
    assert_eq!(range_progress(100, 600, 200), 0.0);
    assert_eq!(range_progress(100, 100, 100), 0.0);
}

#[test]
fn format_mm_ss_pads_and_floors() {
    assert_eq!(format_mm_ss(0), "00:00");
    assert_eq!(format_mm_ss(65_000), "01:05");
    assert_eq!(format_mm_ss(59_999), "00:59");
    assert_eq!(format_mm_ss(3_600_000), "60:00");
    assert_eq!(format_mm_ss(-1000), "00:00");
}

#[test]
fn active_keys_at_filters_window_and_dedupes() {
    let notes = [
        note(0, 750, Some('z')),
        note(750, 500, Some('x')),
        note(100, 200, Some('c')),
        note(300, 100, None),     // unmapped, skipped
        note(200, 50, Some('z')), // duplicate key inside window
    ];
    // Before the first note.
    assert_eq!(active_keys_at(&notes, -10), Vec::<char>::new());
    // At 150: z (0..750) and c (100..300) are sounding.
    assert_eq!(active_keys_at(&notes, 150), vec!['z', 'c']);
    // At 800: x (750..1250); z ended at 750.
    assert_eq!(active_keys_at(&notes, 800), vec!['x']);
    // Boundary: a note ending exactly at pos_ms is not active.
    assert_eq!(active_keys_at(&notes, 750), vec!['x']);
    // Short note: 40 ms minimum window.
    let short = [note(100, 20, Some('a'))];
    assert_eq!(active_keys_at(&short, 139), vec!['a']);
    assert_eq!(active_keys_at(&short, 140), Vec::<char>::new());
}

#[test]
fn active_keys_at_distinguishes_repeats_and_preserves_long_holds() {
    // Two back-to-back same-key presses [0..400) and [400..800) must have a
    // visible release gap right before 400ms, then light up again.
    let two_taps = [note(0, 400, Some('z')), note(400, 400, Some('z'))];
    assert_eq!(active_keys_at(&two_taps, 0), vec!['z']);
    assert_eq!(active_keys_at(&two_taps, 300), vec!['z']);
    assert_eq!(
        active_keys_at(&two_taps, 360),
        Vec::<char>::new(),
        "release gap before 2nd press"
    );
    assert_eq!(
        active_keys_at(&two_taps, 399),
        Vec::<char>::new(),
        "still released just before 2nd press"
    );
    assert_eq!(
        active_keys_at(&two_taps, 400),
        vec!['z'],
        "2nd press lights up at its onset"
    );
    assert_eq!(active_keys_at(&two_taps, 700), vec!['z']);

    // Long press with no nearby same-key repeat must stay continuously lit
    // (no periodic blinking / state dropouts), even across chord overlaps.
    let long_hold = [
        note(0, 3000, Some('x')),
        note(500, 120, Some('z')),
        note(520, 120, Some('c')),
        note(2000, 100, Some('x')), // repeated key 2s later: cut cleanly before 2000
    ];
    for pos in (0..2100).step_by(7) {
        if (1955..2000).contains(&pos) {
            assert!(
                !active_keys_at(&long_hold, pos).contains(&'x'),
                "expected release dip at {pos}"
            );
        } else {
            assert!(
                active_keys_at(&long_hold, pos).contains(&'x'),
                "unexpected 'x' dropout at {pos}"
            );
        }
    }
    assert_eq!(active_keys_at(&long_hold, 2000), vec!['x']);
    // After the second 100ms tap finishes at 2100, key is released cleanly.
    assert_eq!(active_keys_at(&long_hold, 2100), Vec::<char>::new());

    // Unsorted notes (e.g. cross-line arpeggio rollback) still compute next onsets correctly.
    let unsorted = [note(800, 500, Some('v')), note(0, 800, Some('v'))];
    assert!(!active_keys_at(&unsorted, 770).contains(&'v'));
    assert!(active_keys_at(&unsorted, 800).contains(&'v'));
}
#[test]
fn clock_advances_at_speed_and_finishes_without_loop() {
    let mut clock = TimelineClock::new(0, 1000, 1.0, false);
    assert_eq!(clock.advance(250), ClockEvent::Continue);
    assert_eq!(clock.pos_ms(), 250);
    assert_eq!(clock.advance(800), ClockEvent::Finished);
    assert_eq!(clock.pos_ms(), 1000);
    // Already finished: further ticks stay parked.
    assert_eq!(clock.advance(100), ClockEvent::Finished);
    assert_eq!(clock.pos_ms(), 1000);
}

#[test]
fn clock_speed_multiplies_position_advance() {
    let mut clock = TimelineClock::new(0, 1000, 2.0, false);
    clock.advance(100);
    assert_eq!(clock.pos_ms(), 200);
    clock.set_speed(0.5);
    clock.advance(100);
    assert_eq!(clock.pos_ms(), 250);
}

#[test]
fn clock_pause_freezes_position() {
    let mut clock = TimelineClock::new(0, 1000, 1.0, false);
    clock.set_paused(true);
    assert_eq!(clock.advance(300), ClockEvent::Continue);
    assert_eq!(clock.pos_ms(), 0);
    clock.set_paused(false);
    assert_eq!(clock.advance(300), ClockEvent::Continue);
    assert_eq!(clock.pos_ms(), 300);
}

#[test]
fn clock_seek_clamps_into_range() {
    let mut clock = TimelineClock::new(100, 800, 1.0, false);
    clock.seek_to(50);
    assert_eq!(clock.pos_ms(), 100);
    clock.seek_to(900);
    assert_eq!(clock.pos_ms(), 800);
    clock.seek_to(420);
    assert_eq!(clock.pos_ms(), 420);
}

#[test]
fn clock_loop_wraps_to_start_once_per_tick() {
    let mut clock = TimelineClock::new(100, 300, 1.0, true);
    // Overshoot the end inside a single tick: only one wrap, land on start.
    assert_eq!(clock.advance(10_000), ClockEvent::Wrapped);
    assert_eq!(clock.pos_ms(), 100);
    clock.advance(150);
    assert_eq!(clock.pos_ms(), 250);
    clock.advance(100);
    assert_eq!(clock.pos_ms(), 150); // 保留超出的 50 ms
    assert_eq!(clock.is_looping(), true);
}

#[test]
fn changing_range_repositions_both_cursors_even_while_paused() {
    let updates = PlaybackUpdates::default();
    let mut clock = TimelineClock::new(0, 2000, 1., false);
    clock.set_paused(true);
    updates.set_loop(true, 500, Some(1200));
    assert!(updates.apply(&mut clock, 2000));
    assert_eq!(clock.pos_ms(), 500);
    assert!(!updates.apply(&mut clock, 2000));
    updates.set_loop(true, 100, Some(400));
    assert!(updates.apply(&mut clock, 2000));
    assert_eq!(clock.pos_ms(), 100);
    updates.seek(1600);
    updates.set_loop(false, 0, None);
    assert!(updates.apply(&mut clock, 2000));
    assert_eq!(clock.pos_ms(), 1600);
    assert!(clock.is_paused());
    updates.set_loop(true, 500, Some(1800));
    assert!(!updates.apply(&mut clock, 2000));
    assert_eq!(clock.pos_ms(), 1600);
}

#[test]
fn clock_set_loop_adjusts_position() {
    let mut clock = TimelineClock::new(0, 1000, 1.0, false);
    clock.seek_to(900);
    clock.set_loop(true, 200, 600);
    assert_eq!(clock.pos_ms(), 200); // parked behind the new end -> wrap
    clock.set_loop(false, 0, 500);
    assert_eq!(clock.pos_ms(), 200);
}
