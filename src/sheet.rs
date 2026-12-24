//! Jianpu (numbered musical notation) parser.
//!
//! This is a behaviour-preserving port of the parsing logic in the upstream
//! AutoHotkey implementation (`resolve`, `note_parser`, `extra_length_parser`,
//! `bracket_*_parser`, `bpm_parser`, `tone_parser`, `rollback_parser`)
//! including its quirks:
//!
//! * `0` is not treated as a rest; it resolves to the base pitch (index 0 of
//!   the offset table, `base + 0`) just like the original.
//! * Chords `(...)` and multiplets `{...}` do not span lines: their state is
//!   reset at every line.
//! * `bpm` is only applied when `30 < bpm < 600` (unlike what the docs say).
//! * Notes outside the Identity V 36-key range (MIDI 48–83) are still emitted
//!   to MIDI, but carry `note: None` in the play list (and are skipped by the
//!   player).

use std::collections::BTreeMap;
use std::sync::OnceLock;

/// Identity V's 21 white keys (低音 `,` `.` `/` `I` `O` `P` `[`；
/// 中音 `Z`-`M`；高音 `Q`-`U`).
pub const IDV_WHITE_KEYS: [(u8, char); 21] = [
    (48, ','),
    (50, '.'),
    (52, '/'),
    (53, 'i'),
    (55, 'o'),
    (57, 'p'),
    (59, '['),
    (60, 'z'),
    (62, 'x'),
    (64, 'c'),
    (65, 'v'),
    (67, 'b'),
    (69, 'n'),
    (71, 'm'),
    (72, 'q'),
    (74, 'w'),
    (76, 'e'),
    (77, 'r'),
    (79, 't'),
    (81, 'y'),
    (83, 'u'),
];

/// Identity V's 15 black keys: 低音 `L` `;` `9` `0` `-`；
/// 中音 `S` `D` `G` `H` `J`；高音 `2` `3` `5` `6` `7`.
pub const IDV_BLACK_KEYS: [(u8, char); 15] = [
    (49, 'l'),
    (51, ';'),
    (54, '9'),
    (56, '0'),
    (58, '-'),
    (61, 's'),
    (63, 'd'),
    (66, 'g'),
    (68, 'h'),
    (70, 'j'),
    (73, '2'),
    (75, '3'),
    (78, '5'),
    (80, '6'),
    (82, '7'),
];

/// Look up a MIDI pitch in Identity V's complete 36-key layout
/// (21 white keys + 15 black keys, MIDI 48–83).
pub fn idv_key(midi_note: i32) -> Option<char> {
    IDV_WHITE_KEYS
        .iter()
        .chain(IDV_BLACK_KEYS.iter())
        .find(|(n, _)| *n as i32 == midi_note)
        .map(|(_, k)| *k)
}

/// Convert a computed pitch to a valid MIDI note byte.
///
/// Jianpu allows an arbitrary number of `+` / `-` octave markers. Casting an
/// out-of-range `i32` directly to `u8` (or via `u16`) would wrap around and
/// play an unrelated pitch, so anything outside MIDI 0–127 is rejected.
pub fn midi_note_byte(note_tune: i32) -> Option<u8> {
    if (0..=127).contains(&note_tune) {
        Some(note_tune as u8)
    } else {
        None
    }
}

/// Offset table from scale degree to semitones. Index 0 mirrors the original
/// quirk (`baseOffset[0]` is out of range and evaluates to 0 in AHK).
const BASE_OFFSET: [i32; 8] = [0, 0, 2, 4, 5, 7, 9, 11];

const NOTE_DATA_AHK: &str = include_str!("../assets/data/midi_data.ahk");

pub struct MidiData {
    /// 128 instrument display strings, e.g. `"001.Acoustic Grand Piano|平台钢琴"`.
    pub instruments: Vec<String>,
}

static DATA: OnceLock<MidiData> = OnceLock::new();

