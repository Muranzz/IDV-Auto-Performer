//! MIDI 导入实验版：纯 Rust 标准 MIDI 文件（SMF）解析器 + MIDI → 简谱转换器。
//!
//! 仅依赖标准库与 `crate::sheet`（现有简谱解析器），不调用外部进程、不引入新
//! Cargo 依赖。本模块由主控在 `main.rs` 中以 `mod midi_import;` 注册。
//!
//! 模块职责：
//! * [`parse_midi_bytes`]：解析 SMF 二进制，抽取出按轨道排列的音符事件；
//! * [`convert_midi_to_jianpu`]：把解析结果量化、分组并渲染为 `sheet.rs`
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

/// 可演奏区间：C3(48) ..= B5(83)，与 `crate::sheet` 的完整 36 键布局一致。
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
    /// 生成的简谱文本（含分隔线，可直接被 `crate::sheet::parse_sheet` 解析）。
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

// ---------------------------------------------------------------------------
// SMF 解析
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
enum Change {
    Tempo(u32),
    Meter(u8, u8),
    Key(i8, bool),
}

/// 轨道内的原始事件（内部使用）。
#[derive(Debug, Clone)]
#[allow(dead_code)]
enum RawEvent {
    End(i64),
    Change(i64, Change),
    Pedal(i64, u8, bool),
    Tempo {
        tick: i64,
        micros: u32,
    },
    TrackName {
        tick: i64,
        name: String,
    },
    NoteOn {
        tick: i64,
        channel: u8,
        note: u8,
        velocity: u8,
    },
    NoteOff {
        tick: i64,
        channel: u8,
        note: u8,
        velocity: u8,
    },
}

/// 解析标准 MIDI 文件字节流。任何截断 / 畸形输入都返回 `Err(String)`，绝不 panic。
pub fn parse_midi_bytes(data: &[u8]) -> Result<ParsedMidiFile, String> {
    if data.len() < 14 {
        return Err("MIDI 数据过短（少于 14 字节）".to_string());
    }
    if &data[0..4] != b"MThd" {
        return Err("不是标准 MIDI 文件（缺少 MThd 头）".to_string());
    }
    let hdr_len = u32_be(data, 4) as usize;
    if hdr_len < 6 || hdr_len > data.len() - 8 {
        return Err("MIDI 头被截断".to_string());
    }
    let format = u16_be(data, 8);
    let ntrks = u16_be(data, 10) as usize;
    if format > 2 || ntrks == 0 || (format == 0 && ntrks != 1) {
        return Err("无效的 MIDI 格式或轨道数量".into());
    }
    let division = u16_be(data, 12);
    if division & 0x8000 != 0 {
        return Err("不支持 SMPTE 时分制 division（0x8000 置位）".to_string());
    }
    if division == 0 {
        return Err("division 不能为 0".to_string());
    }

    let mut i = 8 + hdr_len;
    let mut raw_tracks: Vec<Vec<RawEvent>> = Vec::new();
    while raw_tracks.len() < ntrks {
        if i + 8 > data.len() {
            return Err("轨道 chunk 头部被截断".to_string());
        }
        let magic = &data[i..i + 4];
        let clen = u32_be(data, i + 4) as usize;
        if clen > data.len() - i - 8 {
            return Err("chunk 长度越界".to_string());
        }
        if magic == b"MTrk" {
            let body = &data[i + 8..i + 8 + clen];
            raw_tracks.push(parse_track(body)?);
        }
        // 其他未知 chunk 类型直接跳过，不报错。
        i += 8 + clen;
    }

    let mut tracks: Vec<Vec<MidiNoteEvent>> = Vec::with_capacity(raw_tracks.len());
    let mut track_infos: Vec<TrackInfo> = Vec::new();
    let mut tempo_change_count = 0usize;
    let mut changes = Vec::new();
    let mut pedal_events = BTreeMap::<(usize, u8), Vec<(i64, bool)>>::new();
    let mut sequence_ends = vec![0_i64; raw_tracks.len()];
    let mut repaired = 0;

    for (ti, raw) in raw_tracks.iter().enumerate() {
        let notes = extract_notes(raw, division, ti, &mut repaired);
        // 格式 0/1 的同一 MIDI 通道共享踏板，包括单独的控制轨。
        let sequence = if format == 2 { ti } else { 0 };

        for ev in raw {
            match *ev {
                RawEvent::Tempo { tick, micros } if micros > 0 => {
                    tempo_change_count += 1;
                    changes.push((ti, tick, Change::Tempo(micros)));
                }
                RawEvent::Change(tick, c) => changes.push((ti, tick, c)),
                RawEvent::Pedal(tick, ch, on) => {
                    pedal_events
                        .entry((sequence, ch))
                        .or_default()
                        .push((tick, on));
                }
                RawEvent::End(tick) => {
                    sequence_ends[sequence] = sequence_ends[sequence].max(tick);
                }
                _ => {}
            }
        }

        if !notes.is_empty() {
            let min_pitch = notes.iter().map(|n| n.pitch).min().unwrap();
            let max_pitch = notes.iter().map(|n| n.pitch).max().unwrap();
            let name = raw
                .iter()
                .find_map(|e| match e {
                    RawEvent::TrackName { name, .. } => Some(name.clone()),
                    _ => None,
                })
                .unwrap_or_else(|| format!("轨道 {ti}"));
            track_infos.push(TrackInfo {
                index: ti,
                name,
                note_count: notes.len(),
                min_pitch,
                max_pitch,
            });
        }
        tracks.push(notes);
    }

    let mut pedals = BTreeMap::new();
    for ((sequence, ch), mut events) in pedal_events {
        events.sort_by_key(|&(tick, _)| tick);
        let mut down = None;
        let mut intervals = Vec::new();
        events.push((sequence_ends[sequence], false));
        for (tick, on) in events {
            if on {
                down.get_or_insert(tick);
            } else if let Some(start) = down.take() {
                if tick > start {
                    intervals.push((start, tick));
                }
            }
        }
        pedals.insert((sequence, ch), intervals);
    }
    changes.sort_by_key(|x| x.1);
    let initial_bpm = changes
        .iter()
        .filter_map(|&(_, tick, c)| match c {
            Change::Tempo(us) if tick == 0 => {
                Some((6_000_000_000. / us as f64).round_ties_even() / 100.)
            }
            _ => None,
        })
        .next_back()
        .unwrap_or(120.);
    Ok(ParsedMidiFile {
        format,
        division,
        tracks,
        track_infos,
        initial_bpm,
        changes,
        pedals,
        repaired,
        tempo_change_count,
    })
}

