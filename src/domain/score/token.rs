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
pub(crate) struct NoteToken {
    pub(crate) arpeggio: bool,
    pub(crate) tied: bool,
    pub(crate) offs: i32,
    pub(crate) digit: usize,
    pub(crate) semitone: Option<i32>,
    pub(crate) len: String,
}

/// Match `^(~)?(-*|\+*)([0-7])(#|b)?((?:/|-|\.)*)\s?$` (case-insensitive).
pub(crate) fn parse_note_token(tok: &str) -> Option<NoteToken> {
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
        tied: false,
        arpeggio,
        offs,
        digit: (digit_byte - b'0') as usize,
        semitone,
        len: len.to_string(),
    })
}

/// `extra_length_parser(basetime, src)`
pub(crate) fn extra_length_parser(beat_time: f64, mut basetime: f64, src: &str) -> f64 {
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
pub(crate) fn find_key_marker(line: &str) -> Option<String> {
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
pub(crate) fn find_bpm(line: &str) -> Option<i32> {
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
pub(crate) fn find_rollback(line: &str) -> Option<f64> {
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

pub(crate) fn parse_right_bracket(tok: &str) -> Option<(u8, &str)> {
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
