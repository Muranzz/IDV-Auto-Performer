//! Pure timeline helpers shared by the auto-player and the MIDI preview engine.
//!
//! This module deliberately contains **no** Win32 / window / MIDI hardware calls:
//! both engines and the UI can reuse the same logic, and every function below
//! can be exercised by plain unit tests without a game window or a MIDI device.
//!
//! All timestamps are source-timeline milliseconds (the same rounded
//! millisecond values stored on [`PlayNote`] and [`Timeline`](crate::domain::score::Timeline)).

use crate::domain::score::{PlayNote, IDV_BLACK_KEYS, IDV_WHITE_KEYS};

/// Slowest selectable playback speed multiplier.
pub const MIN_SPEED: f32 = 0.25;
/// Fastest selectable playback speed multiplier.
pub const MAX_SPEED: f32 = 4.0;
/// Speed multiplier choices offered by the practice UI.
pub const SPEED_PRESETS: [f32; 6] = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0];

/// Clamp a requested speed multiplier into the supported range.
///
/// Non-finite values (`NaN`, infinity) and non-positive values fall back to
/// `1.0` (normal speed).
pub fn normalize_speed(speed: f32) -> f32 {
    if !speed.is_finite() || speed <= 0.0 {
        return 1.0;
    }
    speed.clamp(MIN_SPEED, MAX_SPEED)
}

/// Total source-timeline duration in milliseconds: the maximum of
/// `delay + time` over all notes. An empty slice returns `0`.
pub fn total_duration_ms(notes: &[PlayNote]) -> i64 {
    notes
        .iter()
        .map(|n| n.delay + n.time)
        .max()
        .unwrap_or(0)
        .max(0)
}

/// Normalize a user-selected practice range against the total duration.
///
/// * `start_ms` / `end_ms` are clamped to `0..=total_ms`;
/// * `end_ms == None` means "the end of the piece";
/// * the resulting range is at least `50 ms` long whenever `total_ms >= 50`
///   (the range is expanded backwards first, then forwards);
/// * when `total_ms < 50` the range is `(0, total_ms.max(1))`.
pub fn normalize_range(total_ms: i64, start_ms: i64, end_ms: Option<i64>) -> (i64, i64) {
    let total = total_ms.max(0);
    if total < 50 {
        return (0, total.max(1));
    }

    let mut start = start_ms.clamp(0, total);
    let mut end = end_ms.unwrap_or(total).clamp(0, total);
    if end <= start {
        end = total;
        start = 0;
    }
    if end - start < 50 {
        // Expand the short window: move the start back first, then the end
        // forward, so a range near the end still keeps the tail playable.
        let deficit = 50 - (end - start);
        let back = deficit.min(start);
        start -= back;
        let rest = deficit - back;
        end = (end + rest).min(total);
        if end - start < 50 {
            start = 0;
            end = total;
        }
    }
    (start, end)
}

/// Progress ratio of `pos_ms` inside `[start_ms, end_ms)`, clamped to
/// `0.0..=1.0`. Returns `0.0` when the range is empty or inverted.
pub fn range_progress(pos_ms: i64, start_ms: i64, end_ms: i64) -> f32 {
    if end_ms <= start_ms {
        return 0.0;
    }
    let p = (pos_ms - start_ms) as f32 / (end_ms - start_ms) as f32;
    p.clamp(0.0, 1.0)
}

/// Format a millisecond duration as `MM:SS` (seconds floored, zero-padded).
/// Negative inputs are treated as `0`.
pub fn format_mm_ss(ms: i64) -> String {
    let total_secs = (ms.max(0) / 1000) as u64;
    let minutes = total_secs / 60;
    let seconds = total_secs % 60;
    format!("{minutes:02}:{seconds:02}")
}

mod clock;
mod cues;
mod options;
pub(crate) use clock::*;
pub(crate) use cues::*;
pub(crate) use options::*;
#[cfg(test)]
mod tests;

#[test]
fn fractional_clock_is_independent_of_tick_size() {
    for speed in SPEED_PRESETS {
        for us in [250, 1000, 1250, 2000, 10000] {
            let mut c = TimelineClock::new(0, 5000, speed, false);
            for _ in 0..1_000_000 / us {
                c.advance_elapsed(std::time::Duration::from_micros(us));
            }
            assert!((c.pos_ms() - (speed * 1000.) as i64).abs() <= 1);
        }
    }
}
