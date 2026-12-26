use super::*;
/// 基本时值和附点共同决定符头、符尾与简谱减时线。
#[derive(Clone, Copy, Debug)]
pub struct Rhythm {
    pub base: f64,
    pub dots: u8,
    pub flags: u8,
}
impl Rhythm {
    pub(super) fn of(beats: f64, tuplet: Option<(usize, usize)>) -> Self {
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
pub(super) fn key_sig_for_base(base: i32, marker: Option<&str>) -> (i32, usize, i32, String) {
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
pub(super) fn key_alters_for_sig(key_sig: i32) -> [i32; 7] {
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
pub(super) fn staff_head_for(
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
