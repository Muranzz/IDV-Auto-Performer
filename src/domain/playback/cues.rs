use super::*;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CueOptions {
    pub predict: bool,
    pub lead_ms: i32,
    pub split_held: bool,
    pub attack_ms: i32,
    pub ruler: bool,
}
impl Default for CueOptions {
    fn default() -> Self {
        Self {
            predict: false,
            lead_ms: 0,
            split_held: false,
            attack_ms: 160,
            ruler: true,
        }
    }
}

/// 同一按键重奏时从新起音重新计时，预提示独立存在，不覆盖仍按住的键。
#[derive(Default)]
pub struct KeyCues {
    pub held: Vec<char>,
    pub fresh: Vec<char>,
    pub next: Vec<char>,
    pub next_at: Option<i64>,
}

impl KeyCues {
    pub fn active(&self, key: char) -> bool {
        self.fresh.contains(&key) || self.held.contains(&key)
    }
}

/// 载入谱面时预计算重复按键的松开间隔。播放期间每键只需一次二分。
#[derive(Default)]
pub struct KeyIndex {
    windows: Vec<(char, Vec<(i64, i64)>)>,
    onsets: Vec<(i64, char)>,
}
impl KeyIndex {
    pub fn new(notes: &[PlayNote]) -> Self {
        let mut index = Self::default();
        let mut sorted = notes.to_vec();
        sorted.sort_by_key(|n| n.delay);
        for n in &sorted {
            if let Some(k) = n.note {
                index.onsets.push((n.delay, k));
            }
        }
        let mut layout: Vec<_> = IDV_WHITE_KEYS
            .iter()
            .chain(IDV_BLACK_KEYS.iter())
            .map(|&(_, k)| k)
            .collect();
        for &(_, k) in &index.onsets {
            if !layout.contains(&k) {
                layout.push(k);
            }
        }
        for key in layout {
            let mut windows = Vec::<(i64, i64)>::new();
            for n in sorted.iter().filter(|n| n.note == Some(key)) {
                let end = n.delay + n.time.max(40);
                if let Some((start, old)) = windows.last_mut() {
                    if *start == n.delay {
                        *old = (*old).max(end);
                        continue;
                    }
                    *old = (*old).min((n.delay - 45).max(*start + 40));
                }
                windows.push((n.delay, end));
            }
            if !windows.is_empty() {
                index.windows.push((key, windows));
            }
        }
        index
    }
    pub fn active(&self, pos: i64) -> Vec<char> {
        self.windows
            .iter()
            .filter_map(|(key, w)| {
                let i = w.partition_point(|x| x.0 <= pos);
                (i > 0 && pos < w[i - 1].1).then_some(*key)
            })
            .collect()
    }
    #[cfg(test)]
    pub fn cues(&self, pos: i64, range: (i64, i64), looping: bool) -> KeyCues {
        self.configured_cues(
            pos,
            range,
            looping,
            1.,
            CueOptions {
                predict: true,
                split_held: true,
                ..Default::default()
            },
        )
    }

    pub fn configured_cues(
        &self,
        pos: i64,
        range: (i64, i64),
        looping: bool,
        speed: f32,
        options: CueOptions,
    ) -> KeyCues {
        let mut cues = KeyCues::default();
        for (key, w) in &self.windows {
            let i = w.partition_point(|x| x.0 <= pos);
            if i > 0 && pos < w[i - 1].1 {
                if !options.split_held || pos - w[i - 1].0 < options.attack_ms as i64 {
                    cues.fresh.push(*key);
                } else {
                    cues.held.push(*key);
                }
            }
        }
        if !options.predict {
            return cues;
        }
        let next = |from| {
            self.onsets
                .get(self.onsets.partition_point(|x| x.0 < from))
                .map(|n| n.0)
                .filter(|&at| at < range.1)
        };
        cues.next_at = next(pos.saturating_add(1).max(range.0)).or_else(|| {
            if looping {
                next(range.0)
            } else {
                None
            }
        });
        if let Some(at) = cues.next_at {
            // 提前量按实际听到的时间计算，循环时包含段尾和下一轮的前导休止。
            let distance = if at > pos {
                at - pos
            } else {
                (range.1 - pos).max(0) + at - range.0
            };
            if options.lead_ms == 0
                || distance as f32 <= options.lead_ms as f32 * normalize_speed(speed)
            {
                cues.next = self.upcoming(at);
            } else {
                cues.next_at = None;
            }
        }
        cues
    }

    pub fn upcoming(&self, pos: i64) -> Vec<char> {
        let i = self.onsets.partition_point(|x| x.0 < pos);
        let mut out = Vec::new();
        if let Some(&(start, _)) = self.onsets.get(i) {
            for &(_, key) in self.onsets[i..].iter().take_while(|x| x.0 == start) {
                let k = key.to_ascii_uppercase();
                if !out.contains(&k) {
                    out.push(k);
                }
            }
        }
        out
    }
}
#[cfg(test)]
pub(super) fn active_keys_at(notes: &[PlayNote], pos_ms: i64) -> Vec<char> {
    KeyIndex::new(notes).active(pos_ms)
}
