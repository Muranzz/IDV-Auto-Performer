//! Pure timeline helpers shared by the auto-player and the MIDI preview engine.
//!
//! This module deliberately contains **no** Win32 / window / MIDI hardware calls:
//! both engines and the UI can reuse the same logic, and every function below
//! can be exercised by plain unit tests without a game window or a MIDI device.
//!
//! All timestamps are source-timeline milliseconds (the same rounded
//! millisecond values stored on [`PlayNote`] and [`Timeline`](crate::sheet::Timeline)).

use crate::sheet::{PlayNote, IDV_BLACK_KEYS, IDV_WHITE_KEYS};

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

/// 同一按键重奏时从新起音重新计时，预提示独立存在，不覆盖仍按住的键。
#[derive(Default)]
pub struct KeyCues {
    pub held: Vec<char>,
    pub fresh: Vec<char>,
    pub next: Vec<char>,
    pub next_at: Option<i64>,
    pub split_held: bool,
}

impl KeyCues {
    pub fn active(&self, key: char) -> bool {
        self.fresh.contains(&key) || self.held.contains(&key)
    }
}

/// 载入谱面时预计算重复按键的松开间隔。播放期间每键只需一次二分。
#[derive(Default)]
pub struct KeyIndex {
    windows: Vec<(char, Vec<(i64, i64)>)>,
    onsets: Vec<(i64, char)>,
}
impl KeyIndex {
    pub fn new(notes: &[PlayNote]) -> Self {
        let mut index = Self::default();
        let mut sorted = notes.to_vec();
        sorted.sort_by_key(|n| n.delay);
        for n in &sorted {
            if let Some(k) = n.note {
                index.onsets.push((n.delay, k));
            }
        }
        let mut layout: Vec<_> = IDV_WHITE_KEYS
            .iter()
            .chain(IDV_BLACK_KEYS.iter())
            .map(|&(_, k)| k)
            .collect();
        for &(_, k) in &index.onsets {
            if !layout.contains(&k) {
                layout.push(k);
            }
        }
        for key in layout {
            let mut windows = Vec::<(i64, i64)>::new();
            for n in sorted.iter().filter(|n| n.note == Some(key)) {
                let end = n.delay + n.time.max(40);
                if let Some((start, old)) = windows.last_mut() {
                    if *start == n.delay {
                        *old = (*old).max(end);
                        continue;
                    }
                    *old = (*old).min((n.delay - 45).max(*start + 40));
                }
                windows.push((n.delay, end));
            }
            if !windows.is_empty() {
                index.windows.push((key, windows));
            }
        }
        index
    }
    pub fn active(&self, pos: i64) -> Vec<char> {
        self.windows
            .iter()
            .filter_map(|(key, w)| {
                let i = w.partition_point(|x| x.0 <= pos);
                (i > 0 && pos < w[i - 1].1).then_some(*key)
            })
            .collect()
    }
    #[cfg(test)]
    pub fn cues(&self, pos: i64, range: (i64, i64), looping: bool) -> KeyCues {
        self.configured_cues(
            pos,
            range,
            looping,
            1.,
            crate::settings::CueOptions {
                predict: true,
                split_held: true,
                ..Default::default()
            },
        )
    }

