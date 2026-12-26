use super::*;
use crate::domain::score::{idv_key, parse_sheet};

// ---- 真实 MIDI 夹具 ----

#[test]
fn real_midis_parse_and_roundtrip() {
    let fixtures: [(&[u8], &str); 7] = [
        (
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tools/midi_sources/ode_to_joy.mid"
            )),
            "欢乐颂",
        ),
        (
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tools/midi_sources/fur_elise.mid"
            )),
            "致爱丽丝",
        ),
        (
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tools/midi_sources/minuet_g.mid"
            )),
            "G 大调小步舞曲",
        ),
        (
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tools/midi_sources/prelude_c.mid"
            )),
            "C 大调前奏曲",
        ),
        (
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tools/midi_sources/moonlight_1.mid"
            )),
            "月光奏鸣曲第一乐章",
        ),
        (
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tools/midi_sources/pathetique_2.mid"
            )),
            "悲怆奏鸣曲第二乐章",
        ),
        (
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tools/midi_sources/ave_maria_gounod.mid"
            )),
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

        let parsed = parse_sheet(
            &crate::domain::document::format::playable_body(&res.jianpu),
            0,
        );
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

    let parsed = parse_sheet(
        &crate::domain::document::format::playable_body(&res.jianpu),
        0,
    );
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
) -> (ConvertResult, crate::domain::score::ParsedSheet) {
    let r = convert_midi_to_jianpu(file, opts).unwrap();
    let d = crate::domain::document::format::load_from_bytes(r.jianpu.as_bytes()).unwrap();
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
    let notes =
        recorded_bytes(b"\0\x90\x3c\x40\0\x91\x40\x40\x83\x60\x80\x3c\0\0\x81\x40\0\0\xff\x2f\0");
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
            assert_eq!(
                event.note,
                crate::domain::score::idv_key(pitch as i32),
                "1={key}"
            );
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
