//! 三种排版共用播放解析器产生的事件。排版只决定视觉分组和位置。
use crate::sheet::{idv_key, EventKind, Score, ScoreEvent, ScoreNote};
#[cfg(test)]
use crate::sheet::{parse_note_token, BASE_OFFSET};

pub const FOLLOW_MODE_LABELS: [&str; 3] = ["五线谱", "按键映射", "乐谱样式"];

/// Fixed staff system length in quarter-note beats (confirmed: 8 beats/line, fixed).
pub const STAFF_SYSTEM_BEATS: f64 = 8.0;
/// KeyMap fingering phrase target length in beats (half a 4/4 bar).
pub const KEY_PHRASE_BEATS: f64 = 2.0;
/// KeyMap maximum atomic key items per short phrase card.
pub const KEY_PHRASE_MAX_ITEMS: usize = 6;
// 按键均为单字符。预测短句宽度和实际绘制共用键帽与分隔符尺寸。
pub(crate) const KEY_CAP: f32 = 26.;
pub(crate) const KEY_MARK: f32 = 11.;
pub(crate) const KEY_GAP: f32 = 3.;
pub(crate) const KEY_UNIT_GAP: f32 = 7.;
pub(crate) const KEY_PADDING: f32 = 12.;

/// ScoreStyle (jianpu) complete bars grouped into one phrase row card.
pub const JIANPU_BARS_PER_CARD: usize = 4;
/// Target beats for a jianpu segment when a source line has no `|` bar lines.
const JIANPU_NO_BAR_TARGET_BEATS: f64 = 16.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FollowTextMode {
    Staff,
    KeyMap,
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
            "key" | "keymap" | "1" => Self::KeyMap,
            "score" | "jianpu" | "2" => Self::ScoreStyle,
            // Legacy "raw" / unknown values migrate to the new default Staff mode.
            _ => Self::Staff,
        }
    }

    pub fn ini_str(self) -> &'static str {
        match self {
            Self::Staff => "staff",
            Self::KeyMap => "key",
            Self::ScoreStyle => "score",
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::Staff => 0,
            Self::KeyMap => 1,
            Self::ScoreStyle => 2,
        }
    }

    pub fn from_index(i: usize) -> Self {
        match i {
            1 => Self::KeyMap,
            2 => Self::ScoreStyle,
            _ => Self::Staff,
        }
    }

    pub fn label(self) -> &'static str {
        FOLLOW_MODE_LABELS[self.index()]
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Staff => "按调号自动转为五线谱（谱号 / 调号 / 音高）",
            Self::KeyMap => "映射 36 键按键（0 休止 · 超音域）",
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
    /// Inclusive display-token span covered by one highlight pill.
    pub tok_start: usize,
    pub tok_end: usize,
    pub start_ms: f64,
    pub end_ms: f64,
    pub is_rest: bool,
}