    pub fn configured_cues(
        &self,
        pos: i64,
        range: (i64, i64),
        looping: bool,
        speed: f32,
        options: crate::settings::CueOptions,
    ) -> KeyCues {
        let mut cues = KeyCues {
            split_held: options.split_held,
            ..Default::default()
        };
        for (key, w) in &self.windows {
            let i = w.partition_point(|x| x.0 <= pos);
            if i > 0 && pos < w[i - 1].1 {
                if !options.split_held || pos - w[i - 1].0 < options.attack_ms as i64 {
                    cues.fresh.push(*key);
                } else {
                    cues.held.push(*key);
                }
            }
        }
        if !options.predict {
            return cues;
        }
        let next = |from| {
            self.onsets
                .get(self.onsets.partition_point(|x| x.0 < from))
                .map(|n| n.0)
                .filter(|&at| at < range.1)
        };
        cues.next_at = next(pos.saturating_add(1).max(range.0)).or_else(|| {
            if looping {
                next(range.0)
            } else {
                None
            }
        });
        if let Some(at) = cues.next_at {
            // 提前量按实际听到的时间计算，循环时包含段尾和下一轮的前导休止。
            let distance = if at > pos {
                at - pos
            } else {
                (range.1 - pos).max(0) + at - range.0
            };
            if options.lead_ms == 0
                || distance as f32 <= options.lead_ms as f32 * normalize_speed(speed)
            {
                cues.next = self.upcoming(at);
            } else {
                cues.next_at = None;
            }
        }
        cues
    }

    pub fn upcoming(&self, pos: i64) -> Vec<char> {
        let i = self.onsets.partition_point(|x| x.0 < pos);
        let mut out = Vec::new();
        if let Some(&(start, _)) = self.onsets.get(i) {
            for &(_, key) in self.onsets[i..].iter().take_while(|x| x.0 == start) {
                let k = key.to_ascii_uppercase();
                if !out.contains(&k) {
                    out.push(k);
                }
            }
        }
        out
    }
}
#[cfg(test)]
fn active_keys_at(notes: &[PlayNote], pos_ms: i64) -> Vec<char> {
    KeyIndex::new(notes).active(pos_ms)
}

/// 两个播放线程都要在暂停判断前处理范围和定位。一次取走一组完整的更新，
/// 防止读到新起点配旧终点，或用旧范围截断刚提交的定位。
#[derive(Default)]
pub struct PlaybackUpdates(std::sync::Mutex<PendingUpdates>);

#[derive(Default)]
struct PendingUpdates {
    range: Option<(bool, i64, Option<i64>)>,
    seek: Option<i64>,
}

impl PlaybackUpdates {
    pub fn set_loop(&self, enabled: bool, start: i64, end: Option<i64>) {
        self.0.lock().unwrap().range = Some((enabled, start, end));
    }

    pub fn seek(&self, position: i64) {
        self.0.lock().unwrap().seek = Some(position);
    }

    /// 返回 true 时，调用方必须清理旧音并重建播放游标。
    pub fn apply(&self, clock: &mut TimelineClock, total: i64) -> bool {
        let pending = std::mem::take(&mut *self.0.lock().unwrap());
        let old = clock.pos_ms();
        if let Some((enabled, start, end)) = pending.range {
            let (start, end) = normalize_range(total, start, end);
            clock.set_loop(enabled, start, end);
        }
        if let Some(ms) = pending.seek {
            clock.seek_to(ms);
            return true;
        }
        if old != clock.pos_ms() {
            clock.seek_to(clock.pos_ms());
            return true;
        }
        false
    }
}

/// Result of advancing a [`TimelineClock`] by one real-time tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClockEvent {
    /// Still inside the range, keep playing.
    Continue,
    /// Reached the range end with loop enabled; position wrapped to the start.
    Wrapped,
    /// Reached the range end without loop enabled; playback finished.
    Finished,
}

/// Pure virtual-timeline state machine shared by both engines.
///
/// The clock owns the source-timeline position, speed multiplier, loop flag,
/// active range and pause state. Advancing only happens through
/// [`advance_elapsed`](Self::advance_elapsed), so pausing freezes the position and seeking /
/// looping stay reproducible and testable off the real playback threads.
#[derive(Debug, Clone)]
pub struct TimelineClock {
    pos_ms: i64,
    fraction_ms: f64,
    speed: f32,
    loop_enabled: bool,
    start_ms: i64,
    end_ms: i64,
    paused: bool,
}

