use super::*;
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
        if matches!(e.tuplet, Some((0, _))) && mode != FollowTextMode::Staff {
            self.add("{", 0, 0);
        }
        let a = self.text.len();
        let chord = e.kind == EventKind::Chord;
        let mut rhythm = Rhythm::of(e.beat_dur, e.tuplet);
        let mut dashes = 0;
        if e.beat_dur >= 2. {
            dashes = (e.beat_dur.floor() as usize).saturating_sub(1).min(64);
            rhythm = Rhythm::of(e.beat_dur - dashes as f64, None);
        }
        if chord {
            self.add("(", rhythm.flags, 0);
        }
        let dots = ".".repeat(rhythm.dots as usize);
        for n in &e.notes {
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
        if chord {
            self.add(")", 0, 0);
            if !dots.is_empty() {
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

fn reserve(e: &ScoreEvent, mode: FollowTextMode, stacked: bool) -> f32 {
    let accidental = e.notes.iter().filter(|n| n.nt.semitone.is_some()).count() as f32;
    if mode == FollowTextMode::Staff {
        19. + accidental * 9.
            + if e.notes.len() > 1 { 9. } else { 0. }
            + if Rhythm::of(e.beat_dur, e.tuplet).dots > 0 {
                10.
            } else {
                0.
            }
    } else if stacked && e.kind == EventKind::Chord && e.notes.len() <= 6 {
        32. + accidental.min(1.) * 9. + (e.beat_dur.floor() - 1.).clamp(0., 64.) as f32 * 18.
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
    stacked: bool,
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
    };
    while i < ev.len() && out.len() < limit {
        let first = &ev[i];
        let row = &score.lines[first.line];
        let mut end = i + 1;
        while end < ev.len()
            && ev[end].measure == first.measure
            && score.lines[ev[end].line].layout_line == row.layout_line
        {
            end += 1;
        }
        let sum = |slice: &[ScoreEvent]| slice.iter().map(|e| e.beat_dur).sum::<f64>();
        let space =
            |slice: &[ScoreEvent]| slice.iter().map(|e| reserve(e, mode, stacked)).sum::<f32>();
        let max_b = match mode {
            FollowTextMode::Staff => STAFF_SYSTEM_BEATS,
            _ if row.explicit || row.meter.is_some() => f64::INFINITY,
            _ => JIANPU_NO_BAR_TARGET_BEATS,
        };
        let bar_width = space(&ev[i..end]) + 16.;
        let bar_beats = sum(&ev[i..end]);
        let split_line = i > start && score.lines[ev[start].line].layout_line != row.layout_line;
        let full = i > start
            && (match mode {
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
        used += 16.;
        while i < end && out.len() < limit {
            let next = (i + ev[i].tuplet.map_or(1, |(_, n)| n)).min(end);
            let w = space(&ev[i..next]);
            let b = sum(&ev[i..next]);
            let too_long = beats + b > max_b + 1e-6;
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

#[cfg(test)]
pub fn from_score(score: &Score, mode: FollowTextMode, width: f32, limit: usize) -> ScorePreview {
    layout(score, mode, width, limit, false)
}

pub fn layout(
    score: &Score,
    mode: FollowTextMode,
    width: f32,
    limit: usize,
    stacked: bool,
) -> ScorePreview {
    let mut preview = ScorePreview::default();
    let mut accidental_state = std::collections::BTreeMap::new();
    let mut last_bar = None;
    let mut last_key = None;
    let mut bar_start = 0.;
    let mut previous_arp = None::<(usize, usize)>;
    for range in segments(score, mode, width, limit, stacked) {
        let slice = &score.events[range.clone()];
        let row = &score.lines[slice[0].line];
        let (ks, tonic, base, key_label) = key_sig_for_base(row.base, row.key.as_deref());
        let alters = key_alters_for_sig(ks);
        let pulse = match row.meter {
            Some((n, 8)) if n >= 6 && n % 3 == 0 => 1.5,
            Some((_, d)) => 4. / d as f64,
            None => 1.,
        };
        let mut m = PreviewMeasure {
            final_line: range.end == score.events.len(),
            ends_bar: score
                .events
                .get(range.end)
                .is_none_or(|next| next.measure != slice.last().unwrap().measure),
            show_meter: preview
                .measures
                .last()
                .is_none_or(|prev| prev.meter != row.meter),
            staff_key_sig: ks,
            staff_key_label: key_label,
            meter: row.meter,
            ..Default::default()
        };
        let mut tokens = Tokens::default();
        let mut positions = Vec::new();
        let mut weight = 0.;
        let mut barlines = Vec::new();
        let mut previous_source = None;
        let card = preview.measures.len();
        for (i, e) in slice.iter().enumerate() {
            let source = &score.lines[e.line];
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
            if i > 0 && new_bar {
                barlines.push(i);
            }
            // 变速处接续原文，只有实际小节边界才显示分隔符。
            for line in e.line..=e.last_line {
                let bar = if line == e.line { e.bar } else { 0 };
                if previous_source == Some((line, bar)) {
                    continue;
                }
                previous_source = Some((line, bar));
                if !score.lines[line].has_events {
                    continue;
                }
                let row = &score.lines[line];
                if let Some(s) = row
                    .bars
                    .get(bar)
                    .filter(|s| !s.is_empty() && s.len() < 1024)
                {
                    if !m.raw_source.is_empty() {
                        m.raw_source.push_str(if new_bar && line == e.line {
                            " | "
                        } else {
                            " "
                        });
                    }
                    m.raw_source.push_str(s);
                }
            }
            let (mut a, mut b) = tokens.append(e, mode);
            if mode != FollowTextMode::Staff {
                if e.notes.len() <= 6 {
                    m.stacked_rows = m.stacked_rows.max(e.notes.len());
                }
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
                && (source.explicit || source.meter.is_some())
                && end_bar
            {
                tokens.add("|", 0, 0);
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
                pulse: (
                    e.measure,
                    ((e.start_beat - bar_start + 1e-6) / pulse).floor() as i64,
                ),
                tuplet: e.tuplet,
                beats: e.beat_dur,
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
        for (group, g) in m.groups.iter().enumerate() {
            preview.index.push(Cursor {
                start: g.start_ms,
                through: 0.,
                card,
                group,
            });
        }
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
        &crate::domain::score::parse_sheet(content, 0).score,
        mode,
        1200.,
        max_measures,
    )
}
