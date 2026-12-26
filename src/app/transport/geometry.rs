#[cfg(test)]
use crate::domain::score::IDV_BLACK_KEYS;
use crate::domain::score::{ahk_num, IDV_WHITE_KEYS};
use eframe::egui;
#[cfg(test)]
use egui::Pos2;
use egui::Rect;

pub(in crate::app) fn format_speed_label(speed: f32) -> String {
    format!("{}x", ahk_num(speed as f64, 2))
}

/// Map a horizontal pointer coordinate on the progress bar to source ms.
pub(in crate::app) fn bar_x_to_ms(x: f32, bar_left: f32, bar_width: f32, total_ms: i64) -> i64 {
    if bar_width <= 0.0 || total_ms <= 0 {
        return 0;
    }
    let f = ((x - bar_left) / bar_width).clamp(0.0, 1.0) as f64;
    (f * total_ms as f64).round_ties_even() as i64
}

/// Inverse of `bar_x_to_ms`: map source ms to x coordinate on the bar.
pub(in crate::app) fn ms_to_bar_x(ms: i64, bar_left: f32, bar_width: f32, total_ms: i64) -> f32 {
    if total_ms <= 0 || bar_width <= 0.0 {
        return bar_left;
    }
    let f = (ms as f64 / total_ms as f64).clamp(0.0, 1.0) as f32;
    bar_left + f * bar_width
}

/// Rectangle of the `idx`-th (0..21) white key inside `rect`.
pub(in crate::app) fn white_key_rect(idx: usize, rect: Rect) -> Rect {
    let w = rect.width() / IDV_WHITE_KEYS.len() as f32;
    Rect::from_min_size(
        egui::pos2(rect.left() + idx as f32 * w, rect.top()),
        egui::vec2(w, rect.height()),
    )
}

/// Rectangle of a black key (MIDI pitch) overlaid on the octave boundary.
pub(in crate::app) fn black_key_rect(midi: u8, rect: Rect) -> Option<Rect> {
    let wi = IDV_WHITE_KEYS.iter().position(|(m, _)| *m == midi - 1)?;
    let w = rect.width() / IDV_WHITE_KEYS.len() as f32;
    let bx = rect.left() + (wi + 1) as f32 * w;
    let bw = (w * 0.56).max(6.0);
    Some(Rect::from_min_size(
        egui::pos2(bx - bw / 2.0, rect.top()),
        egui::vec2(bw, rect.height() * 0.60),
    ))
}

#[cfg(test)]
/// Hit-test a point on the 36-key keyboard (black keys take precedence over
/// white keys because they are drawn on top). Returns `(midi_pitch, key_char)`.
/// Exposed for layout unit tests; interactive hit-testing uses per-key egui
/// widgets so hover cursor styling works per key.
fn keyboard_hit_test(pos: Pos2, rect: Rect) -> Option<(u8, char)> {
    for &(midi, key) in &IDV_BLACK_KEYS {
        if let Some(r) = black_key_rect(midi, rect) {
            if r.contains(pos) {
                return Some((midi, key));
            }
        }
    }
    for (i, &(midi, key)) in IDV_WHITE_KEYS.iter().enumerate() {
        if white_key_rect(i, rect).contains(pos) {
            return Some((midi, key));
        }
    }
    None
}

#[cfg(test)]
pub(in crate::app) fn average_ms_per_beat(total_ms: i64, total_beats: f64) -> f64 {
    if total_beats.is_finite() && total_beats > 0.05 && total_ms > 0 {
        let v = total_ms as f64 / total_beats;
        if v.is_finite() && v > 1.0 {
            return v;
        }
    }
    750.0 // default bpm=80 -> 750 ms per beat
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bar_mapping_roundtrips_and_clamps() {
        assert_eq!(bar_x_to_ms(50.0, 0.0, 100.0, 10_000), 5_000);
        assert_eq!(bar_x_to_ms(-20.0, 0.0, 100.0, 10_000), 0);
        assert_eq!(bar_x_to_ms(150.0, 0.0, 100.0, 10_000), 10_000);
        assert!((ms_to_bar_x(5_000, 100.0, 200.0, 10_000) - 200.0).abs() < 1e-4);
        assert!((ms_to_bar_x(20_000, 100.0, 200.0, 10_000) - 300.0).abs() < 1e-4);
    }

    #[test]
    fn speed_labels_are_compact() {
        assert_eq!(format_speed_label(1.0), "1x");
        assert_eq!(format_speed_label(0.5), "0.5x");
        assert_eq!(format_speed_label(1.25), "1.25x");
        assert_eq!(format_speed_label(2.0), "2x");
    }

    #[test]
    fn keyboard_geometry_hits_all_36_keys_without_cross_talk() {
        let rect = Rect::from_min_size(egui::pos2(20.0, 30.0), egui::vec2(700.0, 90.0));
        for (i, &(midi, key)) in IDV_WHITE_KEYS.iter().enumerate() {
            let r = white_key_rect(i, rect);
            // Probe near bottom of white key where black keys never overlap.
            let pt = egui::pos2(r.center().x, r.bottom() - 6.0);
            assert_eq!(keyboard_hit_test(pt, rect), Some((midi, key)));
        }
        for &(midi, key) in &IDV_BLACK_KEYS {
            let r = black_key_rect(midi, rect).expect("black key belongs to layout");
            assert_eq!(keyboard_hit_test(r.center(), rect), Some((midi, key)));
        }
    }

    #[test]
    fn average_beat_duration_matches_tempo_and_fallback() {
        assert!((average_ms_per_beat(15_000, 20.0) - 750.0).abs() < 1e-6);
        assert!((average_ms_per_beat(12_000, 24.0) - 500.0).abs() < 1e-6);
        assert_eq!(average_ms_per_beat(0, 0.0), 750.0);
    }
}
