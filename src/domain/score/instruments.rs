use super::*;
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
pub(crate) const BASE_OFFSET: [i32; 8] = [0, 0, 2, 4, 5, 7, 9, 11];

const NOTE_DATA_AHK: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/assets/data/midi_data.ahk"
));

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

/// 直接沿用 MIDI Program 编号，包含合成器和音效在内的所有 GM 预设。
pub fn selectable_instruments() -> impl Iterator<Item = (usize, &'static str)> {
    midi_data()
        .instruments
        .iter()
        .map(String::as_str)
        .enumerate()
}

/// Resolve `1=<key>` against NoteData with the original AHK call
/// `RegExMatch(NoteData, "(\d\d?\d?)\s" key "\s", q)` — note there is no `i`
/// option, so the comparison is case-sensitive and a key like `c` or `B`
/// (the last line has no trailing whitespace) simply does not match.
pub(crate) fn note_base_for_key(key: &str) -> Option<i32> {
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
