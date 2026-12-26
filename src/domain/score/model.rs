use super::*;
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

/// 播放、按键与两种谱面共享同一次语法解析的结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EventKind {
    Single,
    Chord,
    MpItem,
}

#[derive(Debug, Clone)]
pub(crate) struct ScoreNote {
    pub nt: NoteToken,
    pub tune: i32,
}

#[derive(Debug, Clone)]
pub(crate) struct ScoreEvent {
    pub kind: EventKind,
    pub notes: Vec<ScoreNote>,
    pub start_ms: f64,
    pub dur_ms: f64,
    pub beat_dur: f64,
    pub start_beat: f64,
    pub line: usize,
    pub last_line: usize,
    pub bar: usize,
    pub measure: usize,
    pub tuplet: Option<(usize, usize)>,
    pub is_rest: bool,
    pub silent: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct ScoreLine {
    /// 变速指令可将同一谱行分成多个源码行，原行号仍用于回查谱面文本。
    pub layout_line: usize,
    pub has_events: bool,
    pub key: Option<String>,
    pub base: i32,
    pub meter: Option<(u8, u8)>,
    pub bars: Vec<String>,
    pub explicit: bool,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Score {
    pub lines: Vec<ScoreLine>,
    pub events: Vec<ScoreEvent>,
    pub tempos: Vec<(f64, f64, f64)>, // 起始拍、起始毫秒、每拍毫秒
}

/// 单位为 1/16 拍。按从长到短的顺序选可独立记谱的基本音值。
pub(crate) const NOTATED_LENGTHS: [i64; 16] =
    [64, 48, 32, 28, 24, 16, 15, 14, 12, 8, 7, 6, 4, 3, 2, 1];

impl Score {
    /// 播放事件已建立，此处只拆分谱面。拍号有效时换行和速度指令不结束小节。
    pub(super) fn prepare_notation(&mut self) {
        let mut measure = 0;
        let mut end = 0.;
        let mut previous = None::<(usize, usize)>;
        let events = std::mem::take(&mut self.events);
        self.events.reserve(events.len());
        for mut e in events {
            let line = &self.lines[e.line];
            let length = line
                .meter
                .map_or(f64::INFINITY, |(n, d)| n as f64 * 4. / d as f64);
            let boundary = previous.map_or(true, |(l, b)| {
                if l == e.line {
                    b != e.bar
                } else {
                    (line.meter.is_none() && line.layout_line != self.lines[l].layout_line)
                        || line.meter != self.lines[l].meter
                        || e.bar > 0
                        || b + 1 < self.lines[l].bars.len()
                }
            });
            previous = Some((e.line, e.bar));
            if boundary || e.start_beat >= end - 1e-7 && e.tuplet.map_or(true, |(i, _)| i == 0) {
                measure += 1;
                end = e.start_beat + length;
            }
            e.measure = measure;
            // 连音组与琶音沿用原比例。限制单事件扩展量，防止异常长的后缀放大内存。
            let ticks = e.beat_dur * 16.;
            if e.tuplet.is_none() && !e.notes[0].nt.arpeggio && (ticks - ticks.round()).abs() < 1e-6
            {
                let mut remaining = ticks.round() as i64;
                for _ in 0..64 {
                    let available = remaining.min(((end - e.start_beat) * 16.).round() as i64);
                    let Some(&part) = NOTATED_LENGTHS.iter().find(|&&k| k <= available) else {
                        break;
                    };
                    if part == remaining {
                        break;
                    }
                    let mut first = e.clone();
                    first.beat_dur = part as f64 / 16.;
                    first.dur_ms = e.dur_ms * part as f64 / remaining as f64;
                    e.start_ms += first.dur_ms;
                    e.dur_ms -= first.dur_ms;
                    e.start_beat += first.beat_dur;
                    e.beat_dur -= first.beat_dur;
                    remaining -= part;
                    self.events.push(first);
                    for n in &mut e.notes {
                        n.nt.tied = !e.is_rest;
                    }
                    if e.start_beat >= end - 1e-7 {
                        measure += 1;
                        e.measure = measure;
                        end = e.start_beat + length;
                    }
                }
            }
            self.events.push(e);
        }
        self.join_tempo_fragments();
    }

    /// 速度指令把长音和静音切成碎片。只在小节内合并能用单个音值记谱的连续片段。
    /// 明确重奏、声部增减、连音组和手写分行都保留。毫秒时长取实际首尾时间。
    fn join_tempo_fragments(&mut self) {
        let mut read = 0;
        let mut write = 0;
        while read < self.events.len() {
            let first = &self.events[read];
            let mut last = read;
            let mut beats = first.beat_dur;
            if first.tuplet.is_none() && !first.notes[0].nt.arpeggio {
                // 只查看一枚全音符内最多 64 个量化片段。
                for j in read + 1..self.events.len().min(read + 64) {
                    let next = &self.events[j];
                    let prev = &self.events[j - 1];
                    beats += next.beat_dur;
                    if beats > 4. + 1e-6
                        || first.measure != next.measure
                        || self.lines[first.line].layout_line != self.lines[next.line].layout_line
                        || next.tuplet.is_some()
                        || next.notes[0].nt.arpeggio
                        || first.kind != next.kind
                        || first.silent != next.silent
                        || (prev.start_ms + prev.dur_ms - next.start_ms).abs() > 1e-5
                        || first.notes.len() != next.notes.len()
                        || !first.silent
                            && !first
                                .notes
                                .iter()
                                .zip(&next.notes)
                                .all(|(a, b)| b.nt.tied && a.tune == b.tune)
                    {
                        break;
                    }
                    if first.line != next.line
                        && NOTATED_LENGTHS
                            .iter()
                            .any(|&k| (beats * 16. - k as f64).abs() < 1e-6)
                    {
                        last = j;
                    }
                }
            }
            if last != read {
                let end = &self.events[last];
                let (beat, ms, line) = (
                    end.start_beat + end.beat_dur,
                    end.start_ms + end.dur_ms,
                    end.line,
                );
                let e = &mut self.events[read];
                e.beat_dur = beat - e.start_beat;
                e.dur_ms = ms - e.start_ms;
                e.last_line = line;
            }
            self.events.swap(write, read);
            write += 1;
            read = last + 1;
        }
        self.events.truncate(write);
    }

    pub fn beat_at(&self, pos: i64) -> f64 {
        let i = self.tempos.partition_point(|x| x.1 <= pos as f64);
        let (b, t, ms) = self
            .tempos
            .get(i.saturating_sub(1))
            .copied()
            .unwrap_or((0., 0., 750.));
        b + (pos as f64 - t) / ms
    }
    pub fn beat_ms(&self, beat: f64) -> i64 {
        let i = self.tempos.partition_point(|x| x.0 <= beat);
        let (b, t, ms) = self
            .tempos
            .get(i.saturating_sub(1))
            .copied()
            .unwrap_or((0., 0., 750.));
        (t + (beat - b) * ms).round_ties_even() as i64
    }
}

#[derive(Debug, Clone, Default)]
pub struct ParsedSheet {
    pub(crate) score: Score,
    pub duration_ms: i64,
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