impl TimelineClock {
    /// Create a clock for `[start_ms, end_ms)` at `speed`.
    ///
    /// Invalid bounds are normalized: the start is clamped to `>= 0`, and the
    /// end is never smaller than the start.
    pub fn new(start_ms: i64, end_ms: i64, speed: f32, loop_enabled: bool) -> Self {
        let start = start_ms.max(0);
        let end = end_ms.max(start);
        Self {
            pos_ms: start,
            fraction_ms: 0.0,
            speed: normalize_speed(speed),
            loop_enabled,
            start_ms: start,
            end_ms: end,
            paused: false,
        }
    }

    /// Current source-timeline position in milliseconds.
    pub fn pos_ms(&self) -> i64 {
        self.pos_ms
    }

    /// Current speed multiplier.
    pub fn speed(&self) -> f32 {
        self.speed
    }

    /// Whether loop mode is enabled.
    #[cfg(test)]
    pub fn is_looping(&self) -> bool {
        self.loop_enabled
    }

    /// Active range start in milliseconds.
    #[allow(dead_code)]
    pub fn start_ms(&self) -> i64 {
        self.start_ms
    }

    /// Whether the clock is frozen (pause).
    #[allow(dead_code)]
    pub fn is_paused(&self) -> bool {
        self.paused
    }

    /// Update the speed multiplier (normalized).
    pub fn set_speed(&mut self, speed: f32) {
        self.speed = normalize_speed(speed);
    }

    /// Update the loop flag and active range immediately.
    ///
    /// The current position is clamped into the new range; when the new range
    /// ends behind the current position, loop mode wraps to the start,
    /// otherwise the position is parked at the end.
    pub fn set_loop(&mut self, enabled: bool, start_ms: i64, end_ms: i64) {
        self.loop_enabled = enabled;
        self.start_ms = start_ms.max(0);
        self.end_ms = end_ms.max(self.start_ms);
        if self.pos_ms < self.start_ms {
            self.pos_ms = self.start_ms;
        }
        if self.pos_ms >= self.end_ms {
            self.pos_ms = if enabled { self.start_ms } else { self.end_ms };
        }
    }

    /// Freeze / resume the clock. A frozen clock keeps its position.
    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }

    /// Jump to `ms` inside the active range (clamped).
    pub fn seek_to(&mut self, ms: i64) {
        let lower = self.start_ms;
        let upper = self.end_ms.max(self.start_ms);
        self.fraction_ms = 0.0;
        self.pos_ms = ms.clamp(lower, upper).max(0);
    }

    #[cfg(test)]
    fn advance(&mut self, ms: i64) -> ClockEvent {
        self.advance_elapsed(std::time::Duration::from_millis(ms.max(0) as u64))
    }

    /// 保留每次调度和变速带来的小数余量，仅在对外查询时使用整毫秒。
    pub fn advance_elapsed(&mut self, elapsed: std::time::Duration) -> ClockEvent {
        if self.paused {
            return ClockEvent::Continue;
        }
        let dt = self.fraction_ms + elapsed.as_secs_f64() * 1000.0 * self.speed as f64;
        let whole = dt.floor();
        self.fraction_ms = dt - whole;
        self.pos_ms = self.pos_ms.saturating_add(whole as i64);
        if self.pos_ms >= self.end_ms {
            if self.loop_enabled {
                self.pos_ms = self.start_ms
                    + (self.pos_ms - self.start_ms) % (self.end_ms - self.start_ms).max(1);
                ClockEvent::Wrapped
            } else {
                self.pos_ms = self.end_ms;
                ClockEvent::Finished
            }
        } else {
            ClockEvent::Continue
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sheet::PlayNote;

    fn note(delay: i64, time: i64, note: Option<char>) -> PlayNote {
        PlayNote { delay, time, note }
    }

    #[test]
    fn cue_distinguishes_retrigger_tie_rest_and_section_wrap() {
        let parsed = crate::sheet::parse_sheet("bpm=120\n1 ( & 1 3 ) & 1 -------1 1", 0);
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
        let opts = crate::settings::CueOptions {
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
        let mut opts = crate::settings::CueOptions {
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
}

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
