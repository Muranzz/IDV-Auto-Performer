use super::*;
// ---------------------------------------------------------------------------
// SMF 解析
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
pub(super) enum Change {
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
