//! MIDI 导入实验版：纯 Rust 标准 MIDI 文件（SMF）解析器 + MIDI → 简谱转换器。
//!
//! 仅依赖标准库与 `crate::domain::score`（现有简谱解析器），不调用外部进程、不引入新
//! Cargo 依赖。桌面与命令行通过导入服务调用本模块。
//!
//! 模块职责：
//! * [`parse_midi_bytes`]：解析 SMF 二进制，抽取出按轨道排列的音符事件；
//! * [`convert_midi_to_jianpu`]：把解析结果量化、分组并渲染为 `crate::domain::score`
//!   可直接解析的简谱文本（实验版，节奏 / 调号 / 和弦需人工校对）。

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::sync::OnceLock;

// ---------------------------------------------------------------------------
// 调号 / 音高常量
// ---------------------------------------------------------------------------

/// 12 个大调名（自动选调时的优先顺序，与 `tools/midi_to_jianpu.py` 一致）。
pub const KEY_NAMES: [&str; 12] = [
    "C", "G", "D", "A", "E", "F", "B", "F#", "A#", "D#", "G#", "C#",
];

/// [`KEY_NAMES`] 对应的主音音级（0=C … 11=B）。
const KEY_PC: [u8; 12] = [0, 7, 2, 9, 4, 5, 11, 6, 10, 3, 8, 1];

/// 大调音阶音级偏移。
const MAJOR_SCALE: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];

/// 半音 -> (简谱数字, 变音记号)，与 Python 参考实现的 `CHROMATIC` 一致。
const CHROMATIC: [(u8, &str); 12] = [
    (1, ""),
    (1, "#"),
    (2, ""),
    (3, "b"),
    (3, ""),
    (4, ""),
    (4, "#"),
    (5, ""),
    (5, "#"),
    (6, ""),
    (7, "b"),
    (7, ""),
];

/// 可演奏区间：C3(48) ..= B5(83)，与 `crate::domain::score` 的完整 36 键布局一致。
const RANGE_LOW: i32 = 48;
const RANGE_HIGH: i32 = 83;

// ---------------------------------------------------------------------------
// 公开数据结构
// ---------------------------------------------------------------------------

/// 一个抽出的音符事件（已按 tick 换算成拍）。
#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)]
pub struct MidiNoteEvent {
    /// 所属轨道在原文件中的下标。
    pub track: usize,
    /// MIDI 通道（0-based）。
    pub channel: u8,
    /// 起点（拍，以四分音符为一拍）。
    pub start_beat: f64,
    /// 时值（拍）。
    pub dur_beats: f64,
    /// MIDI 音高（0..=127）。
    pub pitch: u8,
    /// 力度（取自 NoteOn）。
    pub velocity: u8,
}

/// 有音符轨道的摘要信息。
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct TrackInfo {
    /// 轨道在原文件中的下标。
    pub index: usize,
    /// 轨道名（meta 0x03），缺省为 `轨道 {index}`。
    pub name: String,
    /// 音符数。
    pub note_count: usize,
    /// 最低音高。
    pub min_pitch: u8,
    /// 最高音高。
    pub max_pitch: u8,
}

/// 解析后的 MIDI 文件。
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ParsedMidiFile {
    /// SMF 格式号（0/1/2）。
    pub format: u16,
    /// 四分音符 tick 数（>0）；不支持 SMPTE 时分制。
    pub division: u16,
    /// 按原轨道下标排列的音符；无音符的轨道为空 `Vec`。
    pub tracks: Vec<Vec<MidiNoteEvent>>,
    /// 只包含有音符的轨道，按 `index` 升序。
    pub track_infos: Vec<TrackInfo>,
    /// tick 0 的有效 BPM，缺省为 120。
    pub initial_bpm: f64,
    /// tempo meta 事件总数。
    pub tempo_change_count: usize,
    // 保留轨号以区分 SMF 2 的独立序列。
    changes: Vec<(usize, i64, Change)>,
    pedals: BTreeMap<(usize, u8), Vec<(i64, i64)>>,
    repaired: usize,
}

/// 轨道选择方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum TrackSelect {
    /// 所有有音符的轨道。
    All,
    /// 第一条有音符的轨道，兼容旧命令行默认值。
    FirstMelody,
    Smart,
    /// 指定轨道下标。
    Track(usize),
}

