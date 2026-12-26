use super::*;
/// 覆盖 MIDI 0..127。优先让最多原音进键盘，其次减少极端折叠和整体移调。
pub(super) fn auto_shift(notes: &[MidiNoteEvent]) -> i32 {
    let mut histogram = [0usize; 128];
    for n in notes {
        histogram[n.pitch as usize] += 1;
    }
    (-5..=6)
        .map(|oct| oct * 12_i32)
        .min_by_key(|&shift| {
            let mut outside = 0;
            let mut distance = 0;
            for (i, &count) in histogram.iter().enumerate() {
                let p = i as i32 + shift;
                let d = p.abs_diff(p.clamp(RANGE_LOW, RANGE_HIGH)) as usize;
                if d > 0 {
                    outside += count;
                    distance += count * d.div_ceil(12);
                }
            }
            (outside, distance, shift.abs(), -shift)
        })
        .unwrap()
}

pub(super) fn snap_tick(beat: f64, grid: u32) -> i64 {
    (beat * grid as f64).round_ties_even() as i64 * (16 / grid as i64)
}

/// 仅重排越界音。先为原位音预留键位，再在同音级的三个八度间选择。
/// 同时同音的重复轨仍合并，原声部的同音重奏仍优先重用原键。
/// 用实际松键时间判定占用，避免切换踏板选项导致旋律跳到另一个八度。
pub(super) fn resolve_octaves(
    notes: &mut [MidiNoteEvent],
    original: &[u8],
    releases: &[f64],
    shift: i32,
    grid: u32,
    mode: ConvertMode,
) -> usize {
    let mut natural: [Vec<i64>; 128] = std::array::from_fn(|_| Vec::new());
    let mut order: Vec<_> = (0..notes.len()).collect();
    let folded = |i: usize| !(RANGE_LOW..=RANGE_HIGH).contains(&(original[i] as i32 + shift));
    order.sort_by_key(|&i| (snap_tick(notes[i].start_beat, grid), folded(i), original[i]));
    for &i in &order {
        if !folded(i) {
            natural[notes[i].pitch as usize].push(snap_tick(notes[i].start_beat, grid));
        }
    }
    let mut occupied = [(-1_i64, 0_i64, 0_u8); 128];
    let mut moved = 0;
    let mut last = None;
    for i in order {
        let n = &mut notes[i];
        let at = snap_tick(n.start_beat, grid);
        let release = snap_tick(releases[i], grid).max(at + 16 / grid as i64);
        let src = original[i];
        let nearest = n.pitch as usize;
        let key = match last {
            Some((start, pitch, k)) if (start, pitch) == (at, src) => k,
            _ if !folded(i) => nearest,
            _ => {
                let low = RANGE_LOW as usize + nearest % 12;
                [low, low + 12, low + 24]
                    .into_iter()
                    .min_by_key(|&k| {
                        let (start, off, owner) = occupied[k];
                        let future = &natural[k];
                        let next = future
                            .get(future.partition_point(|&t| t <= at))
                            .copied()
                            .unwrap_or(i64::MAX);
                        // 同一时刻优先分开起音，再减少实际按键冲突，最后选择最近的八度。
                        let overlap = if mode == ConvertMode::Polyphonic {
                            (if owner != src { (off - at).max(0) } else { 0 })
                                + (release - next).max(0)
                        } else {
                            0
                        };
                        (start == at, overlap, k.abs_diff(nearest))
                    })
                    .unwrap()
            }
        };
        let (start, off, _) = occupied[key];
        occupied[key] = (
            at,
            if start == at {
                off.max(release)
            } else {
                release
            },
            src,
        );
        last = Some((at, src, key));
        n.pitch = key as u8;
        moved += usize::from(key != nearest);
    }
    moved
}

/// 调号名大小写规范化，返回 `KEY_NAMES` 中的规范名。
pub(super) fn normalize_key(k: &str) -> Option<String> {
    let upper = k.trim().to_ascii_uppercase();
    KEY_NAMES
        .iter()
        .find(|&&n| n.to_ascii_uppercase() == upper)
        .map(|n| n.to_string())
}

/// 按音级权重选调：选非音阶音总权重最小的大调（并列时按 [`KEY_NAMES`] 顺序）。
pub(super) fn choose_key(notes: &[MidiNoteEvent]) -> String {
    let mut weights = [0.0f64; 12];
    for n in notes {
        weights[(n.pitch % 12) as usize] += n.dur_beats.max(1.0);
    }
    let mut best_idx = 0usize;
    let mut best_score = (f64::INFINITY, usize::MAX);
    for (ki, &tonic) in KEY_PC.iter().enumerate() {
        let in_scale: Vec<bool> = (0..12)
            .map(|pc| MAJOR_SCALE.iter().any(|s| (tonic + s) % 12 == pc))
            .collect();
        let outside: f64 = weights
            .iter()
            .enumerate()
            .filter(|(pc, _)| !in_scale[*pc])
            .map(|(_, w)| *w)
            .sum();
        let score = (outside, ki);
        if score < best_score {
            best_score = score;
            best_idx = ki;
        }
    }
    KEY_NAMES[best_idx].to_string()
}