pub fn midi_data() -> &'static MidiData {
    DATA.get_or_init(|| {
        let mut instruments = Vec::new();
        if let Some(block) = extract_block(NOTE_DATA_AHK, "Instruments") {
            for line in block.lines() {
                let l = line.trim();
                if !l.is_empty() {
                    instruments.push(l.to_string());
                }
            }
        }
        MidiData { instruments }
    })
}

/// Extract the body of an AHK continuation section: `Name = \n(\n ... \n)`.
fn extract_block<'a>(src: &'a str, name: &str) -> Option<&'a str> {
    let start = src.find(&format!("{name} ="))?;
    let after_open = src[start..].find('(')? + start + 1;
    let body = src[after_open..].trim_start_matches(['\r', '\n']);
    let mut offset = 0usize;
    for line in body.split_inclusive('\n') {
        if line.trim() == ")" {
            break;
        }
        offset += line.len();
    }
    Some(&body[..offset])
}

/// AHK `NoteData` variable value: continuation-section lines joined by `\n`,
/// with no trailing newline (so the final `71 B` line has no trailing `\s`,
/// exactly like the original).
fn note_data_text() -> &'static str {
    static TEXT: OnceLock<String> = OnceLock::new();
    TEXT.get_or_init(|| match extract_block(NOTE_DATA_AHK, "NoteData") {
        Some(block) => block.trim_end_matches(['\r', '\n']).to_string(),
        None => String::new(),
    })
}

fn ahk_space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