/// 发音组渲染模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConvertMode {
    /// 依据音高、声部连续性和力度选择单音。
    Melody,
    /// 和弦：保留组内所有不同音高。
    Block,
    Polyphonic,
}

/// 转换参数。
#[derive(Debug, Clone)]
pub struct ConvertOptions {
    /// 选轨方式。
    pub track_select: TrackSelect,
    /// 和弦 / 旋律模式。
    pub mode: ConvertMode,
    /// `None` = 自动推断调号；`Some` 必须在 [`KEY_NAMES`] 中（大小写规范化后匹配）。
    pub key: Option<String>,
    /// `None` = 用 [`ParsedMidiFile::initial_bpm`]；最终 clamp 到 31..=599。
    pub bpm: Option<f64>,
    /// `None` = 自动整八度偏移（优先让最多音符落入 48..=83）；
    /// `Some(半音数)` = 直接使用该半音偏移。
    pub transpose: Option<i32>,
    /// `true` = 把区间外的音按八度折叠进 48..=83（统计 `folded_notes`）；
    /// `false` = 丢弃（统计 `dropped_notes`）。
    pub fold: bool,
    /// 每拍细分格数，仅支持 8 或 16（其他值归一化为 16）。
    pub grid: u32,
    pub sustain: bool,
    pub channel: Option<u8>,
    pub skip_drums: bool,
    pub triplets: bool,
    /// 曲目标题，用于首行注释。
    pub title: String,
}

impl Default for ConvertOptions {
    fn default() -> Self {
        Self {
            track_select: TrackSelect::FirstMelody,
            mode: ConvertMode::Block,
            key: None,
            bpm: None,
            transpose: None,
            fold: true,
            grid: 16,
            sustain: false,
            channel: None,
            skip_drums: false,
            triplets: true,
            title: "MIDI 导入".to_string(),
        }
    }
}

/// 转换结果。
#[derive(Debug, Clone)]
pub struct ConvertResult {
    /// 生成的简谱文本（含分隔线，可直接被 `crate::domain::score::parse_sheet` 解析）。
    pub jianpu: String,
    /// 实际采用的调号（`KEY_NAMES` 中的规范名）。
    pub key: String,
    /// 最终 BPM（31..=599）。
    pub bpm: u32,
    /// 实际应用的半音偏移（折叠前）。
    pub octave_shift: i32,
    /// 所选轨道 / 时间范围内的原始音符数（平移前）。
    pub original_notes: usize,
    /// 转换后保留并写入简谱的音符数。
    pub kept_notes: usize,
    /// 区间外被丢弃的音符数。
    pub dropped_notes: usize,
    /// 被折叠的源音数，跨越多个八度只计一次。
    pub folded_notes: usize,
    pub merged_notes: usize,
    pub filtered_notes: usize,
    pub shortened_notes: usize,
    /// shortened_notes 中只缩短踏板余音的数量。
    pub shortened_pedal_tails: usize,
    pub lengthened_notes: usize,
    /// 量化后的发音组（onset 组）数。
    pub chord_count: usize,
    /// 简谱总拍数（含组间休止）。
    pub total_beats: f64,
    /// 转换过程中的提示（如多处速度变化）。
    pub warnings: Vec<String>,
}

mod parse;
mod pitch;
mod quantize;
mod render;
pub(crate) use parse::parse_midi_bytes;
use parse::Change;
use pitch::*;
use quantize::*;
use render::*;
mod selection;
use selection::allowed;
pub(crate) use selection::smart_track;

