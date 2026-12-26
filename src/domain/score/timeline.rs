use super::*;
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
