//! 两种谱面共用播放解析器产生的事件。排版只决定视觉分组和位置。
#[cfg(test)]
use crate::domain::score::idv_key;
use crate::domain::score::{EventKind, Score, ScoreEvent};

pub const FOLLOW_MODE_LABELS: [&str; 2] = ["五线谱", "简谱"];

/// 五线谱每行最多八个四分音符，密集小节可以按宽度提前换行。
pub const STAFF_SYSTEM_BEATS: f64 = 8.0;
/// ScoreStyle (jianpu) complete bars grouped into one phrase row card.
pub const JIANPU_BARS_PER_CARD: usize = 4;
/// Target beats for a jianpu segment when a source line has no `|` bar lines.
const JIANPU_NO_BAR_TARGET_BEATS: f64 = 16.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FollowTextMode {
    Staff,
    ScoreStyle,
}

impl Default for FollowTextMode {
    fn default() -> Self {
        Self::Staff
    }
}

impl FollowTextMode {
    pub fn from_ini(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "score" | "jianpu" | "2" => Self::ScoreStyle,
            // Legacy "raw" / unknown values migrate to the new default Staff mode.
            _ => Self::Staff,
        }
    }

    pub fn ini_str(self) -> &'static str {
        match self {
            Self::Staff => "staff",
            Self::ScoreStyle => "score",
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::Staff => 0,
            Self::ScoreStyle => 1,
        }
    }

    pub fn from_index(i: usize) -> Self {
        match i {
            1 => Self::ScoreStyle,
            _ => Self::Staff,
        }
    }

    pub fn label(self) -> &'static str {
        FOLLOW_MODE_LABELS[self.index()]
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Staff => "按调号自动转为五线谱（谱号 / 调号 / 音高）",
            Self::ScoreStyle => "规整数字简谱（八度 / 升降 / 时值）",
        }
    }
}

/// One notehead on a five-line staff.
#[derive(Debug, Clone, PartialEq)]
pub struct StaffHead {
    /// Diatonic steps above treble bottom line E4 (0 = E4 bottom line,
    /// -2 = middle C4 ledger line, 8 = F5 top line).
    pub step: i32,
    /// Accidental to draw relative to key signature: 0 = none (already in key
    /// signature or naturally matching), 1 = sharp, -1 = flat, 2 = natural.
    pub accidental: i32,
    alter: i32,
    pub tied: bool,
}

/// One engraved event (note, chord or rest) on a staff card.
#[derive(Debug, Clone)]
pub struct StaffEvent {
    pub is_rest: bool,
    /// Simultaneous noteheads (len > 1 for chords, sorted by ascending step).
    pub heads: Vec<StaffHead>,
    /// Duration in beats relative to the line's beat duration.
    pub dur_beats: f64,
    pub rhythm: Rhythm,
    pub tuplet: Option<(usize, usize)>,
    pub bar: usize,
    /// Horizontal position inside the music zone, normalized 0.0..=1.0.
    pub x_frac: f32,
    /// Relative onset beat from the start of this staff segment (for beaming).
    pub onset_beats: f64,
}

#[derive(Debug, Clone)]
pub struct HighlightGroup {
    /// 简谱按同一小节内的节拍连写减时线。
    pub pulse: (usize, i64),
    pub tuplet: Option<(usize, usize)>,
    pub beats: f64,
    /// 该音组高亮时覆盖的首尾标记。
    pub tok_start: usize,
    pub tok_end: usize,
    pub start_ms: f64,
    pub end_ms: f64,
    pub is_rest: bool,
}

#[derive(Debug, Clone, Default)]
pub struct PreviewMeasure {
    pub final_line: bool,
    pub ends_bar: bool,
    pub show_meter: bool,
    pub meter: Option<(u8, u8)>,
    pub bar_number: usize,
    pub text: String,
    pub groups: Vec<HighlightGroup>,
    pub raw_source: String,
    /// Populated when built in `FollowTextMode::Staff`; group spans reference
    /// event indices into this list (`tok_start == tok_end == event_index`).
    pub staff_events: Vec<StaffEvent>,
    /// Key signature accidentals count: positive = sharps, negative = flats.
    pub staff_key_sig: i32,
    /// Human-readable key label such as `1=G` / `1=bB` (for corner badge/tooltip).
    pub staff_key_label: String,
    /// Internal barline positions inside `music_left..music_right` (same 0..1
    /// space as `StaffEvent::x_frac`); non-empty when several bars share one
    /// staff system.
    pub staff_bar_fracs: Vec<f32>,
    /// Jianpu duration underline count per token index, aligned with
    /// `text.split_whitespace()`. For chords the underline count is stored on
    /// the opening `(` token (drawn under the whole chord).
    pub jp_under: Vec<u8>,
    /// 简谱高八度点数。
    pub jp_up_dots: Vec<u8>,
    /// 简谱低八度点数。
    pub jp_dn_dots: Vec<u8>,
    pub tied_tokens: Vec<usize>,
    pub stacked_rows: usize,
}

#[derive(Clone, Debug)]
struct Cursor {
    start: f64,
    through: f64,
    card: usize,
    group: usize,
}

#[derive(Debug, Default, Clone)]
pub struct ScorePreview {
    pub measures: Vec<PreviewMeasure>,
    index: Vec<Cursor>,
}

impl ScorePreview {
    #[cfg(test)]
    pub fn texts(&self) -> Vec<String> {
        self.measures.iter().map(|m| m.text.clone()).collect()
    }

    /// 前缀最大结束时间允许二分后只回查仍可能在响的声部。
    pub fn active_on(&self, card: usize, pos: i64) -> Option<(usize, usize)> {
        let pos = pos as f64;
        self.measures[card]
            .groups
            .iter()
            .rev()
            .find(|g| !g.is_rest && g.start_ms <= pos && pos < g.end_ms)
            .map(|g| (g.tok_start, g.tok_end))
    }
    pub fn follow_at(&self, pos_ms: i64) -> (usize, Option<(usize, usize)>, bool) {
        let pos = pos_ms.max(0) as f64;
        let end = self.index.partition_point(|c| c.start <= pos);
        let mut rest = None;
        for c in self.index[..end]
            .iter()
            .rev()
            .take_while(|c| c.through > pos)
        {
            let g = &self.measures[c.card].groups[c.group];
            if g.end_ms <= pos {
                continue;
            }
            let found = (c.card, Some((g.tok_start, g.tok_end)), g.is_rest);
            if !g.is_rest {
                return found;
            }
            rest.get_or_insert(found);
        }
        rest.unwrap_or_else(|| {
            (
                self.index
                    .get(end.saturating_sub(1))
                    .map_or(usize::MAX, |c| c.card),
                None,
                false,
            )
        })
    }
}

mod layout;
mod rhythm;
pub(crate) use layout::*;
pub(crate) use rhythm::*;
#[cfg(test)]
mod tests;