/// Resolve `1=<key>` against NoteData with the original AHK call
/// `RegExMatch(NoteData, "(\d\d?\d?)\s" key "\s", q)` — note there is no `i`
/// option, so the comparison is case-sensitive and a key like `c` or `B`
/// (the last line has no trailing whitespace) simply does not match.
fn note_base_for_key(key: &str) -> Option<i32> {
    if key.is_empty() {
        return None;
    }
    let text = note_data_text().as_bytes();
    let key = key.as_bytes();
    for start in 0..text.len() {
        if !text[start].is_ascii_digit() {
            continue;
        }
        let run = text[start..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count();
        // `\d\d?\d?` is greedy: try 3, 2, then 1 digits at this start position.
        for len in (1..=run.min(3)).rev() {
            let mut i = start + len;
            if i >= text.len() || !ahk_space(text[i]) {
                continue;
            }
            i += 1;
            if i + key.len() > text.len() || &text[i..i + key.len()] != key {
                continue;
            }
            i += key.len();
            if i < text.len() && ahk_space(text[i]) {
                let digits = std::str::from_utf8(&text[start..start + len]).ok()?;
                return digits.parse::<i32>().ok();
            }
        }
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MidiEvent {
    Instrument(u8),
    NoteOn { index: u8, velocity: u8 },
    NoteOff { index: u8, velocity: u8 },
}

/// MIDI timeline builder, equivalent to the AHK `NotePlayer` timeline.
#[derive(Debug, Clone, Default)]
pub struct Timeline {
    /// key: offset in (rounded) milliseconds -> actions at that offset
    pub map: BTreeMap<i64, Vec<MidiEvent>>,
    pub offset: f64,
}

impl Timeline {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.map.clear();
        self.offset = 0.0;
    }

    pub fn delay(&mut self, len: f64) {
        self.offset += len;
    }

    pub fn instrument(&mut self, sound: u8) {
        let key = self.offset.round_ties_even() as i64;
        self.map
            .entry(key)
            .or_default()
            .push(MidiEvent::Instrument(sound));
    }

    pub fn note(&mut self, index: u8, length: f64, velocity: u8) {
        let start = self.offset.round_ties_even() as i64;
        self.map
            .entry(start)
            .or_default()
            .push(MidiEvent::NoteOn { index, velocity });
        let end = (self.offset + length).round_ties_even() as i64;
        self.map
            .entry(end)
            .or_default()
            .push(MidiEvent::NoteOff { index, velocity });
    }
}

/// One keyboard event for the auto-player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayNote {
    /// ms from playback start (already rounded like AHK `Round`)
    pub delay: i64,
    /// note length in ms (rounded)
    pub time: i64,
    /// keyboard key, `None` if the pitch is outside the playable 36-key range
    pub note: Option<char>,
}

#[derive(Debug, Clone, Default)]
pub struct ParsedSheet {
    pub timeline: Timeline,
    /// Auto-play events in source order (sort by `delay` before playing).
    pub notes: Vec<PlayNote>,
    pub total_beats: f64,
    pub note_count: usize,
    /// Notes that map onto the Identity V 36-key layout.
    pub fit_count: usize,
}

impl ParsedSheet {
    pub fn sorted_notes(&self) -> Vec<PlayNote> {
        let mut v = self.notes.clone();
        v.sort_by_key(|n| n.delay); // stable, matches AHK Sort by leading number
        v
    }

    /// Status-bar summary (`analyseNotes`).
    pub fn status_text(&self) -> String {
        let pct = if self.note_count == 0 {
            0.0
        } else {
            100.0 * self.fit_count as f64 / self.note_count as f64
        };
        format!(
            "{} 拍 · {}/{} 音符 · {}% 适配游戏",
            ahk_num(self.total_beats, 2),
            self.fit_count,
            self.note_count,
            ahk_num(pct, 2)
        )
    }
}

/// Round half to even like AHK's `Round()` and format without trailing zeros.
pub fn ahk_num(v: f64, digits: usize) -> String {
    if !v.is_finite() {
        return "0".to_string();
    }
    let factor = 10f64.powi(digits as i32);
    let r = (v * factor).round_ties_even() / factor;
    let mut s = format!("{r:.prec$}", prec = digits);
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if s == "-0" {
        s = "0".to_string();
    }
    s
}

#[derive(Debug, Clone)]
struct NoteToken {
    arpeggio: bool,
    offs: i32,
    digit: usize,
    semitone: Option<i32>,
    len: String,
}

/// Match `^(~)?(-*|\+*)([0-7])(#|b)?((?:/|-|\.)*)\s?$` (case-insensitive).
fn parse_note_token(tok: &str) -> Option<NoteToken> {
    let b = tok.as_bytes();
    if b.is_empty() {
        return None;
    }
    let mut i = 0usize;
    let arpeggio = if b[i] == b'~' {
        i += 1;
        true
    } else {
        false
    };
    let scale_start = i;
    while i < b.len() && (b[i] == b'-' || b[i] == b'+') {
        i += 1;
    }
    let scale = &b[scale_start..i];
    if let Some(first) = scale.first() {
        if scale.iter().any(|c| c != first) {
            return None;
        }
    }
    let digit_byte = *b.get(i)?;
    if !(b'0'..=b'7').contains(&digit_byte) {
        return None;
    }
    i += 1;
    let mut semitone = None;
    if i < b.len() && (b[i] == b'#' || b[i] == b'b' || b[i] == b'B') {
        semitone = Some(if b[i] == b'#' { 1 } else { -1 });
        i += 1;
    }
    let len = &tok[i..];
    if len.bytes().any(|c| !matches!(c, b'/' | b'-' | b'.')) {
        return None;
    }
    let offs = if scale.first() == Some(&b'-') {
        -(scale.len() as i32)
    } else {
        scale.len() as i32
    };
    Some(NoteToken {
        arpeggio,
        offs,
        digit: (digit_byte - b'0') as usize,
        semitone,
        len: len.to_string(),
    })
}

/// `extra_length_parser(basetime, src)`
fn extra_length_parser(beat_time: f64, mut basetime: f64, src: &str) -> f64 {
    let chars: Vec<char> = src.chars().collect();
    let mut idx = 0usize;
    let mut last_base = beat_time;
    while idx < chars.len() {
        let c = chars[idx];
        let mut end = idx;
        while end < chars.len() && chars[end] == c {
            end += 1;
        }
        let run = end - idx;
        match c {
            '/' => {
                let t = last_base / 2f64.powi(run as i32);
                basetime = basetime - last_base + t;
                last_base = t;
            }
            '-' => {
                basetime += beat_time * run as f64;
                last_base = beat_time;
            }
            '.' => {
                let mut db = last_base;
                for _ in 0..run {
                    db *= 0.5;
                    basetime += db;
                }
            }
            _ => {}
        }
        idx = end;
    }
    basetime
}

/// Find the `1=<key>` marker and return the key text (empty if not A-G and not b).
fn find_key_marker(line: &str) -> Option<String> {
    let lower = line.to_ascii_lowercase();
    let idx = lower.find("1=")?;
    let rest = &line[idx + 2..];
    let bytes = rest.as_bytes();
    let first = *bytes.first()?;
    if first.is_ascii_alphabetic() && (b'A'..=b'G').contains(&first.to_ascii_uppercase()) {
        let mut key = String::new();
        // `i` option only makes the match case-insensitive; the captured text
        // keeps its original case (which matters for the case-sensitive lookup).
        key.push(first as char);
        let mut i = 1;
        let mut digits = 0;
        while i < bytes.len() && bytes[i].is_ascii_digit() && digits < 2 {
            key.push(bytes[i] as char);
            i += 1;
            digits += 1;
        }
        if i < bytes.len() && bytes[i] == b'#' {
            key.push('#');
        }
        Some(key)
    } else if first == b'b' || first == b'B' {
        Some("b".to_string())
    } else {
        Some(String::new())
    }
}

/// Find `bpm=<digits>` and return the value.
fn find_bpm(line: &str) -> Option<i32> {
    let lower = line.to_ascii_lowercase();
    let idx = lower.find("bpm=")?;
    let rest = &lower[idx + 4..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse().ok()
    }
}

/// Find `rollback=<digits>[.<digits>]` and return the value.
fn find_rollback(line: &str) -> Option<f64> {
    let lower = line.to_ascii_lowercase();
    let idx = lower.find("rollback=")?;
    let rest = &lower[idx + 9..];
    let mut s = String::new();
    let mut seen_dot = false;
    // regex `(\d+\.?\d*)`: at least one digit required before the dot
    for c in rest.chars() {
        if c.is_ascii_digit() {
            s.push(c);
        } else if c == '.' && !seen_dot && !s.is_empty() {
            seen_dot = true;
            s.push(c);
        } else {
            break;
        }
    }
    let s = s.trim_end_matches('.'); // "2." parses as 2.0 in AHK; trim for Rust
    if s.is_empty() {
        None
    } else {
        s.parse().ok()
    }
}

/// Parse a sheet (plain or already-decrypted body) into playback data using
/// the single Identity V 36-key layout.
pub fn parse_sheet(content: &str, instrument: u8) -> ParsedSheet {
    let mut p = Parser::new(instrument);
    for raw_line in content.split('\n') {
        // AHK `Loop, Parse, ..., `n, `r%A_Space%%A_Tab%` trims those chars
        let line = raw_line.trim_matches(['\r', ' ', '\t']);
        p.parse_line(line);
    }
    p.finish()
}

struct Parser {
    base: i32,
    beat_time: f64,
    timeline: Timeline,
    notes: Vec<PlayNote>,
    note_delay: f64,
    total_beats: f64,
    note_count: usize,
    fit_count: usize,

    // per-line state
    chord: bool,
    chord_time: f64,
    chord_cache: Vec<(i32, f64)>,
    multiplet: bool,
    multiplet_cache: Vec<(i32, f64)>,

    // cross-line state
    arpeggio_start: f64,
    arpeggio_delay_set: f64,
    arpeggio_delay: f64,
    last_note_time: f64,
}

impl Parser {
    fn new(instrument: u8) -> Self {
        let mut timeline = Timeline::new();
        timeline.instrument(instrument);
        Parser {
            base: 60,
            beat_time: 750.0f64,
            timeline,
            notes: Vec::new(),
            note_delay: 0.0,
            total_beats: 0.0,
            note_count: 0,
            fit_count: 0,
            chord: false,
            chord_time: 0.0,
            chord_cache: Vec::new(),
            multiplet: false,
            multiplet_cache: Vec::new(),
            arpeggio_start: 0.0,
            arpeggio_delay_set: 40.0,
            arpeggio_delay: 0.0,
            last_note_time: 0.0,
        }
    }

    fn parse_line(&mut self, line: &str) {
        self.chord = false;
        self.chord_time = 0.0;
        self.multiplet = false;
        self.chord_cache.clear();
        self.multiplet_cache.clear();

        // command order in the original: bpm -> key -> rollback, all before notes.
        if let Some(bpm) = find_bpm(line) {
            if bpm > 30 && bpm < 600 {
                self.beat_time = (60000.0 / bpm as f64 * 100.0).round_ties_even() / 100.0;
            }
        }
        if let Some(key) = find_key_marker(line) {
            if let Some(base) = note_base_for_key(&key) {
                self.base = base;
            }
        }
        if let Some(rb) = find_rollback(line) {
            let back = rb * self.beat_time;
            if back <= self.timeline.offset {
                self.timeline.delay(-back);
                self.note_delay -= back;
            } else {
                self.timeline.offset = 0.0;
                self.note_delay = 0.0;
            }
        }

        for tok in line.split([' ', '\t']) {
            if tok.is_empty() {
                continue;
            }
            if let Some(t) = parse_note_token(tok) {
                self.note_parser(&t);
            }
            // left bracket (searched anywhere in the token)
            if let Some(pos) = tok.find(['(', '{']) {
                let ch = tok.as_bytes()[pos];
                if ch == b'(' && !self.chord {
                    self.chord = true;
                    self.chord_cache.clear();
                    self.chord_time = 0.0;
                } else if ch == b'{' && !self.multiplet {
                    self.multiplet = true;
                    self.multiplet_cache.clear();
                }
            }
            // right bracket at the end with optional trailing duration markers
            if let Some((ch, markers)) = parse_right_bracket(tok) {
                self.bracket_end_parser(ch, markers);
            }
        }
    }

    fn note_parser(&mut self, t: &NoteToken) {
        let mut note_time = extra_length_parser(self.beat_time, self.beat_time, &t.len);
        let mut note_tune = self.base + BASE_OFFSET[t.digit] + t.offs * 12;
        if let Some(semi) = t.semitone {
            note_tune += semi;
        }

        if self.chord {
            if midi_note_byte(note_tune).is_some() {
                self.chord_cache.push((note_tune, note_time));
                if note_time > self.chord_time {
                    self.chord_time = note_time;
                }
            }
            self.last_note_time = note_time;
            return;
        }
        if self.multiplet {
            self.multiplet_cache.push((note_tune, note_time));
            self.last_note_time = note_time;
            return;
        }

        let mut is_arpeggio = false;
        if t.arpeggio {
            if note_time <= self.arpeggio_delay + 20.0 {
                // original `Return`s without touching last_note_time
                return;
            }
            is_arpeggio = true;
            self.timeline.delay(-self.last_note_time);
            self.timeline.delay(self.arpeggio_delay_set);
            self.note_delay += self.arpeggio_delay_set - self.last_note_time;
            self.arpeggio_delay += self.arpeggio_delay_set;
            note_time -= self.arpeggio_delay;
        } else {
            self.arpeggio_start = self.note_delay;
            self.arpeggio_delay = 0.0;
        }

        if let Some(midi_note) = midi_note_byte(note_tune) {
            self.timeline.note(midi_note, note_time, 50);
            self.timeline.delay(note_time);
            self.notes.push(PlayNote {
                delay: self.note_delay.round_ties_even() as i64,
                time: note_time.round_ties_even() as i64,
                note: idv_key(note_tune),
            });
            self.count_note(note_tune);
        } else {
            // Out-of-range pitch: keep its duration, but never wrap into MIDI.
            self.timeline.delay(note_time);
        }
        self.note_delay += note_time;
        if !is_arpeggio {
            self.total_beats += note_time / self.beat_time;
        }
        self.last_note_time = note_time;
    }

    /// Record one emitted MIDI note and whether the 36-key layout can play it.
    fn count_note(&mut self, midi_note: i32) {
        self.note_count += 1;
        if idv_key(midi_note).is_some() {
            self.fit_count += 1;
        }
    }

    fn bracket_end_parser(&mut self, ch: u8, markers: &str) {
        if ch == b')' && self.chord {
            self.chord = false;
            if !markers.is_empty() {
                self.chord_time = extra_length_parser(self.beat_time, self.chord_time, markers);
            }
            let cache = std::mem::take(&mut self.chord_cache);
            for (note, _time) in &cache {
                if let Some(midi_note) = midi_note_byte(*note) {
                    self.timeline.note(midi_note, self.chord_time, 50);
                    self.count_note(*note);
                }
                self.notes.push(PlayNote {
                    delay: self.note_delay.round_ties_even() as i64,
                    time: self.chord_time.round_ties_even() as i64,
                    note: idv_key(*note),
                });
            }
            self.timeline.delay(self.chord_time);
            self.note_delay += self.chord_time;
            self.total_beats += self.chord_time / self.beat_time;
        }
        if ch == b'}' && self.multiplet {
            self.multiplet = false;
            let mut mtime = self.beat_time;
            if !markers.is_empty() {
                mtime = extra_length_parser(self.beat_time, mtime, markers);
            }
            let cache = std::mem::take(&mut self.multiplet_cache);
            let mlen: f64 = cache.iter().map(|(_, time)| *time).sum();
            if mlen > 0.0 {
                let mk = mtime / mlen;
                for (note, time) in cache {
                    let dur = mk * time;
                    if let Some(midi_note) = midi_note_byte(note) {
                        self.timeline.note(midi_note, dur, 50);
                        self.count_note(note);
                    }
                    self.timeline.delay(dur);
                    self.notes.push(PlayNote {
                        delay: self.note_delay.round_ties_even() as i64,
                        time: dur.round_ties_even() as i64,
                        note: if midi_note_byte(note).is_some() {
                            idv_key(note)
                        } else {
                            None
                        },
                    });
                    self.note_delay += dur;
                }
            }
            self.total_beats += mtime / self.beat_time;
        }
    }

    fn finish(mut self) -> ParsedSheet {
        let _ = &mut self.arpeggio_start;
        let _ = self.arpeggio_delay_set;
        ParsedSheet {
            timeline: self.timeline,
            notes: self.notes,
            total_beats: self.total_beats,
            note_count: self.note_count,
            fit_count: self.fit_count,
        }
    }
}

/// Match the tail `(\)|\})((?:\/|-|\.)*)\s?$` of a token.
fn parse_right_bracket(tok: &str) -> Option<(u8, &str)> {
    let bytes = tok.as_bytes();
    let mut i = bytes.len();
    while i > 0 && matches!(bytes[i - 1], b'/' | b'-' | b'.') {
        i -= 1;
    }
    if i == 0 {
        return None;
    }
    let ch = bytes[i - 1];
    if ch == b')' || ch == b'}' {
        Some((ch, &tok[i..]))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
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
        assert_eq!(d.instruments[0], "001.Acoustic Grand Piano|平台钢琴");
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
}
