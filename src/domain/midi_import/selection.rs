use super::{MidiNoteEvent, ParsedMidiFile};
pub fn smart_track(file: &ParsedMidiFile, channel: Option<u8>, skip_drums: bool) -> Option<usize> {
    file.track_infos
        .iter()
        .filter_map(|t| {
            let mut count = 0.;
            let mut pitch = 0.;
            let mut distinct = 0.;
            let mut previous = None;
            for n in &file.tracks[t.index] {
                if !allowed(n, channel, skip_drums) {
                    continue;
                }
                count += 1.;
                pitch += n.pitch as f64;
                if previous != Some(n.start_beat) {
                    distinct += 1.;
                }
                previous = Some(n.start_beat);
            }
            if count == 0. {
                return None;
            }
            let name = t.name.to_ascii_lowercase();
            let hint = if ["melody", "lead", "vocal", "旋律"]
                .iter()
                .any(|s| name.contains(s))
            {
                25.
            } else {
                0.
            };
            let percussion = file.tracks[t.index].iter().all(|n| n.channel == 9);
            let score = pitch / count + distinct / count * 20. + count.ln() * 4. + hint
                - if percussion { 100. } else { 0. };
            Some((t.index, score))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|v| v.0)
}

pub(super) fn allowed(n: &MidiNoteEvent, channel: Option<u8>, skip: bool) -> bool {
    channel.map_or(true, |ch| n.channel == ch) && !(skip && n.channel == 9)
}