fn parse_track(body: &[u8]) -> Result<Vec<RawEvent>, String> {
    let mut events = Vec::new();
    let mut i = 0usize;
    let mut tick = 0i64;
    let mut running: Option<u8> = None;

    while i < body.len() {
        let (delta, ni) = read_vlq(body, i)?;
        i = ni;
        tick += delta as i64;
        if i >= body.len() {
            return Err("事件状态字节缺失".to_string());
        }

        let status = body[i];
        let status = if status & 0x80 != 0 {
            i += 1;
            running = (status < 0xF0).then_some(status);
            status
        } else {
            running.ok_or_else(|| format!("位置 {i} 缺少 running status"))?
        };

        match status {
            0xFF => {
                if i >= body.len() {
                    return Err("meta 类型字节缺失".to_string());
                }
                let mtype = body[i];
                i += 1;
                let (mlen, ni) = read_vlq(body, i)?;
                i = ni;
                let mlen = mlen as usize;
                if i + mlen > body.len() {
                    return Err("meta 载荷越界".to_string());
                }
                let payload = &body[i..i + mlen];
                i += mlen;
                match mtype {
                    0x51 if mlen == 3 => {
                        let micros = ((payload[0] as u32) << 16)
                            | ((payload[1] as u32) << 8)
                            | payload[2] as u32;
                        events.push(RawEvent::Tempo { tick, micros });
                    }
                    0x03 => events.push(RawEvent::TrackName {
                        tick,
                        name: String::from_utf8_lossy(payload).into_owned(),
                    }),
                    0x58 if mlen >= 2 && payload[0] > 0 && payload[1] <= 6 => events.push(
                        RawEvent::Change(tick, Change::Meter(payload[0], 1u8 << payload[1])),
                    ),
                    0x59 if mlen == 2 && (-7..=7).contains(&(payload[0] as i8)) => events.push(
                        RawEvent::Change(tick, Change::Key(payload[0] as i8, payload[1] == 1)),
                    ),
                    0x2F => break, // 轨道结束
                    _ => {}
                }
            }
            0xF0 | 0xF7 => {
                let (mlen, ni) = read_vlq(body, i)?;
                i = ni;
                let mlen = mlen as usize;
                if i + mlen > body.len() {
                    return Err("sysex 载荷越界".to_string());
                }
                i += mlen;
            }
            _ => {
                if status >= 0xf0 {
                    return Err(format!("不支持的事件状态 {status:#x}"));
                }
                let high = status & 0xF0;
                let channel = status & 0x0F;
                match high {
                    0xC0 | 0xD0 => {
                        if i >= body.len() {
                            return Err("通道 1 字节消息截断".to_string());
                        }
                        if body[i] > 127 {
                            return Err("通道消息数据超出 7 位范围".into());
                        }
                        i += 1;
                    }
                    _ => {
                        if i + 2 > body.len() {
                            return Err("通道 2 字节消息截断".to_string());
                        }
                        let d1 = body[i];
                        let d2 = body[i + 1];
                        i += 2;
                        if d1 > 127 || d2 > 127 {
                            return Err("通道消息数据超出 7 位范围".into());
                        }
                        match high {
                            0xB0 if d1 == 64 => {
                                events.push(RawEvent::Pedal(tick, channel, d2 >= 64))
                            }
                            0x90 if d2 > 0 => events.push(RawEvent::NoteOn {
                                tick,
                                channel,
                                note: d1,
                                velocity: d2,
                            }),
                            0x80 | 0x90 => events.push(RawEvent::NoteOff {
                                tick,
                                channel,
                                note: d1,
                                velocity: d2,
                            }),
                            _ => {}
                        }
                    }
                }
            }
        }
    }
    events.push(RawEvent::End(tick));
    Ok(events)
}

/// 按 (channel, pitch) 栈配对 NoteOn/NoteOff；文件结束仍未关闭的音符按最后
/// tick 收尾，时长为 0 的音符忽略。
fn extract_notes(
    raw: &[RawEvent],
    division: u16,
    track: usize,
    repaired: &mut usize,
) -> Vec<MidiNoteEvent> {
    let mut active: BTreeMap<(u8, u8), VecDeque<(i64, u8)>> = BTreeMap::new();
    let mut notes: Vec<MidiNoteEvent> = Vec::new();
    let mut last_tick = 0i64;

    for ev in raw {
        match ev {
            RawEvent::NoteOn {
                tick,
                channel,
                note,
                velocity,
            } => {
                last_tick = *tick;
                active
                    .entry((*channel, *note))
                    .or_default()
                    .push_back((*tick, *velocity));
            }
            RawEvent::NoteOff {
                tick,
                channel,
                note,
                ..
            } => {
                last_tick = *tick;
                if let Some(stack) = active.get_mut(&(*channel, *note)) {
                    if let Some((start, vel)) = stack.pop_front() {
                        if *tick > start {
                            notes.push(MidiNoteEvent {
                                track,
                                channel: *channel,
                                start_beat: start as f64 / division as f64,
                                dur_beats: (*tick - start) as f64 / division as f64,
                                pitch: *note,
                                velocity: vel,
                            });
                        }
                    }
                }
            }
            RawEvent::End(tick)
            | RawEvent::Change(tick, _)
            | RawEvent::Pedal(tick, _, _)
            | RawEvent::Tempo { tick, .. }
            | RawEvent::TrackName { tick, .. } => {
                last_tick = *tick;
            }
        }
    }

    // 未闭合的音符：按最后一个 tick 收尾。
    for ((channel, note), stack) in active {
        for (start, vel) in stack {
            if last_tick > start {
                *repaired += 1;
                notes.push(MidiNoteEvent {
                    track,
                    channel,
                    start_beat: start as f64 / division as f64,
                    dur_beats: (last_tick - start) as f64 / division as f64,
                    pitch: note,
                    velocity: vel,
                });
            }
        }
    }

    notes.sort_by(|a, b| {
        a.start_beat
            .partial_cmp(&b.start_beat)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.pitch.cmp(&b.pitch))
    });
    notes
}

