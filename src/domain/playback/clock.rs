use super::*;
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
    pub(super) fn advance(&mut self, ms: i64) -> ClockEvent {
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
