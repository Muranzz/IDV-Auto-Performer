use super::*;
/// Practice playback options (source-timeline milliseconds).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayOptions {
    /// Speed multiplier (`1.0` = normal speed).
    pub speed: f32,
    /// Restart at `start_ms` when the segment end is reached.
    pub loop_enabled: bool,
    /// Segment start / seek position in source milliseconds.
    pub start_ms: i64,
    /// Segment end in source milliseconds; `None` = end of piece.
    pub end_ms: Option<i64>,
}

impl Default for PlayOptions {
    fn default() -> Self {
        Self {
            speed: 1.0,
            loop_enabled: false,
            start_ms: 0,
            end_ms: None,
        }
    }
}

impl PlayOptions {
    /// Clamp the range to `0..=total_ms`, enforce a minimum segment length
    /// and normalize the speed.
    pub fn normalized(&self, total_ms: i64) -> Self {
        let (start, end) = normalize_range(total_ms, self.start_ms, self.end_ms);
        Self {
            speed: normalize_speed(self.speed),
            loop_enabled: self.loop_enabled,
            start_ms: start,
            end_ms: Some(end),
        }
    }
}