fn read_vlq(data: &[u8], mut i: usize) -> Result<(u32, usize), String> {
    let mut value = 0u32;
    let mut count = 0;
    loop {
        if i >= data.len() {
            return Err("VLQ 被截断".to_string());
        }
        let b = data[i];
        i += 1;
        count += 1;
        if count > 4 {
            return Err("VLQ 超过 4 字节".to_string());
        }
        value = (value << 7) | (b & 0x7F) as u32;
        if b & 0x80 == 0 {
            return Ok((value, i));
        }
    }
}

fn u16_be(d: &[u8], i: usize) -> u16 {
    u16::from_be_bytes([d[i], d[i + 1]])
}

fn u32_be(d: &[u8], i: usize) -> u32 {
    u32::from_be_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]])
}

// ---------------------------------------------------------------------------
// 时值后缀表（`/` 减半、`-` 延一拍、`.` 附点）
// ---------------------------------------------------------------------------

static DUR_TABLE: OnceLock<HashMap<u32, String>> = OnceLock::new();

fn dur_table() -> &'static HashMap<u32, String> {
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
fn suffix_for(k16: u32) -> Option<&'static str> {
    dur_table().get(&k16).map(|s| s.as_str())
}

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

fn allowed(n: &MidiNoteEvent, channel: Option<u8>, skip: bool) -> bool {
    channel.map_or(true, |ch| n.channel == ch) && !(skip && n.channel == 9)
}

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
        "# {}\n# MIDI 导入 · 输出{}/{}音符 · 移调{:+}半音\n{}\n",
        opts.title.replace(['\r', '\n'], " "),
        result.kept_notes,
        result.original_notes,
        shift,
        crate::sheet_io::TEXT_DMS_DIVIDER
    );
    result.jianpu = header + &music;
    let doc = crate::sheet_io::load_from_bytes(result.jianpu.as_bytes())?;
    let check = crate::sheet::parse_sheet(&doc.body, 0);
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
                n.note == crate::sheet::idv_key(pitch as i32)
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
/// 覆盖 MIDI 0..127。优先让最多原音进键盘，其次减少极端折叠和整体移调。
fn auto_shift(notes: &[MidiNoteEvent]) -> i32 {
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

fn snap_tick(beat: f64, grid: u32) -> i64 {
    (beat * grid as f64).round_ties_even() as i64 * (16 / grid as i64)
}

/// 仅重排越界音。先为原位音预留键位，再在同音级的三个八度间选择。
/// 同时同音的重复轨仍合并，原声部的同音重奏仍优先重用原键。
/// 用实际松键时间判定占用，避免切换踏板选项导致旋律跳到另一个八度。
fn resolve_octaves(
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
fn normalize_key(k: &str) -> Option<String> {
    let upper = k.trim().to_ascii_uppercase();
    KEY_NAMES
        .iter()
        .find(|&&n| n.to_ascii_uppercase() == upper)
        .map(|n| n.to_string())
}

/// 按音级权重选调：选非音阶音总权重最小的大调（并列时按 [`KEY_NAMES`] 顺序）。
fn choose_key(notes: &[MidiNoteEvent]) -> String {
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

#[derive(Debug)]
struct Attack {
    at: i64,
    ends: BTreeMap<u8, i64>,
    source: f64,
}
fn quantize(
    notes: &[MidiNoteEvent],
    pitches: &[u8],
    releases: &[f64],
    grid: u32,
    mode: ConvertMode,
    stats: &mut ConvertResult,
) -> Vec<Attack> {
    let step = 16 / grid as i64;
    let snap = |b: f64| snap_tick(b, grid);
    let mut starts = BTreeMap::<i64, Vec<usize>>::new();
    for (i, n) in notes.iter().enumerate() {
        starts.entry(snap(n.start_beat)).or_default().push(i);
    }
    let mut groups = Vec::new();
    let mut previous = None::<(u8, usize)>;
    let mut starts = starts.into_iter().peekable();
    while let Some((at, mut ids)) = starts.next() {
        if mode == ConvertMode::Melody {
            // 优先高声部，同时避免折叠和弦造成突然的跨八度跳进。
            let best = *ids
                .iter()
                .max_by_key(|&&i| {
                    let p = pitches[i] as i32;
                    let continuity = previous.map_or(0, |(old, tr)| {
                        (p - old as i32).abs().min(24) - if notes[i].track == tr { 5 } else { 0 }
                    });
                    2 * p - continuity + notes[i].velocity as i32 / 20
                })
                .unwrap();
            previous = Some((pitches[best], notes[best].track));
            stats.filtered_notes += ids.len() - 1;
            ids = vec![best];
        }
        let source = notes[ids[0]].start_beat;
        let mut ends = BTreeMap::<u8, i64>::new();
        for &i in &ids {
            let n = &notes[i];
            let end = snap(n.start_beat + n.dur_beats).max(at + step);
            let p = ends.entry(n.pitch).or_default();
            *p = (*p).max(end);
        }
        stats.merged_notes += ids.len() - ends.len();
        if mode != ConvertMode::Polyphonic {
            let mut end = *ends.values().max().unwrap();
            if let Some((next, _)) = starts.peek() {
                end = end.min(*next);
            }
            for x in ends.values_mut() {
                *x = end;
            }
        }
        stats.kept_notes += ends.len();
        groups.push(Attack { at, ends, source });
    }
    // 同键再次起音必须先结束前音，尤其是踏板或音域折叠后。
    let mut next = [i64::MAX; 128];
    for group in groups.iter_mut().rev() {
        for (&p, end) in &mut group.ends {
            *end = (*end).min(next[p as usize]);
            next[p as usize] = group.at;
        }
    }
    for (n, &release) in notes.iter().zip(releases) {
        let s = snap(n.start_beat);
        let i = groups.binary_search_by_key(&s, |a| a.at).unwrap();
        if let Some(&end) = groups[i].ends.get(&n.pitch) {
            let d = snap(n.start_beat + n.dur_beats).max(s + step);
            stats.shortened_notes += usize::from(end < d);
            stats.shortened_pedal_tails +=
                usize::from(end < d && end >= snap(release).max(s + step));
            stats.lengthened_notes += usize::from(end > d);
        }
    }
    stats.chord_count = groups.len();
    groups
}
/// 计算某个 MIDI 音高在指定调号基准下的简谱 token（不含时值后缀）。
fn pitch_token(pitch: u8, base: i32) -> String {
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
fn triplet(groups: &[Attack], at: i64, limit: i64) -> bool {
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

fn render(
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
        if s.len() >= crate::sheet_io::MAX_SHEET_BYTES {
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
        let k = crate::sheet::NOTATED_LENGTHS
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sheet::{idv_key, parse_sheet};

    // ---- 真实 MIDI 夹具 ----

    #[test]
    fn real_midis_parse_and_roundtrip() {
        let fixtures: [(&[u8], &str); 7] = [
            (
                include_bytes!("../tools/midi_sources/ode_to_joy.mid"),
                "欢乐颂",
            ),
            (
                include_bytes!("../tools/midi_sources/fur_elise.mid"),
                "致爱丽丝",
            ),
            (
                include_bytes!("../tools/midi_sources/minuet_g.mid"),
                "G 大调小步舞曲",
            ),
            (
                include_bytes!("../tools/midi_sources/prelude_c.mid"),
                "C 大调前奏曲",
            ),
            (
                include_bytes!("../tools/midi_sources/moonlight_1.mid"),
                "月光奏鸣曲第一乐章",
            ),
            (
                include_bytes!("../tools/midi_sources/pathetique_2.mid"),
                "悲怆奏鸣曲第二乐章",
            ),
            (
                include_bytes!("../tools/midi_sources/ave_maria_gounod.mid"),
                "圣母颂",
            ),
        ];
        for (data, label) in fixtures {
            let file = parse_midi_bytes(data).expect(&format!("{label} 解析成功"));
            assert!(
                file.track_infos.iter().any(|t| t.note_count > 0),
                "{label} 应有音符轨道"
            );
            for info in &file.track_infos {
                assert!(info.min_pitch <= info.max_pitch);
                assert!(info.min_pitch <= 127 && info.max_pitch <= 127);
            }

            let res = convert_midi_to_jianpu(&file, &ConvertOptions::default())
                .expect(&format!("{label} 转换成功"));
            assert!(res.kept_notes > 0, "{label} 应有保留音符");
            assert_eq!(
                res.kept_notes + res.filtered_notes + res.merged_notes + res.dropped_notes,
                res.original_notes
            );

            let parsed = parse_sheet(&crate::sheet_io::playable_body(&res.jianpu), 0);
            assert_eq!(res.kept_notes, parsed.note_count);
            assert!(parsed.note_count > 0, "{label} 正文应有音符");
            assert_eq!(
                parsed.fit_count, parsed.note_count,
                "{label} 应 100% 适配 36 键"
            );
            assert!(
                (parsed.total_beats - res.total_beats).abs() < 0.05,
                "{label} 总拍数不符：解析 {:.3} vs 报告 {:.3}",
                parsed.total_beats,
                res.total_beats
            );
        }
    }

    // ---- 12 个调号基准 ----

    #[test]
    fn twelve_keys_base_pitch() {
        for (i, &name) in KEY_NAMES.iter().enumerate() {
            let base = 60 + KEY_PC[i] as i32;
            let marker = if name == "B" { "B5" } else { name };
            let text = format!("1={marker}\n1\n");
            let p = parse_sheet(&text, 0);
            assert_eq!(p.note_count, 1, "调号 {name}");
            assert_eq!(
                p.notes[0].note,
                idv_key(base),
                "调号 {name} base={base} 应映射到对应键"
            );
        }
    }

    #[test]
    fn b_key_workaround_matches_note_data() {
        // 现有 NoteData 末行 `71 B` 无尾随空白，`1=B` 匹配失败，基准退化为 60；
        // `1=B5` 命中 `71 B5`，基准为 71（本模块的 workaround）。
        let bad = parse_sheet("1=B\n1", 0);
        assert_eq!(bad.notes[0].note, idv_key(60));
        let fixed = parse_sheet("1=B5\n1", 0);
        assert_eq!(fixed.notes[0].note, idv_key(71));
    }

    // ---- 时值表 + 休止 token ----

    #[test]
    fn rest_tokens_add_beats_without_counting_notes() {
        for &k in &[1u32, 2, 4, 6, 8, 16] {
            let suffix = suffix_for(k).expect(&format!("{k}/16 拍应有后缀"));
            let text = format!("-------1{suffix}\n");
            let p = parse_sheet(&text, 0);
            assert_eq!(p.note_count, 0, "k={k} 休止不计入音符");
            let expect_beats = k as f64 / 16.0;
            assert!(
                (p.total_beats - expect_beats).abs() < 1e-9,
                "k={k} 拍数：{} vs {expect_beats}",
                p.total_beats
            );
            assert_eq!(p.notes.len(), 0, "k={k} 休止不进入演奏列表");
        }
    }

    #[test]
    fn duration_table_covers_expected_units() {
        let table = dur_table();
        for &k in &[1u32, 2, 4, 6, 8, 16, 32, 64, 256] {
            assert!(table.contains_key(&k), "缺少 {k}/16 拍的后缀");
        }
        // 1 拍 = 空后缀
        assert_eq!(table.get(&16).map(|s| s.as_str()), Some(""));
    }

    // ---- 畸形输入 ----

    #[test]
    fn malformed_inputs_return_err_without_panic() {
        assert!(parse_midi_bytes(b"").is_err());
        assert!(parse_midi_bytes(b"NOTAMIDIHEADER123456").is_err());
        // 截断的 header
        assert!(parse_midi_bytes(b"MThd\x00\x00\x00\x06").is_err());
        // SMPTE division
        let mut data = Vec::new();
        data.extend_from_slice(b"MThd");
        data.extend_from_slice(&6u32.to_be_bytes());
        data.extend_from_slice(&0u16.to_be_bytes());
        data.extend_from_slice(&1u16.to_be_bytes());
        data.extend_from_slice(&0x8000u16.to_be_bytes());
        assert!(parse_midi_bytes(&data).is_err());
        // MTrk 长度越界
        let mut data = Vec::new();
        data.extend_from_slice(b"MThd");
        data.extend_from_slice(&6u32.to_be_bytes());
        data.extend_from_slice(&0u16.to_be_bytes());
        data.extend_from_slice(&1u16.to_be_bytes());
        data.extend_from_slice(&480u16.to_be_bytes());
        data.extend_from_slice(b"MTrk");
        data.extend_from_slice(&9999u32.to_be_bytes());
        assert!(parse_midi_bytes(&data).is_err());
        // VLQ 截断（轨道体只有一个高位置位的字节）
        let mut data = Vec::new();
        data.extend_from_slice(b"MThd");
        data.extend_from_slice(&6u32.to_be_bytes());
        data.extend_from_slice(&0u16.to_be_bytes());
        data.extend_from_slice(&1u16.to_be_bytes());
        data.extend_from_slice(&480u16.to_be_bytes());
        data.extend_from_slice(b"MTrk");
        data.extend_from_slice(&1u32.to_be_bytes());
        data.push(0x80);
        assert!(parse_midi_bytes(&data).is_err());
        // VLQ 超长（5 字节连续高位置位，超过 4 字节上限）
        let mut data = Vec::new();
        data.extend_from_slice(b"MThd");
        data.extend_from_slice(&6u32.to_be_bytes());
        data.extend_from_slice(&0u16.to_be_bytes());
        data.extend_from_slice(&1u16.to_be_bytes());
        data.extend_from_slice(&480u16.to_be_bytes());
        data.extend_from_slice(b"MTrk");
        data.extend_from_slice(&5u32.to_be_bytes());
        data.extend_from_slice(&[0x80, 0x80, 0x80, 0x80, 0x80]);
        assert!(parse_midi_bytes(&data).is_err());
        // division = 0
        let mut data = Vec::new();
        data.extend_from_slice(b"MThd");
        data.extend_from_slice(&6u32.to_be_bytes());
        data.extend_from_slice(&0u16.to_be_bytes());
        data.extend_from_slice(&1u16.to_be_bytes());
        data.extend_from_slice(&0u16.to_be_bytes());
        data.extend_from_slice(b"MTrk");
        data.extend_from_slice(&0u32.to_be_bytes());
        assert!(parse_midi_bytes(&data).is_err());
    }

    // ---- 合成 MIDI：多速度、和弦、越界、running status、选项分支 ----

    fn vlq(v: u32) -> Vec<u8> {
        let mut out = Vec::new();
        let mut shift = 21;
        let mut started = false;
        while shift >= 0 {
            let b = ((v >> shift) & 0x7F) as u8;
            if started || b != 0 || shift == 0 {
                started = true;
                out.push(b | 0x80);
            }
            shift -= 7;
        }
        if let Some(last) = out.last_mut() {
            *last &= 0x7F;
        }
        out
    }

    fn tempo_meta(micros: u32) -> Vec<u8> {
        let mut out = Vec::new();
        out.push(0xFF);
        out.push(0x51);
        out.push(3);
        out.push((micros >> 16) as u8);
        out.push((micros >> 8) as u8);
        out.push(micros as u8);
        out
    }

    fn note_msg(status: u8, note: u8, vel: u8) -> Vec<u8> {
        vec![status, note, vel]
    }

    /// 构造一个最小合成 MIDI：
    /// * 2 个 tempo 事件（触发多速度警告）；
    /// * 同 tick 和弦 60+64；72+76（第二条 NoteOn / NoteOff 用 running status）；
    /// * 24（低出 48 区间）；
    /// * 第二条通道消息省略状态字节，复用 running status。
    fn synthetic_midi() -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(&vlq(0));
        body.extend_from_slice(&tempo_meta(500_000)); // 120 BPM
        body.extend_from_slice(&vlq(0));
        body.extend_from_slice(&tempo_meta(400_000)); // 第二处速度
                                                      // 和弦 NoteOn（60, 64）
        body.extend_from_slice(&vlq(0));
        body.extend_from_slice(&note_msg(0x90, 60, 90));
        body.extend_from_slice(&vlq(0));
        body.extend_from_slice(&note_msg(0x90, 64, 90));
        // 和弦 NoteOff
        body.extend_from_slice(&vlq(240));
        body.extend_from_slice(&note_msg(0x80, 60, 0));
        body.extend_from_slice(&vlq(0));
        body.extend_from_slice(&note_msg(0x80, 64, 0));
        // 72 NoteOn（完整状态）；76 NoteOn 复用 running status 0x90
        body.extend_from_slice(&vlq(0));
        body.extend_from_slice(&note_msg(0x90, 72, 80));
        body.extend_from_slice(&vlq(0));
        body.push(76);
        body.push(80);
        // 72 NoteOff（完整状态）；76 NoteOff 复用 running status 0x80
        body.extend_from_slice(&vlq(240));
        body.extend_from_slice(&note_msg(0x80, 72, 0));
        body.extend_from_slice(&vlq(0));
        body.push(76);
        body.push(0);
        // 24：低于区间下限
        body.extend_from_slice(&vlq(0));
        body.extend_from_slice(&note_msg(0x90, 24, 80));
        body.extend_from_slice(&vlq(240));
        body.extend_from_slice(&note_msg(0x80, 24, 0));
        // 轨道结束
        body.extend_from_slice(&vlq(0));
        body.push(0xFF);
        body.push(0x2F);
        body.push(0x00);

        let mut data = Vec::new();
        data.extend_from_slice(b"MThd");
        data.extend_from_slice(&6u32.to_be_bytes());
        data.extend_from_slice(&0u16.to_be_bytes());
        data.extend_from_slice(&1u16.to_be_bytes());
        data.extend_from_slice(&480u16.to_be_bytes());
        data.extend_from_slice(b"MTrk");
        data.extend_from_slice(&(body.len() as u32).to_be_bytes());
        data.extend_from_slice(&body);
        data
    }

    #[test]
    fn synthetic_midi_parse_and_options() {
        let data = synthetic_midi();
        let file = parse_midi_bytes(&data).expect("合成 MIDI 解析成功");
        assert_eq!(file.division, 480);
        assert_eq!(file.tempo_change_count, 2);
        assert_eq!(file.track_infos.len(), 1);
        let info = &file.track_infos[0];
        assert_eq!(info.note_count, 5); // 60, 64, 72, 76, 24
        assert_eq!(info.min_pitch, 24);
        assert_eq!(info.max_pitch, 76);

        // 默认 Block + fold=true：24 折叠到 48（+24），全部保留
        let opts = ConvertOptions::default();
        let res = convert_midi_to_jianpu(&file, &opts).expect("转换成功");
        assert_eq!(res.original_notes, 5);
        assert_eq!(res.kept_notes, 5);
        assert_eq!(res.dropped_notes, 0);
        assert_eq!(res.folded_notes, 1); // 一个源音跨越两个八度，仅计一次
        assert!(res.warnings.iter().any(|w| w.contains("速度变化")));
        // 和弦组 (60,64) + 和弦组 (72,76) + 折叠音 24->48，共 3 个发音组
        assert_eq!(res.chord_count, 3);

        let parsed = parse_sheet(&crate::sheet_io::playable_body(&res.jianpu), 0);
        assert_eq!(res.kept_notes, parsed.note_count);
        assert_eq!(parsed.fit_count, parsed.note_count);

        // Melody 模式：每组只留最高音
        let mut opts_m = opts.clone();
        opts_m.mode = ConvertMode::Melody;
        let res_m = convert_midi_to_jianpu(&file, &opts_m).expect("旋律转换成功");
        assert_eq!(res_m.chord_count, res.chord_count);

        // fold=false：24 被丢弃
        let mut opts_nofold = opts.clone();
        opts_nofold.fold = false;
        let res_nf = convert_midi_to_jianpu(&file, &opts_nofold).expect("无折叠转换成功");
        assert_eq!(res_nf.dropped_notes, 1);
        assert_eq!(res_nf.kept_notes, 4);

        // transpose Some(-12)：60->48, 64->52, 72->60, 76->64, 24->12（fold 后 12->48）
        let mut opts_t = opts.clone();
        opts_t.transpose = Some(-12);
        let res_t = convert_midi_to_jianpu(&file, &opts_t).expect("移调转换成功");
        assert_eq!(res_t.octave_shift, -12);
        assert_eq!(res_t.kept_notes, 5);

        // All 选轨：单轨文件与 FirstMelody 一致
        let mut opts_all = opts.clone();
        opts_all.track_select = TrackSelect::All;
        let res_all = convert_midi_to_jianpu(&file, &opts_all).expect("All 选轨成功");
        assert_eq!(res_all.original_notes, 5);

        // 指定轨道存在
        let mut opts_tr = opts.clone();
        opts_tr.track_select = TrackSelect::Track(0);
        let res_tr = convert_midi_to_jianpu(&file, &opts_tr).expect("选轨 0 成功");
        assert_eq!(res_tr.original_notes, 5);

        // 指定不存在的轨道 -> Err
        let mut opts_bad = opts.clone();
        opts_bad.track_select = TrackSelect::Track(99);
        assert!(convert_midi_to_jianpu(&file, &opts_bad).is_err());
    }

    #[test]
    fn explicit_key_and_bpm_are_respected() {
        let file = parse_midi_bytes(&synthetic_midi()).unwrap();
        let mut opts = ConvertOptions::default();
        opts.key = Some("g".to_string()); // 大小写规范化 -> G
        opts.bpm = Some(96.0);
        let res = convert_midi_to_jianpu(&file, &opts).expect("转换成功");
        assert_eq!(res.key, "G");
        assert_eq!(res.bpm, 96);
        assert!(res.jianpu.contains("1=G"));
        assert!(res.jianpu.contains("bpm=96"));

        // 非法调号 -> Err
        let mut opts_bad = opts.clone();
        opts_bad.key = Some("H".to_string());
        assert!(convert_midi_to_jianpu(&file, &opts_bad).is_err());
    }

    fn recorded(body: &[u8]) -> ParsedMidiFile {
        parse_midi_bytes(&recorded_bytes(body)).unwrap()
    }

    fn recorded_bytes(body: &[u8]) -> Vec<u8> {
        let mut bytes = b"MThd\0\0\0\x06\0\0\0\x01\x01\xe0MTrk".to_vec();
        bytes.extend((body.len() as u32).to_be_bytes());
        bytes.extend(body);
        bytes
    }

    fn round_trip(
        file: &ParsedMidiFile,
        opts: &ConvertOptions,
    ) -> (ConvertResult, crate::sheet::ParsedSheet) {
        let r = convert_midi_to_jianpu(file, opts).unwrap();
        let d = crate::sheet_io::load_from_bytes(r.jianpu.as_bytes()).unwrap();
        let p = parse_sheet(&d.body, 0);
        assert_eq!(p.note_count, r.kept_notes);
        assert_eq!(
            r.original_notes,
            r.kept_notes + r.merged_notes + r.filtered_notes + r.dropped_notes
        );
        (r, p)
    }
    #[test]
    fn tempo_meter_key_and_tie_roundtrip() {
        let file=recorded(b"\0\xff\x58\x04\x03\x04\x18\x08\0\xff\x59\x02\x01\0\0\x90\x3c\x40\x83\x60\xff\x51\x03\x0f\x42\x40\x83\x60\x80\x3c\0\0\xff\x2f\0");
        let (r, p) = round_trip(&file, &ConvertOptions::default());
        assert_eq!((r.bpm, r.key.as_str()), (120, "G"));
        assert!(r.jianpu.contains("meter=3/16") && r.jianpu.contains('|'));
        assert_eq!(p.notes.len(), 1);
        assert_eq!(p.notes[0].time, 1500);
        assert_eq!(p.score.beat_ms(1.5), 1000);
        assert_eq!(p.score.beat_at(1000), 1.5);
        assert_eq!(p.timeline.map.len(), 2);
        let (_, fixed) = round_trip(
            &file,
            &ConvertOptions {
                bpm: Some(120.),
                ..Default::default()
            },
        );
        assert_eq!(fixed.notes[0].time, 1000);
    }
    #[test]
    fn sustain_channel_end_and_restrike() {
        let f=recorded(b"\0\x90\x3c\x40\0\x99\x40\x40\0\xb0\x40\x7f\x83\x60\x80\x3c\0\x83\x60\xb0\x40\0\0\xff\x2f\0");
        assert_eq!(f.repaired, 1);
        assert_eq!(f.tracks[0][1].dur_beats, 2.);
        let (r, p) = round_trip(
            &f,
            &ConvertOptions {
                sustain: true,
                skip_drums: true,
                ..Default::default()
            },
        );
        assert_eq!(r.filtered_notes, 1);
        assert_eq!(p.notes[0].time, 1000);
        let (_, p) = round_trip(
            &f,
            &ConvertOptions {
                channel: Some(0),
                ..Default::default()
            },
        );
        assert_eq!(p.notes[0].time, 500);
    }
    #[test]
    fn pedal_tail_shortening_is_separate_from_key_duration_loss() {
        let mut f = fixture(&[(0., 60, 0.5), (1., 60, 2.), (2., 60, 1.)]);
        f.pedals.insert((0, 0), vec![(0, 1920)]);
        let (r, p) = round_trip(
            &f,
            &ConvertOptions {
                mode: ConvertMode::Polyphonic,
                sustain: true,
                ..Default::default()
            },
        );
        assert_eq!((r.shortened_notes, r.shortened_pedal_tails), (2, 1));
        assert_eq!(p.notes[0].time, 500);
    }
    #[test]
    fn sustain_from_controller_track_only_applies_to_shared_channels() {
        let mut bytes = recorded_bytes(b"\0\xb0\x40\x7f\x87\x40\xb0\x40\0\0\xff\x2f\0");
        bytes[11] = 2;
        let notes = recorded_bytes(
            b"\0\x90\x3c\x40\0\x91\x40\x40\x83\x60\x80\x3c\0\0\x81\x40\0\0\xff\x2f\0",
        );
        bytes.extend_from_slice(&notes[14..]);
        for (format, expected) in [(1, 1000), (2, 500)] {
            bytes[9] = format;
            let file = parse_midi_bytes(&bytes).unwrap();
            let (_, p) = round_trip(
                &file,
                &ConvertOptions {
                    track_select: TrackSelect::Track(1),
                    mode: ConvertMode::Polyphonic,
                    sustain: true,
                    ..Default::default()
                },
            );
            assert_eq!((p.notes[0].time, p.notes[1].time), (expected, 500));
        }
    }
    fn fixture(ns: &[(f64, u8, f64)]) -> ParsedMidiFile {
        let mut f = recorded(b"\0\x90\x3c\x40\x83\x60\x80\x3c\0\0\xff\x2f\0");
        f.tracks[0] = ns
            .iter()
            .map(|&(start_beat, pitch, dur_beats)| MidiNoteEvent {
                track: 0,
                channel: 0,
                start_beat,
                pitch,
                dur_beats,
                velocity: 60,
            })
            .collect();
        f
    }
    #[test]
    fn polyphony_preserves_per_pitch_duration_and_melody_uses_own_end() {
        let f = fixture(&[(0., 48, 4.), (0., 67, 0.5), (1., 69, 0.5)]);
        let opts = ConvertOptions {
            mode: ConvertMode::Polyphonic,
            ..Default::default()
        };
        let (r, p) = round_trip(&f, &opts);
        assert_eq!(
            p.notes
                .iter()
                .map(|n| (n.delay, n.time))
                .collect::<Vec<_>>(),
            vec![(0, 2000), (0, 250), (500, 250)]
        );
        assert_eq!(r.shortened_notes, 0);
        let (r, p) = round_trip(
            &f,
            &ConvertOptions {
                mode: ConvertMode::Melody,
                ..opts.clone()
            },
        );
        assert_eq!((r.kept_notes, p.notes[0].time), (2, 250));
        let (r, _) = round_trip(&f, &ConvertOptions::default());
        assert_eq!((r.shortened_notes, r.lengthened_notes), (1, 1));
        let (r, p) = round_trip(&fixture(&[(0., 60, 4.), (1., 60, 0.5)]), &opts);
        assert_eq!((r.shortened_notes, p.notes[0].time), (1, 500));
    }
    #[test]
    fn pedal_does_not_change_octaves_of_folded_notes() {
        let mut f = fixture(&[(0., 48, 0.5), (1., 36, 1.)]);
        f.pedals.insert((0, 0), vec![(0, 1920)]);
        for sustain in [true, false] {
            let (_, p) = round_trip(
                &f,
                &ConvertOptions {
                    transpose: Some(0),
                    mode: ConvertMode::Polyphonic,
                    sustain,
                    ..Default::default()
                },
            );
            assert_eq!(p.notes[1].note, idv_key(48));
        }
    }

    #[test]
    fn octave_assignment_reserves_natural_notes_and_keeps_unisons() {
        let opts = ConvertOptions {
            transpose: Some(0),
            mode: ConvertMode::Polyphonic,
            ..Default::default()
        };
        let f = fixture(&[
            (0., 36, 2.),
            (0., 48, 2.),
            (0., 48, 1.),
            (1., 60, 1.),
            (0., 96, 1.),
        ]);
        let (r, p) = round_trip(&f, &opts);
        assert_eq!((r.kept_notes, r.merged_notes, r.folded_notes), (4, 1, 2));
        assert_eq!(p.notes[0].note, idv_key(48));
        assert_eq!(p.notes[0].time, 1000);
        assert_eq!(p.notes[2].note, idv_key(72));
        let f = fixture(&[(0., 37, 2.), (1., 49, 1.)]);
        let (r, p) = round_trip(&f, &opts);
        assert_eq!(r.shortened_notes, 0);
        assert_eq!(
            (p.notes[0].note, p.notes[1].note),
            (idv_key(61), idv_key(49))
        );
        let f = fixture(&[(0., 36, 1.), (0., 48, 1.), (0., 60, 1.), (0., 72, 1.)]);
        let (r, _) = round_trip(&f, &opts);
        assert_eq!((r.kept_notes, r.merged_notes), (3, 1));
        for pitch in [0, 127] {
            let (r, _) = round_trip(
                &fixture(&[(0., pitch, 1.)]),
                &ConvertOptions {
                    fold: false,
                    ..Default::default()
                },
            );
            assert_eq!((r.kept_notes, r.octave_shift % 12), (1, 0));
        }
    }
    #[test]
    fn long_note_triplet_and_size_budget() {
        let (r, p) = round_trip(&fixture(&[(0., 60, 17.)]), &ConvertOptions::default());
        assert!(r.jianpu.contains("& "));
        assert_eq!(p.notes[0].time, 8500);
        let f = fixture(&[
            (0., 60, 1. / 3.),
            (1. / 3., 62, 1. / 3.),
            (2. / 3., 64, 1. / 3.),
        ]);
        let (r, p) = round_trip(&f, &ConvertOptions::default());
        assert!(r.jianpu.contains("{ "));
        assert_eq!(
            p.notes.iter().map(|n| n.delay).collect::<Vec<_>>(),
            vec![0, 167, 333]
        );
        let f = fixture(&[(1e8, 60, 1.)]);
        assert!(convert_midi_to_jianpu(&f, &ConvertOptions::default())
            .unwrap_err()
            .contains("256 KB"));
    }
    #[test]
    fn all_fixtures_across_modes_and_channels() {
        for entry in
            std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/tools/midi_sources")).unwrap()
        {
            let path = entry.unwrap().path();
            if path.extension().and_then(|s| s.to_str()) != Some("mid") {
                continue;
            }
            let file = parse_midi_bytes(&std::fs::read(&path).unwrap()).unwrap();
            for mode in [
                ConvertMode::Polyphonic,
                ConvertMode::Melody,
                ConvertMode::Block,
            ] {
                let (r, p) = round_trip(
                    &file,
                    &ConvertOptions {
                        track_select: TrackSelect::All,
                        mode,
                        sustain: true,
                        ..Default::default()
                    },
                );
                assert_eq!(r.kept_notes, p.fit_count);
                assert!(r.jianpu.contains('|'));
                assert!(p.duration_ms > 0);
            }
        }
    }

    #[test]
    fn every_key_roundtrips_all_game_pitches() {
        let notes = (48..=83)
            .map(|p| ((p - 48) as f64 / 2., p, 0.5))
            .collect::<Vec<_>>();
        let file = fixture(&notes);
        for key in KEY_NAMES {
            let (_, p) = round_trip(
                &file,
                &ConvertOptions {
                    key: Some(key.into()),
                    ..Default::default()
                },
            );
            for (event, &(_, pitch, _)) in p.notes.iter().zip(&notes) {
                assert_eq!(event.note, crate::sheet::idv_key(pitch as i32), "1={key}");
            }
        }
    }

    #[test]
    fn pitch_token_examples() {
        // base=60 (C)
        assert_eq!(pitch_token(60, 60), "1");
        assert_eq!(pitch_token(69, 60), "6");
        assert_eq!(pitch_token(72, 60), "+1");
        assert_eq!(pitch_token(48, 60), "-1");
        assert_eq!(pitch_token(61, 60), "1#");
        assert_eq!(pitch_token(63, 60), "3b");
        // base=66 (F#)：71 = B，F# 大调音阶第 4 级 -> 4
        assert_eq!(pitch_token(66, 66), "1");
        assert_eq!(pitch_token(71, 66), "4");
    }
}
