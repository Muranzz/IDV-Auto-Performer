use super::*;
// ---------------------------------------------------------------------------
// 时值后缀表（`/` 减半、`-` 延一拍、`.` 附点）
// ---------------------------------------------------------------------------

static DUR_TABLE: OnceLock<HashMap<u32, String>> = OnceLock::new();

pub(super) fn dur_table() -> &'static HashMap<u32, String> {
    DUR_TABLE.get_or_init(build_dur_table)
}

fn build_dur_table() -> HashMap<u32, String> {
    let mut best: HashMap<u32, String> = HashMap::new();
    best.insert(16, String::new()); // 1 拍 = 16/16
                                    // 仅生成规范的二进制音值和附点，不用枚举近千种等价后缀。
    for flags in 0..=4 {
        let base = 16u32 >> flags;
        for dots in 0..=3 {
            if base % (1 << dots) == 0 {
                let value = 2 * base - (base >> dots);
                best.insert(value, format!("{}{}", "/".repeat(flags), ".".repeat(dots)));
            }
        }
    }
    for beats in 2..=16u32 {
        best.insert(16 * beats, "-".repeat(beats as usize - 1));
    }
    best
}

/// 精确匹配 `k16`（1/16 拍单位）的后缀。
pub(super) fn suffix_for(k16: u32) -> Option<&'static str> {
    dur_table().get(&k16).map(|s| s.as_str())
}

/// 计算某个 MIDI 音高在指定调号基准下的简谱 token（不含时值后缀）。
pub(super) fn pitch_token(pitch: u8, base: i32) -> String {
    let rel = pitch as i32 - base;
    let octave = rel.div_euclid(12);
    let within = rel.rem_euclid(12) as usize;
    let (digit, acc) = CHROMATIC[within];
    let prefix = if octave > 0 {
        "+".repeat(octave as usize)
    } else if octave < 0 {
        "-".repeat((-octave) as usize)
    } else {
        String::new()
    };
    format!("{prefix}{digit}{acc}")
}

/// 单音三连音用原生花括号表达。只在三个起音均贴合三等分且时值连续时启用。
pub(super) fn triplet(groups: &[Attack], at: i64, limit: i64) -> bool {
    if at % 16 != 0
        || groups.len() < 3
        || limit < at + 16
        || groups.get(3).is_some_and(|g| g.at < at + 16)
    {
        return false;
    }
    groups[..3].iter().enumerate().all(|(i, g)| {
        let end = groups
            .get(i + 1)
            .filter(|_| i < 2)
            .map_or(at + 16, |g| g.at);
        g.ends.len() == 1
            && (g.source - at as f64 / 16. - i as f64 / 3.).abs() < 0.035
            && *g.ends.values().next().unwrap() == end
    })
}

pub(super) fn render(
    groups: &[Attack],
    opts: &ConvertOptions,
    tempos: &BTreeMap<i64, u32>,
    meters: &BTreeMap<i64, (u8, u8)>,
    keys: &BTreeMap<i64, String>,
    stats: &mut ConvertResult,
) -> Result<(String, Vec<usize>), String> {
    let finish = groups
        .iter()
        .flat_map(|g| g.ends.values())
        .copied()
        .max()
        .ok_or("没有音符")?;
    stats.total_beats = finish as f64 / 16.;
    let changes: BTreeSet<i64> = tempos
        .keys()
        .chain(meters.keys())
        .chain(keys.keys())
        .copied()
        .collect();
    let mut s = String::new();
    let mut at = 0;
    let mut i = 0;
    let mut base = 60;
    let mut bar = 0;
    let mut bar_length = 64;
    let mut bars = 0;
    let mut active = BTreeMap::<u8, (i64, i64)>::new();
    let mut tied = false;
    let mut triples = Vec::new();
    while at < finish {
        if s.len() >= crate::domain::document::format::MAX_SHEET_BYTES {
            return Err("转换结果超过 256 KB，请减少导入轨道或使用单旋律".into());
        }
        if at == bar || meters.contains_key(&at) {
            if at > 0 {
                bars += 1;
                s.push_str(if bars % 4 == 0 { "|\n" } else { "| " });
            }
            if let Some((n, d)) = meters.get(&at) {
                bar_length = 64 * (*n as i64) / (*d as i64);
            }
            bar = at + bar_length;
        }
        if changes.contains(&at) {
            if !s.is_empty() && !s.ends_with('\n') {
                s.push('\n');
            }
            if let Some(k) = keys.get(&at) {
                base = 60 + KEY_PC[KEY_NAMES.iter().position(|name| *name == k).unwrap()] as i32;
                let marker = if k == "B" { "B5" } else { k };
                s.push_str(&format!("1={marker}\n"));
            }
            if let Some(bpm) = tempos.get(&at) {
                s.push_str(&format!("bpm={bpm}\n"));
            }
            if let Some((n, d)) = meters.get(&at) {
                s.push_str(&format!("meter={n}/{d}\n"));
            }
        }
        let boundary = changes
            .range(at + 1..)
            .next()
            .copied()
            .unwrap_or(finish)
            .min(bar)
            .min(finish);
        active.retain(|_, (_, end)| *end > at);
        if let Some(g) = groups.get(i).filter(|g| g.at == at) {
            if opts.triplets && active.is_empty() && triplet(&groups[i..], at, boundary) {
                s.push_str("{ ");
                for a in &groups[i..i + 3] {
                    s.push_str(&pitch_token(*a.ends.keys().next().unwrap(), base));
                    s.push(' ');
                }
                s.push_str("} ");
                triples.push(i);
                i += 3;
                at += 16;
                continue;
            }
            for (&p, &end) in &g.ends {
                active.insert(p, (at, end));
            }
            i += 1;
        }
        let next = groups.get(i).map_or(boundary, |g| g.at.min(boundary));
        let end = active
            .values()
            .map(|&(_, end)| end)
            .min()
            .unwrap_or(next)
            .min(next);
        let length = end - at;
        if length <= 0 {
            return Err("量化后出现无效音符时值".into());
        }
        // 用可精确回读的时值拆分，持续音由 & 接续，不以静音补尾。
        let k = crate::domain::score::NOTATED_LENGTHS
            .into_iter()
            .find(|&k| k <= length)
            .unwrap();
        let suffix = suffix_for(k as u32).ok_or("未能表示音符时值")?;
        if active.is_empty() {
            s.push_str("-------1");
        } else {
            if active.len() > 1 {
                s.push_str("( ");
            }
            for (j, (&pitch, &(start, _))) in active.iter().enumerate() {
                if j > 0 {
                    s.push(' ');
                }
                if start < at {
                    s.push_str("& ");
                    tied = true;
                }
                s.push_str(&pitch_token(pitch, base));
            }
            if active.len() > 1 {
                s.push_str(" )");
            }
        }
        s.push_str(suffix);
        s.push(' ');
        at += k;
    }
    s.push_str("|\n");
    if tied {
        stats.warnings.insert(
            0,
            "含 & 延音，请用本程序播放，旧版 DoMiSo 可能重复起音".into(),
        );
    }
    if !triples.is_empty() {
        stats
            .warnings
            .push(format!("识别出 {} 组三连音", triples.len()));
    }
    Ok((s, triples))
}

// 单元测试
// ---------------------------------------------------------------------------