pub fn convert_midi_to_jianpu(
    file: &ParsedMidiFile,
    opts: &ConvertOptions,
) -> Result<ConvertResult, String> {
    let selected: Vec<usize> = match opts.track_select {
        TrackSelect::Smart => smart_track(file, opts.channel, opts.skip_drums)
            .into_iter()
            .collect(),
        TrackSelect::FirstMelody => file
            .track_infos
            .first()
            .map(|t| t.index)
            .into_iter()
            .collect(),
        TrackSelect::All if file.format == 2 => {
            return Err("格式 2 的轨道为独立序列，请选择单独轨道".into())
        }
        TrackSelect::All => file.track_infos.iter().map(|t| t.index).collect(),
        TrackSelect::Track(i) => vec![i],
    };
    let mut original = Vec::new();
    let mut filtered_notes = 0;
    for &track in &selected {
        let notes = file.tracks.get(track).ok_or("指定轨道不存在")?;
        for n in notes {
            if !allowed(n, opts.channel, opts.skip_drums) {
                filtered_notes += 1;
                continue;
            }
            original.push(n.clone());
        }
    }
    if original.is_empty() {
        return Err("所选轨道和通道没有可演奏的音符".into());
    }
    let original_notes = original.len();
    let shift = opts.transpose.unwrap_or_else(|| auto_shift(&original));
    if !(-127..=127).contains(&shift) {
        return Err("移调超出允许范围".into());
    }
    let mut kept = Vec::new();
    let mut source_pitch = Vec::new();
    let mut releases = Vec::new();
    let mut dropped_notes = 0;
    let mut folded_notes = 0;
    for mut n in original {
        let mut p = n.pitch as i32 + shift;
        if !(RANGE_LOW..=RANGE_HIGH).contains(&p) {
            if !opts.fold {
                dropped_notes += 1;
                continue;
            }
            folded_notes += 1;
            while p < RANGE_LOW {
                p += 12;
            }
            while p > RANGE_HIGH {
                p -= 12;
            }
        }
        let release = n.start_beat + n.dur_beats;
        releases.push(release);
        if opts.sustain {
            let sequence = if file.format == 2 { n.track } else { 0 };
            if let Some(intervals) = file.pedals.get(&(sequence, n.channel)) {
                let tick = (release * file.division as f64).round() as i64;
                let i = intervals.partition_point(|&(_, end)| end <= tick);
                if let Some(&(start, end)) = intervals.get(i) {
                    if start <= tick {
                        n.dur_beats = end as f64 / file.division as f64 - n.start_beat;
                    }
                }
            }
        }
        source_pitch.push(n.pitch);
        n.pitch = p as u8;
        kept.push(n);
    }
    if kept.is_empty() {
        return Err("全部音符超出 36 键音域".into());
    }
    let mut warnings = Vec::new();
    let mut tempos = BTreeMap::from([(0, 120u32)]);
    let mut meters = BTreeMap::from([(0, (4u8, 4u8))]);
    let mut keys = BTreeMap::new();
    let mut speed_marks = 0;
    let mut minor = false;
    for &(track, tick, change) in &file.changes {
        if file.format == 2 && !selected.contains(&track) {
            continue;
        }
        let at = (tick as f64 * 16. / file.division as f64).round_ties_even() as i64;
        match change {
            Change::Tempo(us) => {
                speed_marks += 1;
                if opts.bpm.is_none() {
                    tempos.insert(
                        at,
                        (60_000_000. / us as f64).round_ties_even().clamp(31., 599.) as u32,
                    );
                }
            }
            Change::Meter(n, d) => {
                meters.insert(at, (n, d));
            }
            Change::Key(sf, is_minor) if opts.key.is_none() => {
                let pc = (sf as i32 * 7 + shift).rem_euclid(12) as u8;
                keys.insert(
                    at,
                    KEY_NAMES[KEY_PC.iter().position(|&x| x == pc).unwrap()].to_string(),
                );
                minor |= is_minor;
            }
            _ => {}
        }
    }
    if let Some(b) = opts.bpm {
        if !b.is_finite() || !(31.0..=599.0).contains(&b) {
            return Err("固定 BPM 应在 31 到 599 之间".into());
        }
        tempos.insert(0, b.round_ties_even() as u32);
    }
    let bpm = tempos[&0];
    let key = match &opts.key {
        Some(k) => normalize_key(k).ok_or_else(|| format!("不支持的调号：{k}"))?,
        None => keys.get(&0).cloned().unwrap_or_else(|| choose_key(&kept)),
    };
    keys.insert(0, key.clone());
    if speed_marks > 1 || tempos.len() > 1 {
        warnings.push(if opts.bpm.is_some() {
            "已用指定 BPM 覆盖速度变化".into()
        } else {
            "已保留速度变化，按整数 BPM 和 1/16 拍定位".into()
        });
    }
    if minor {
        warnings.push("小调按关系大调记谱".into());
    }
    if file.repaired > 0 {
        warnings.push(format!(
            "文件中有 {} 个未关闭音符，已按轨道末尾补齐",
            file.repaired
        ));
    }
    let grid = if matches!(opts.grid, 8 | 16) {
        opts.grid
    } else {
        warnings.push("网格已调整为每拍 16 格".into());
        16
    };
    if !file
        .changes
        .iter()
        .any(|&(_, _, c)| matches!(c, Change::Meter(..)))
    {
        warnings.push("未提供拍号，使用 4/4 分小节".into());
    }
    let mut result = ConvertResult {
        jianpu: String::new(),
        key,
        bpm,
        octave_shift: shift,
        original_notes: original_notes + filtered_notes,
        kept_notes: 0,
        dropped_notes,
        folded_notes,
        merged_notes: 0,
        shortened_notes: 0,
        shortened_pedal_tails: 0,
        lengthened_notes: 0,
        filtered_notes,
        chord_count: 0,
        total_beats: 0.,
        warnings,
    };
    if folded_notes > 0 && opts.mode != ConvertMode::Melody {
        let moved = resolve_octaves(&mut kept, &source_pitch, &releases, shift, grid, opts.mode);
        if moved > 0 {
            result.warnings.push(format!(
                "为避免同键冲突，已将 {moved} 个越界音分配到其他八度"
            ));
        }
    }
    let attacks = quantize(
        &kept,
        &source_pitch,
        &releases,
        grid,
        opts.mode,
        &mut result,
    );
    if result.shortened_pedal_tails > 0 {
        result.warnings.push(format!(
            "缩短的 {} 个音中，{} 个仅缩短踏板余音，{} 个短于原按键时长（按量化网格统计）",
            result.shortened_notes,
            result.shortened_pedal_tails,
            result.shortened_notes - result.shortened_pedal_tails
        ));
    }
    let (music, triplets) = render(&attacks, opts, &tempos, &meters, &keys, &mut result)?;
    let header = format!(
        "标题：{}\n格式版本：1\n来源：MIDI 导入\n说明：输出{}/{}音符 · 移调{:+}半音\n{}\n",
        opts.title
            .replace(['\r', '\n'], " ")
            .replace("======", "＝"),
        result.kept_notes,
        result.original_notes,
        shift,
        crate::domain::document::format::TEXT_DMS_DIVIDER
    );
    result.jianpu = header + &music;
    let doc = crate::domain::document::format::load_from_bytes(result.jianpu.as_bytes())?;
    let check = crate::domain::score::parse_sheet(&doc.body, 0);
    if check.note_count != result.kept_notes
        || check.fit_count != check.note_count
        || (check.total_beats - result.total_beats).abs() > 0.001
    {
        return Err(format!(
            "导出回读不一致（预期 {}，回读 {}），请调整量化或选轨",
            result.kept_notes, check.note_count
        ));
    }
    // 逐音比对量化后的起止和键位。三连音需使用精确的三等分拍位。
    // 起止分别取整与直接对时长取整最多相差 1 ms。
    let mut actual = check.notes.iter();
    let mut triples = triplets.into_iter().peekable();
    for (i, group) in attacks.iter().enumerate() {
        if triples.peek().is_some_and(|&first| i >= first + 3) {
            triples.next();
        }
        let triple = triples.peek().copied().filter(|&first| first <= i);
        for (&pitch, &end) in &group.ends {
            let (on, off) = if let Some(first) = triple {
                let start = attacks[first].at as f64 / 16. + (i - first) as f64 / 3.;
                (start, start + 1. / 3.)
            } else {
                (group.at as f64 / 16., end as f64 / 16.)
            };
            let start = check.score.beat_ms(on);
            let length = check.score.beat_ms(off) - start;
            if !actual.next().is_some_and(|n| {
                n.note == crate::domain::score::idv_key(pitch as i32)
                    && (n.delay - start).abs() <= 1
                    && (n.time - length).abs() <= 1
            }) {
                return Err(format!(
                    "导出回读不一致（第 {:.3} 拍，MIDI 音高 {}）",
                    on, pitch
                ));
            }
        }
    }
    Ok(result)
}
#[cfg(test)]
mod tests;