#[derive(Debug, Clone, Default)]
pub struct PreviewMeasure {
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
    /// Inclusive global token-index ranges of atomic display units used for
    /// line wrapping in text modes. Chords (`(...)` plus dash) and multiplet
    /// braces stay inside a single unit and never break across lines; trailing
    /// jianpu `|` bar separators attach to their bar's last unit.
    pub wrap_units: Vec<(usize, usize)>,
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
    pub stack_size: usize,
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

impl ScoreEvent {
    fn key_label(n: &ScoreNote) -> String {
        if n.nt.digit == 0 {
            return "0".into();
        }
        idv_key(n.tune)
            .map(|c| c.to_ascii_uppercase().to_string())
            .unwrap_or_else(|| "·".into())
    }
}

/// 基本时值和附点共同决定符头、符尾与简谱减时线。
#[derive(Clone, Copy, Debug)]
pub struct Rhythm {
    pub base: f64,
    pub dots: u8,
    pub flags: u8,
}
impl Rhythm {
    fn of(beats: f64, tuplet: Option<(usize, usize)>) -> Self {
        let value = match tuplet {
            Some((_, n)) if n >= 2 && !n.is_power_of_two() => {
                beats * n as f64 / (n.next_power_of_two() / 2) as f64
            }
            _ => beats,
        };
        let mut best = (f64::INFINITY, 1., 0, 0);
        for flags in -2..=6 {
            let base = 2f64.powi(-flags);
            for dots in 0..=3 {
                let delta = (value - base * (2. - 2f64.powi(-dots))).abs();
                if delta < best.0 {
                    best = (delta, base, dots as u8, flags.max(0) as u8);
                }
            }
        }
        Self {
            base: best.1,
            dots: best.2,
            flags: best.3,
        }
    }
}
const LETTER_SEMIS: [i32; 7] = [0, 2, 4, 5, 7, 9, 11]; // C D E F G A B

/// Per-line key info: `(key_sig_count, tonic_letter_idx, base_midi, label)`.
/// `key_sig_count`: positive sharps / negative flats; `tonic_letter_idx` uses
/// C=0, D=1, E=2, F=3, G=4, A=5, B=6.
fn key_sig_for_base(base: i32, marker: Option<&str>) -> (i32, usize, i32, String) {
    let m = marker.unwrap_or("");
    let sharp_pref = m.contains('#');
    let flat_pref = m.contains('b') || m.contains('B');
    let (ks, ltr, name): (i32, usize, &str) = match base.rem_euclid(12) {
        0 => (0, 0, "C"),
        1 => {
            if sharp_pref {
                (7, 0, "#C")
            } else {
                (-5, 1, "bD")
            }
        }
        2 => (2, 1, "D"),
        3 => (-3, 2, "bE"),
        4 => (4, 2, "E"),
        5 => (-1, 3, "F"),
        6 => {
            if flat_pref {
                (-6, 4, "bG")
            } else {
                (6, 3, "#F")
            }
        }
        7 => (1, 4, "G"),
        8 => (-4, 5, "bA"),
        9 => (3, 5, "A"),
        10 => (-2, 6, "bB"),
        11 => (5, 6, "B"),
        _ => (0, 0, "C"),
    };
    (ks, ltr, base, format!("1={}", name))
}

/// Per-letter default alteration from a major key signature count.
/// Index order: C=0, D=1, E=2, F=3, G=4, A=5, B=6.
fn key_alters_for_sig(key_sig: i32) -> [i32; 7] {
    let mut arr = [0i32; 7];
    const SHARP_ORDER: [usize; 7] = [3, 0, 4, 1, 5, 2, 6]; // F C G D A E B
    const FLAT_ORDER: [usize; 7] = [6, 2, 5, 1, 4, 0, 3]; // B E A D G C F
    if key_sig > 0 {
        for &li in SHARP_ORDER.iter().take(key_sig.min(7) as usize) {
            arr[li] = 1;
        }
    } else if key_sig < 0 {
        for &li in FLAT_ORDER.iter().take((-key_sig).min(7) as usize) {
            arr[li] = -1;
        }
    }
    arr
}

/// Convert a jianpu note's exact MIDI `tune` into staff step above bottom line
/// E4 and accidental relative to the key signature. Diatonic letter and octave
/// come from the scale degree `digit` (1..=7), octave shift `offs`, and tonic
/// letter, so sharps/flats respect enharmonic spelling of the key.
fn staff_head_for(
    tune: i32,
    digit: usize,
    offs: i32,
    base: i32,
    tonic_letter: usize,
    key_alters: &[i32; 7],
) -> StaffHead {
    let t_sem = LETTER_SEMIS[tonic_letter];
    let k_tonic = ((base - t_sem) as f64 / 12.0).round() as i32 - 1;
    let d_idx = k_tonic * 7 + tonic_letter as i32 + (digit as i32 - 1) + offs * 7;
    let oct = d_idx.div_euclid(7);
    let letter = d_idx.rem_euclid(7) as usize;
    let natural_midi = 12 * (oct + 1) + LETTER_SEMIS[letter];
    let note_alter = tune - natural_midi;
    let ka = key_alters[letter];
    let accidental = if note_alter == ka {
        0
    } else if note_alter == 0 {
        // Natural sign cancels a sharp/flat carried by the key signature.
        2
    } else if note_alter > 0 {
        1
    } else {
        -1
    };
    // Diatonic index of treble bottom line E4 (octave 4, letter E=2) is 30.
    let step = d_idx - 30;
    StaffHead {
        step,
        accidental,
        alter: note_alter,
        tied: false,
    }
}

#[derive(Default)]
struct Tokens {
    text: Vec<String>,
    under: Vec<u8>,
    up: Vec<u8>,
    down: Vec<u8>,
}
impl Tokens {
    fn add(&mut self, s: impl Into<String>, under: u8, octave: i32) {
        self.text.push(s.into());
        self.under.push(under);
        self.up.push(octave.clamp(0, 3) as u8);
        self.down.push((-octave).clamp(0, 3) as u8);
    }
    fn append(&mut self, e: &ScoreEvent, mode: FollowTextMode) -> (usize, usize) {
        let keys = mode == FollowTextMode::KeyMap;
        if matches!(e.tuplet, Some((0, _))) && mode != FollowTextMode::Staff {
            self.add("{", 0, 0);
        }
        let a = self.text.len();
        let chord = e.kind == EventKind::Chord;
        let mut rhythm = Rhythm::of(e.beat_dur, e.tuplet);
        let mut dashes = 0;
        if !keys && e.beat_dur >= 2. {
            dashes = (e.beat_dur.floor() as usize).saturating_sub(1).min(64);
            rhythm = Rhythm::of(e.beat_dur - dashes as f64, None);
        }
        if chord {
            self.add("(", rhythm.flags, 0);
        }
        let dots = ".".repeat(rhythm.dots as usize);
        for n in &e.notes {
            if keys {
                self.add(
                    if e.silent {
                        "0".into()
                    } else {
                        ScoreEvent::key_label(n)
                    },
                    0,
                    0,
                );
            } else {
                let mute = e.silent || n.nt.digit == 0;
                let digit = if mute { 0 } else { n.nt.digit };
                let sign = match n.nt.semitone {
                    Some(1) => "#",
                    Some(-1) => "b",
                    _ => "",
                };
                let label = format!("{sign}{digit}{}", if chord { "" } else { &dots });
                self.add(
                    label,
                    if chord { 0 } else { rhythm.flags },
                    if mute { 0 } else { n.nt.offs },
                );
            }
        }
        if chord {
            self.add(")", 0, 0);
            if !keys && !dots.is_empty() {
                self.add(dots, 0, 0);
            }
        }
        for _ in 0..dashes {
            self.add("-", 0, 0);
        }
        let b = self.text.len() - 1;
        if matches!(e.tuplet,Some((i,n)) if i+1==n) && mode != FollowTextMode::Staff {
            self.add("}", 0, 0);
        }
        (a, b)
    }
}

fn reserve(e: &ScoreEvent, mode: FollowTextMode) -> f32 {
    if mode == FollowTextMode::KeyMap {
        let marks = if e.kind == EventKind::Chord {
            2
        } else {
            e.tuplet
                .map_or(0, |(i, n)| usize::from(i == 0) + usize::from(i + 1 == n))
        };
        return e.notes.len() as f32 * (KEY_CAP + KEY_GAP) + marks as f32 * (KEY_MARK + KEY_GAP)
            - KEY_GAP
            + KEY_UNIT_GAP;
    }
    let accidental = e.notes.iter().filter(|n| n.nt.semitone.is_some()).count() as f32;
    if mode == FollowTextMode::Staff {
        19. + accidental * 9.
            + if e.notes.len() > 1 { 9. } else { 0. }
            + if Rhythm::of(e.beat_dur, e.tuplet).dots > 0 {
                10.
            } else {
                0.
            }
    } else {
        16. + e.notes.len() as f32 * 16.
            + accidental * 9.
            + (e.beat_dur.floor() - 1.).clamp(0., 64.) as f32 * 15.
            + if e.kind == EventKind::Chord { 23. } else { 0. }
    }
}

/// 同一个连音组可逐音跟随，但必须在一次排版操作中放置。
fn segments(
    score: &Score,
    mode: FollowTextMode,
    width: f32,
    limit: usize,
) -> Vec<std::ops::Range<usize>> {
    let ev = &score.events;
    let mut out = Vec::new();
    let mut start = 0;
    let mut i = 0;
    let mut used = 0.;
    let mut beats = 0.;
    let mut bars = 0;
    let capacity = match mode {
        FollowTextMode::Staff => (width - 164.).max(140.),
        FollowTextMode::ScoreStyle => (width - 48.).max(120.),
        FollowTextMode::KeyMap => (width - 2. * KEY_PADDING + KEY_UNIT_GAP).max(KEY_CAP),
    };
    while i < ev.len() && out.len() < limit {
        let first = &ev[i];
        let row = &score.lines[first.line];
        let mut end = i + 1;
        while end < ev.len() && ev[end].line == first.line && ev[end].measure == first.measure {
            end += 1;
        }
        let sum = |slice: &[ScoreEvent]| slice.iter().map(|e| e.beat_dur).sum::<f64>();
        let space = |slice: &[ScoreEvent]| slice.iter().map(|e| reserve(e, mode)).sum::<f32>();
        let max_b = match mode {
            FollowTextMode::Staff => STAFF_SYSTEM_BEATS,
            FollowTextMode::KeyMap => KEY_PHRASE_BEATS,
            _ if row.explicit || row.meter.is_some() => f64::INFINITY,
            _ => JIANPU_NO_BAR_TARGET_BEATS,
        };
        let bar_width = space(&ev[i..end]) + 16.;
        let bar_beats = sum(&ev[i..end]);
        let split_line = i > start && ev[start].line != first.line;
        let full = i > start
            && (match mode {
                FollowTextMode::KeyMap => true,
                FollowTextMode::Staff => beats + bar_beats > max_b + 1e-6,
                FollowTextMode::ScoreStyle => bars >= JIANPU_BARS_PER_CARD,
            } || used + bar_width > capacity);
        if split_line || full {
            out.push(start..i);
            start = i;
            used = 0.;
            beats = 0.;
            bars = 0;
        }
        bars += 1;
        if mode != FollowTextMode::KeyMap {
            used += 16.;
        }
        while i < end && out.len() < limit {
            let next = (i + ev[i].tuplet.map_or(1, |(_, n)| n)).min(end);
            let w = space(&ev[i..next]);
            let b = sum(&ev[i..next]);
            let too_long = if mode == FollowTextMode::KeyMap {
                beats >= max_b - 1e-6 || next - start > KEY_PHRASE_MAX_ITEMS
            } else {
                beats + b > max_b + 1e-6
            };
            if i > start && (too_long || used + w > capacity) {
                out.push(start..i);
                start = i;
                used = 0.;
                beats = 0.;
                bars = 1;
            }
            used += w;
            beats += b;
            i = next;
        }
    }
    if start < i && out.len() < limit {
        out.push(start..i);
    }
    out
}

pub fn from_score(score: &Score, mode: FollowTextMode, width: f32, limit: usize) -> ScorePreview {
    let mut preview = ScorePreview::default();
    let mut accidental_state = std::collections::BTreeMap::new();
    let mut last_bar = None;
    let mut last_key = None;
    let mut bar_start = 0.;
    let mut previous_arp = None::<(usize, usize)>;
    for range in segments(score, mode, width, limit) {
        let slice = &score.events[range.clone()];
        let row = &score.lines[slice[0].line];
        let (ks, tonic, base, key_label) = key_sig_for_base(row.base, row.key.as_deref());
        let alters = key_alters_for_sig(ks);
        let mut m = PreviewMeasure {
            staff_key_sig: ks,
            staff_key_label: key_label,
            meter: row.meter,
            ..Default::default()
        };
        let mut tokens = Tokens::default();
        let mut raw = Vec::new();
        let mut positions = Vec::new();
        let mut weight = 0.;
        let mut unit_start = 0;
        let mut barlines = Vec::new();
        let card = preview.measures.len();
        for (i, e) in slice.iter().enumerate() {
            let new_bar = last_bar != Some(e.measure);
            let bar_number = e.measure;
            if new_bar || last_key != Some(ks) {
                accidental_state.clear();
                last_key = Some(ks);
            }
            if new_bar {
                last_bar = Some(e.measure);
                bar_start = e.start_beat;
            }
            if i == 0 {
                m.bar_number = bar_number;
            }
            if i == 0 || new_bar {
                if let Some(s) = row.bars.get(e.bar) {
                    if s.len() < 1024 {
                        raw.push(s.as_str());
                    }
                }
                if i > 0 {
                    barlines.push(i);
                }
            }
            let (mut a, mut b) = tokens.append(e, mode);
            if mode != FollowTextMode::Staff {
                m.stacked_rows = m.stacked_rows.max(e.notes.len());
                for (k, n) in e.notes.iter().enumerate() {
                    if n.nt.tied {
                        m.tied_tokens
                            .push(a + usize::from(e.kind == EventKind::Chord) + k);
                    }
                }
            }
            if mode == FollowTextMode::Staff {
                let mut heads = Vec::new();
                if !e.is_rest {
                    for n in &e.notes {
                        if n.nt.digit == 0 {
                            continue;
                        }
                        let mut h =
                            staff_head_for(n.tune, n.nt.digit, n.nt.offs, base, tonic, &alters);
                        h.tied = n.nt.tied;
                        let letter = (h.step + 30).rem_euclid(7) as usize;
                        let old = accidental_state.entry(h.step).or_insert(alters[letter]);
                        if heads
                            .iter()
                            .any(|x: &StaffHead| x.step == h.step && x.alter == h.alter)
                        {
                            continue;
                        }
                        h.accidental = if h.alter == *old {
                            0
                        } else if h.alter == 0 {
                            2
                        } else if h.alter == 2 {
                            3
                        } else if h.alter == -2 {
                            -3
                        } else {
                            h.alter
                        };
                        *old = h.alter;
                        heads.push(h);
                    }
                    heads.sort_by_key(|h| h.step);
                }
                let rhythm = Rhythm::of(e.beat_dur, e.tuplet);
                let acc = heads.iter().filter(|h| h.accidental != 0).count() as f32;
                let left = 8. + acc * 9. + if i > 0 && new_bar { 12. } else { 0. };
                let right = 9. + rhythm.dots as f32 * 6. + if heads.len() > 1 { 8. } else { 0. };
                weight += left;
                positions.push((weight, (e.start_beat - slice[0].start_beat).max(0.) as f32));
                weight += right;
                a = i;
                b = i;
                m.staff_events.push(StaffEvent {
                    is_rest: e.is_rest,
                    heads,
                    dur_beats: e.beat_dur,
                    rhythm,
                    tuplet: e.tuplet,
                    bar: bar_number,
                    x_frac: 0.,
                    onset_beats: (e.start_beat - bar_start).max(0.),
                });
            }
            let end_bar = score
                .events
                .get(range.start + i + 1)
                .map_or(true, |n| n.measure != e.measure);
            if mode == FollowTextMode::ScoreStyle
                && (row.explicit || row.meter.is_some())
                && end_bar
            {
                tokens.add("|", 0, 0);
            }
            if mode == FollowTextMode::KeyMap || e.tuplet.map_or(true, |(j, n)| j + 1 == n) {
                m.wrap_units.push((unit_start, tokens.text.len() - 1));
                unit_start = tokens.text.len();
            }
            // 琶音移动光标，独立声部保留各自的真实结束位置。
            let start = e.start_ms.round_ties_even();
            if e.notes[0].nt.arpeggio {
                if let Some((ci, gi)) = previous_arp {
                    let g = if ci == card {
                        &mut m.groups[gi]
                    } else {
                        &mut preview.measures[ci].groups[gi]
                    };
                    if start > g.start_ms {
                        g.end_ms = g.end_ms.min(start);
                    }
                }
            }
            previous_arp = Some((card, m.groups.len()));
            m.groups.push(HighlightGroup {
                tok_start: a,
                tok_end: b,
                start_ms: start,
                end_ms: (e.start_ms + e.dur_ms).round_ties_even().max(start + 1.),
                is_rest: e.is_rest,
            });
        }
        if !positions.is_empty() {
            let span = m
                .staff_events
                .iter()
                .zip(&positions)
                .map(|(e, (_, on))| on + e.dur_beats as f32)
                .fold(4., f32::max);
            let space = (width - 120. - ks.unsigned_abs() as f32 * 8.5).max(weight);
            let mut last = 0.;
            for (e, (min_x, on)) in m.staff_events.iter_mut().zip(positions) {
                last = on.max(last);
                e.x_frac = (min_x + (space - weight) * last / span) / space;
            }
            for i in barlines {
                m.staff_bar_fracs
                    .push((m.staff_events[i - 1].x_frac + m.staff_events[i].x_frac) * 0.5);
            }
        }
        m.text = tokens.text.join(" ");
        m.jp_under = tokens.under;
        m.jp_up_dots = tokens.up;
        m.jp_dn_dots = tokens.down;
        m.raw_source = raw.join(" | ");
        for (group, g) in m.groups.iter().enumerate() {
            preview.index.push(Cursor {
                start: g.start_ms,
                through: 0.,
                card,
                group,
            });
        }
        preview.stack_size = preview.stack_size.max(m.stacked_rows.min(6));
        preview.measures.push(m);
    }
    preview.index.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut through = 0f64;
    for c in &mut preview.index {
        through = through.max(preview.measures[c.card].groups[c.group].end_ms);
        c.through = through;
    }
    preview
}

#[cfg(test)]
pub fn build_score_preview(
    content: &str,
    mode: FollowTextMode,
    max_measures: usize,
) -> ScorePreview {
    from_score(
        &crate::sheet::parse_sheet(content, 0).score,
        mode,
        1200.,
        max_measures,
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::sheet::parse_sheet;

    #[test]
    fn rests_inline_headers_tail_and_legacy_zero() {
        let p = parse_sheet("bpm=120 1 -------1 3 -------1", 0);
        assert_eq!(p.duration_ms, 2000);
        assert_eq!(p.note_count, 2);
        for mode in [
            FollowTextMode::Staff,
            FollowTextMode::KeyMap,
            FollowTextMode::ScoreStyle,
        ] {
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
        assert!(!jp.measures[0].text.ends_with('|'));
        assert_eq!(jp.measures[1].text.matches('|').count(), 2);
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
            for mode in [
                FollowTextMode::Staff,
                FollowTextMode::KeyMap,
                FollowTextMode::ScoreStyle,
            ] {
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
                            && crate::sheet::midi_note_byte(n.tune).is_none())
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
        // KeyMap never crosses `|` bar boundaries: 2 bars => 2 key phrase cards.
        let k = build_score_preview(src, FollowTextMode::KeyMap, 60);
        assert_eq!(
            k.measures.len(),
            3,
            "4-beat bar splits into two 2-beat phrases plus 2-beat bar 2"
        );
        assert!(
            !k.measures[0].raw_source.contains("( 1"),
            "card 0 only bar 1"
        );
        assert!(
            k.measures[2].raw_source.contains("( 1 -3 5 )"),
            "card 2 bar 2"
        );
        assert!(
            !k.measures[2].text.contains("3 4"),
            "bar 2 card does not mix bar 1 notes"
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
        for mode in [
            FollowTextMode::Staff,
            FollowTextMode::KeyMap,
            FollowTextMode::ScoreStyle,
        ] {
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
            // Every wrap unit must also be paren-balanced (chords never split across lines).
            for m in &prev.measures {
                if mode == FollowTextMode::Staff {
                    continue;
                }
                let toks: Vec<&str> = m.text.split_whitespace().collect();
                for &(us, ue) in &m.wrap_units {
                    let slice = &toks[us..=ue];
                    assert_eq!(
                        slice.iter().filter(|t| **t == "(").count(),
                        slice.iter().filter(|t| **t == ")").count(),
                        "wrap unit splits chord parens: {:?}",
                        slice
                    );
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
        let key_bar = build_score_preview("( 1 3 5 ) 2 | 3", FollowTextMode::KeyMap, 240);
        assert_eq!(key_bar.measures.len(), 2, "KeyMap never merges across |");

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
        // Multi-bar line with 9 bars => ceil(9/4) = 3 jianpu cards; max_measures caps KeyMap cards.
        let nine_bars = "1 2 3 4 | ".repeat(9);
        let sc9 = build_score_preview(&nine_bars, FollowTextMode::ScoreStyle, 240);
        assert_eq!(sc9.measures.len(), 3, "9 bars -> 4 + 4 + 1 jianpu cards");
        let k9 = build_score_preview(&nine_bars, FollowTextMode::KeyMap, 2);
        assert_eq!(k9.measures.len(), 2, "max_measures respected");
    }

    #[test]
    fn three_modes_render_staff_keymap_and_score_style() {
        let src = "1=C\n( 1 3 5 ) -1// 0 ~2 +4# -6b-";
        let st = build_score_preview(src, FollowTextMode::Staff, 10);
        let key = build_score_preview(src, FollowTextMode::KeyMap, 10);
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

        let base = 60;
        let k_d1 = ScoreEvent::key_label(&ScoreNote {
            nt: parse_note_token("1").unwrap(),
            tune: base + BASE_OFFSET[1],
        });
        let k_m1 = ScoreEvent::key_label(&ScoreNote {
            nt: parse_note_token("-1").unwrap(),
            tune: base - 12 + BASE_OFFSET[1],
        });
        let joined = key.texts().join(" ");
        assert!(
            joined.contains("( Z C B )"),
            "key map chord tokens: {joined}"
        );
        assert!(joined.contains(&k_d1) && joined.contains(&k_m1));
        assert!(joined.contains('0'), "rest 0 preserved: {joined}");
        assert!(!joined.contains('~'), "arpeggio marker stripped: {joined}");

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
                (g.tok_start..=g.tok_end)
                    .any(|ti| toks.get(ti) == Some(&"#4") && m.jp_up_dots[ti] == 1)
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

        let wide = build_score_preview("- -1 +++1 0", FollowTextMode::KeyMap, 10);
        let wtxt = wide.texts().join(" ");
        assert!(
            wtxt.contains('·') || wtxt.contains('0'),
            "range placeholder check: {wtxt}"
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
    fn rest_advances_position_with_rest_flag_and_keymap_zero() {
        let src = "1 0 2";
        // KeyMap 2-beat phrase split: "1 0" (2 beats) then "2" in the next phrase card.
        let prev = build_score_preview(src, FollowTextMode::KeyMap, 5);
        assert_eq!(prev.measures.len(), 2);
        let m0 = &prev.measures[0];
        assert_eq!(m0.text, "Z 0");
        assert_eq!(m0.groups.len(), 2);
        assert!(m0.groups[1].is_rest);
        assert!(!m0.groups[0].is_rest);
        let mid_rest = ((m0.groups[1].start_ms + m0.groups[1].end_ms) * 0.5) as i64;
        let (mi, span, is_rest) = prev.follow_at(mid_rest);
        assert_eq!(
            (mi, span, is_rest),
            (0, Some((1, 1)), true),
            "cursor inside rest window carries is_rest"
        );

        let m1 = &prev.measures[1];
        assert_eq!(m1.text, "X");
        let mid_n = ((m1.groups[0].start_ms + m1.groups[0].end_ms) * 0.5) as i64;
        assert_eq!(
            prev.follow_at(mid_n),
            (1, Some((0, 0)), false),
            "next phrase card lights on its timeline window"
        );
    }

    #[test]
    fn staff_is_default_mode_and_ini_roundtrips() {
        assert_eq!(FollowTextMode::default(), FollowTextMode::Staff);
        assert_eq!(FOLLOW_MODE_LABELS, ["五线谱", "按键映射", "乐谱样式"]);
        assert_eq!(FollowTextMode::from_ini("staff"), FollowTextMode::Staff);
        assert_eq!(
            FollowTextMode::from_ini("raw"),
            FollowTextMode::Staff,
            "legacy raw migrates to staff"
        );
        assert_eq!(FollowTextMode::from_ini("unknown"), FollowTextMode::Staff);
        for m in [
            FollowTextMode::Staff,
            FollowTextMode::KeyMap,
            FollowTextMode::ScoreStyle,
        ] {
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
    fn three_modes_have_independent_segmentation_but_identical_timeline() {
        // 4 complete 4-beat bars on one source line.
        let src = "bpm=120\n1=G\n| 1 2 3 4 | 5 6 7 1 | ( 1 3 5 )- 5/ 6/ 7 | 0 2/ 3/ 4 |";
        let st = build_score_preview(src, FollowTextMode::Staff, 60);
        let key = build_score_preview(src, FollowTextMode::KeyMap, 60);
        let sc = build_score_preview(src, FollowTextMode::ScoreStyle, 60);

        // Independent segment counts: Staff 4 bars @8-beat systems => 2 cards;
        // KeyMap 2-beat phrases per bar => 8 cards; ScoreStyle 4-bar phrase => 1 card.
        assert_eq!(
            st.measures.len(),
            2,
            "Staff 8-beat systems combine 2 bars per card: {}",
            st.measures.len()
        );
        assert_eq!(
            key.measures.len(),
            8,
            "KeyMap splits each 4-beat bar into two 2-beat phrases: {}",
            key.measures.len()
        );
        assert_eq!(
            sc.measures.len(),
            1,
            "ScoreStyle combines 4 bars into one full-width jianpu row"
        );
        assert_ne!(st.measures.len(), key.measures.len());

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

        // KeyMap never crosses bars and never splits a chord group inside one phrase card.
        for m in &key.measures {
            let bars_hit = ["1 2 3 4", "5 6 7 1", "( 1 3 5 )", "0 2/ 3/ 4"]
                .iter()
                .filter(|b| m.raw_source.contains(**b))
                .count();
            assert_eq!(
                bars_hit, 1,
                "KeyMap card belongs to exactly one bar: {}",
                m.raw_source
            );
            assert_eq!(m.text.matches('(').count(), m.text.matches(')').count());
        }
        let chord_key_cards = key.measures.iter().filter(|m| m.text.contains('(')).count();
        assert_eq!(
            chord_key_cards, 1,
            "chord (1 3 5) kept together in one key phrase card"
        );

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

        // Crucial invariant: all three modes emit the EXACT same ordered timeline events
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
        let (es, ek, ec) = (ev_seq(&st), ev_seq(&key), ev_seq(&sc));
        assert_eq!(es.len(), ek.len());
        assert_eq!(es, ek, "Staff and KeyMap timelines identical");
        assert_eq!(es, ec, "Staff and ScoreStyle timelines identical");

        for p in [&st, &key, &sc] {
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
        for (mi, m) in key.measures.iter().enumerate() {
            for g in &m.groups {
                let pos = (g.start_ms + 2.0) as i64;
                assert_eq!(key.follow_at(pos).0, mi);
            }
        }
    }
}
