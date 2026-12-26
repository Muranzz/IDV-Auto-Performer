use super::*;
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
    score: Score,
    pending_tempo: bool,
    marker: Option<String>,
    meter: Option<(u8, u8)>,
    bar: usize,
    beat: f64,
    duration: f64,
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
    chord_cache: Vec<(ScoreNote, f64)>,
    multiplet: bool,
    multiplet_cache: Vec<(ScoreNote, f64)>,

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
            score: Score::default(),
            pending_tempo: false,
            marker: None,
            meter: None,
            bar: 0,
            beat: 0.,
            duration: 0.,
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
                self.pending_tempo = true;
                self.beat_time = (60000.0 / bpm as f64 * 100.0).round_ties_even() / 100.0;
            }
        }
        if let Some(key) = find_key_marker(line) {
            if let Some(base) = note_base_for_key(&key) {
                self.base = base;
                self.marker = Some(key);
            }
        }
        if let Some(rb) = find_rollback(line) {
            let back = rb * self.beat_time;
            self.beat = (self.beat - rb).max(0.);
            if back <= self.timeline.offset {
                self.timeline.delay(-back);
                self.note_delay -= back;
            } else {
                self.timeline.offset = 0.0;
                self.note_delay = 0.0;
            }
        }

        if let Some((n, d)) = line.strip_prefix("meter=").and_then(|s| s.split_once('/')) {
            if let (Ok(n), Ok(d)) = (n.parse::<u8>(), d.parse::<u8>()) {
                if n > 0 && d.is_power_of_two() {
                    self.meter = Some((n, d));
                }
            }
        }
        if self
            .score
            .tempos
            .last()
            .map_or(true, |x| x.2 != self.beat_time && self.beat >= x.0)
        {
            self.score
                .tempos
                .push((self.beat, self.note_delay, self.beat_time));
        }
        self.bar = 0;
        // BPM 可单独成行或与音符同行。只接续调号、拍号不变且时间连续的谱行。
        let mut layout_line = self.score.lines.len();
        if let Some(prev) = self.score.events.last().filter(|_| self.pending_tempo) {
            let row = &self.score.lines[prev.line];
            if row.key == self.marker
                && row.base == self.base
                && row.meter == self.meter
                && (prev.start_ms + prev.dur_ms - self.note_delay).abs() < 1e-6
            {
                layout_line = row.layout_line;
            }
        }
        self.score.lines.push(ScoreLine {
            layout_line,
            has_events: false,
            key: self.marker.clone(),
            base: self.base,
            meter: self.meter,
            bars: vec![String::new()],
            explicit: false,
        });
        let mut tied = false;
        for tok in line.split([' ', '\t']) {
            if tok.is_empty() {
                continue;
            }
            let row = self.score.lines.last_mut().unwrap();
            if !self.chord && !self.multiplet && tok.bytes().all(|c| c == b'|') {
                row.explicit = true;
                self.bar += 1;
                row.bars.push(String::new());
                continue;
            }
            let text = &mut row.bars[self.bar];
            if !text.is_empty() {
                text.push(' ');
            }
            text.push_str(tok);
            if tok == "&" {
                tied = true;
                continue;
            }
            if let Some(mut t) = parse_note_token(tok) {
                t.tied = std::mem::take(&mut tied);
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

    fn record(
        &mut self,
        kind: EventKind,
        notes: Vec<ScoreNote>,
        dur: f64,
        tuplet: Option<(usize, usize)>,
        arp: bool,
    ) {
        if notes.is_empty() {
            return;
        }
        self.pending_tempo = false;
        self.score.lines.last_mut().unwrap().has_events = true;
        let silent = notes.iter().all(|n| {
            midi_note_byte(n.tune).is_none()
                && n.nt.offs == -7
                && n.nt.digit == 1
                && n.nt.semitone.is_none()
        });
        let is_rest = silent || notes.iter().all(|n| n.nt.digit == 0);
        let beats = dur / self.beat_time;
        self.score.events.push(ScoreEvent {
            kind,
            notes,
            start_ms: self.note_delay,
            dur_ms: dur,
            beat_dur: beats,
            line: self.score.lines.len() - 1,
            last_line: self.score.lines.len() - 1,
            bar: self.bar,
            measure: 0,
            tuplet,
            is_rest,
            silent,
            start_beat: if arp {
                (self.beat - beats).max(0.)
            } else {
                self.beat
            },
        });
        self.duration = self.duration.max(self.note_delay + dur);
        if !arp {
            self.beat += beats;
        }
        self.total_beats = self.total_beats.max(self.beat);
    }

    fn note_parser(&mut self, t: &NoteToken) {
        let mut note_time = extra_length_parser(self.beat_time, self.beat_time, &t.len);
        let mut note_tune = self.base + BASE_OFFSET[t.digit] + t.offs * 12;
        if let Some(semi) = t.semitone {
            note_tune += semi;
        }

        if self.chord {
            if midi_note_byte(note_tune).is_some() {
                self.chord_cache.push((
                    ScoreNote {
                        nt: t.clone(),
                        tune: note_tune,
                    },
                    note_time,
                ));
                if note_time > self.chord_time {
                    self.chord_time = note_time;
                }
            }
            self.last_note_time = note_time;
            return;
        }
        if self.multiplet {
            self.multiplet_cache.push((
                ScoreNote {
                    nt: t.clone(),
                    tune: note_tune,
                },
                note_time,
            ));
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

        self.record(
            EventKind::Single,
            vec![ScoreNote {
                nt: t.clone(),
                tune: note_tune,
            }],
            note_time,
            None,
            is_arpeggio,
        );
        self.timeline.delay(note_time);
        self.note_delay += note_time;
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
            self.record(
                EventKind::Chord,
                cache.into_iter().map(|(n, _)| n).collect(),
                self.chord_time,
                None,
                false,
            );
            self.timeline.delay(self.chord_time);
            self.note_delay += self.chord_time;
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
                let count = cache.len();
                for (index, (sn, time)) in cache.into_iter().enumerate() {
                    let dur = mk * time;
                    self.record(
                        EventKind::MpItem,
                        vec![sn],
                        dur,
                        Some((index, count)),
                        false,
                    );
                    self.timeline.delay(dur);
                    self.note_delay += dur;
                }
            }
        }
    }

    fn finish(mut self) -> ParsedSheet {
        // 延音只合并同音高且首尾相接的片段，换拍或变速不重新按键。
        let mut spans: Vec<(i32, f64, f64)> = Vec::new();
        let mut last = [None::<usize>; 128];
        for e in &mut self.score.events {
            for n in &mut e.notes {
                let pitch = midi_note_byte(n.tune);
                if pitch.is_none() && e.kind != EventKind::MpItem {
                    continue;
                }
                if let Some(k) = pitch {
                    let slot = &mut last[k as usize];
                    if n.nt.tied {
                        if let Some(idx) = *slot {
                            let prev = &mut spans[idx];
                            if (prev.1 + prev.2 - e.start_ms).abs() < 0.001 {
                                prev.2 += e.dur_ms;
                                continue;
                            }
                        }
                        n.nt.tied = false;
                    }
                    *slot = Some(spans.len());
                }
                spans.push((n.tune, e.start_ms, e.dur_ms));
            }
        }
        for (pitch, start, dur) in spans {
            if let Some(byte) = midi_note_byte(pitch) {
                self.timeline.offset = start;
                self.timeline.note(byte, dur, 50);
                self.count_note(pitch);
            }
            self.notes.push(PlayNote {
                delay: start.round_ties_even() as i64,
                time: dur.round_ties_even() as i64,
                note: idv_key(pitch),
            });
        }
        let duration_ms = (self.duration.max(self.note_delay)).round_ties_even() as i64;
        self.timeline.offset = duration_ms as f64;
        self.score.prepare_notation();
        ParsedSheet {
            score: self.score,
            duration_ms,
            timeline: self.timeline,
            notes: self.notes,
            total_beats: self.total_beats,
            note_count: self.note_count,
            fit_count: self.fit_count,
        }
    }
}
