use super::*;
#[derive(Debug)]
pub(super) struct Attack {
    pub(super) at: i64,
    pub(super) ends: BTreeMap<u8, i64>,
    pub(super) source: f64,
}
pub(super) fn quantize(
    notes: &[MidiNoteEvent],
    pitches: &[u8],
    releases: &[f64],
    grid: u32,
    mode: ConvertMode,
    stats: &mut ConvertResult,
) -> Vec<Attack> {
    let step = 16 / grid as i64;
    let snap = |b: f64| snap_tick(b, grid);
    let mut starts = BTreeMap::<i64, Vec<usize>>::new();
    for (i, n) in notes.iter().enumerate() {
        starts.entry(snap(n.start_beat)).or_default().push(i);
    }
    let mut groups = Vec::new();
    let mut previous = None::<(u8, usize)>;
    let mut starts = starts.into_iter().peekable();
    while let Some((at, mut ids)) = starts.next() {
        if mode == ConvertMode::Melody {
            // 优先高声部，同时避免折叠和弦造成突然的跨八度跳进。
            let best = *ids
                .iter()
                .max_by_key(|&&i| {
                    let p = pitches[i] as i32;
                    let continuity = previous.map_or(0, |(old, tr)| {
                        (p - old as i32).abs().min(24) - if notes[i].track == tr { 5 } else { 0 }
                    });
                    2 * p - continuity + notes[i].velocity as i32 / 20
                })
                .unwrap();
            previous = Some((pitches[best], notes[best].track));
            stats.filtered_notes += ids.len() - 1;
            ids = vec![best];
        }
        let source = notes[ids[0]].start_beat;
        let mut ends = BTreeMap::<u8, i64>::new();
        for &i in &ids {
            let n = &notes[i];
            let end = snap(n.start_beat + n.dur_beats).max(at + step);
            let p = ends.entry(n.pitch).or_default();
            *p = (*p).max(end);
        }
        stats.merged_notes += ids.len() - ends.len();
        if mode != ConvertMode::Polyphonic {
            let mut end = *ends.values().max().unwrap();
            if let Some((next, _)) = starts.peek() {
                end = end.min(*next);
            }
            for x in ends.values_mut() {
                *x = end;
            }
        }
        stats.kept_notes += ends.len();
        groups.push(Attack { at, ends, source });
    }
    // 同键再次起音必须先结束前音，尤其是踏板或音域折叠后。
    let mut next = [i64::MAX; 128];
    for group in groups.iter_mut().rev() {
        for (&p, end) in &mut group.ends {
            *end = (*end).min(next[p as usize]);
            next[p as usize] = group.at;
        }
    }
    for (n, &release) in notes.iter().zip(releases) {
        let s = snap(n.start_beat);
        let i = groups.binary_search_by_key(&s, |a| a.at).unwrap();
        if let Some(&end) = groups[i].ends.get(&n.pitch) {
            let d = snap(n.start_beat + n.dur_beats).max(s + step);
            stats.shortened_notes += usize::from(end < d);
            stats.shortened_pedal_tails +=
                usize::from(end < d && end >= snap(release).max(s + step));
            stats.lengthened_notes += usize::from(end > d);
        }
    }
    stats.chord_count = groups.len();
    groups
}
