use super::*;

/// Convert `input` `.mid` to jianpu at `output` and write a JSON summary to
/// `report`. Returns process exit code `0` on success, `1` on failure.
pub(super) fn import_midi_cli(input: &Path, output: &Path, report: &Path, flags: &[String]) -> i32 {
    // 即使转换失败也会写报告，因此必须先检查报告路径。
    if same_path(input, report) || same_path(output, report) {
        return 1;
    }
    let fail = |msg: &str| {
        let json = format!("{{\n  \"ok\": false,\n  \"error\": {}\n}}\n", json_str(msg));
        let _ = std::fs::write(report, json);
        1
    };
    if same_path(input, output) {
        return fail("输出路径与源 MIDI 重复");
    }
    use crate::services::transfer::midi;
    let file = match midi::read(input) {
        Ok(f) => f,
        Err(e) => return fail(&e),
    };
    let title = input
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "MIDI 导入".to_string());
    let mut opts = midi_import::ConvertOptions {
        title,
        ..Default::default()
    };
    use midi_import::{ConvertMode, TrackSelect};
    for flag in flags {
        match flag.as_str() {
            "--mode=poly" => opts.mode = ConvertMode::Polyphonic,
            "--mode=melody" => opts.mode = ConvertMode::Melody,
            "--mode=block" => opts.mode = ConvertMode::Block,
            "--track=all" => opts.track_select = TrackSelect::All,
            "--track=smart" => opts.track_select = TrackSelect::Smart,
            "--sustain" => opts.sustain = true,
            "--skip-drums" => opts.skip_drums = true,
            "--no-triplets" => opts.triplets = false,
            "--grid=8" => opts.grid = 8,
            "--grid=16" => opts.grid = 16,
            s if s.starts_with("--channel=") => match s[10..].parse::<u8>() {
                Ok(ch @ 1..=16) => opts.channel = Some(ch - 1),
                _ => return fail("通道范围为 1 到 16"),
            },
            s if s.starts_with("--track=") => match s[8..].parse::<usize>() {
                Ok(track) => opts.track_select = TrackSelect::Track(track),
                _ => return fail("轨道编号应为非负整数"),
            },
            s if s.starts_with("--bpm=") => match s[6..].parse::<f64>() {
                Ok(n) => opts.bpm = Some(n),
                _ => return fail("BPM 应为数字"),
            },
            s => return fail(&format!("不支持的参数 {s}")),
        }
    }
    let res = match midi::convert(&file, &opts) {
        Ok(r) => r,
        Err(e) => return fail(&e),
    };
    if let Some(parent) = output.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(parent);
        }
    }
    // `res.jianpu` is already canonical text-DMS content (metadata lines above
    // `======`, then `1=`/`bpm=` and jianpu notes below it). Written as UTF-8 it
    // serves both `.dms` (unencrypted text DMS) and legacy `.txt` outputs.
    if let Err(e) = std::fs::write(output, res.jianpu.as_bytes()) {
        return fail(&format!("无法写入简谱文件：{e}"));
    }
    let parsed = parse_sheet(&sheet_io::playable_body(&res.jianpu), 0);
    let warnings_json = res
        .warnings
        .iter()
        .map(|w| json_str(w))
        .collect::<Vec<_>>()
        .join(", ");
    let json = format!(
        concat!(
            "{{\n",
            "  \"ok\": true,\n",
            "  \"key\": {},\n",
            "  \"bpm\": {},\n",
            "  \"octave_shift\": {},\n",
            "  \"original_notes\": {},\n",
            "  \"kept_notes\": {},\n",
            "  \"dropped_notes\": {},\n",
            "  \"folded_notes\": {},\n",
            "  \"merged_notes\": {},\n",
            "  \"filtered_notes\": {},\n",
            "  \"shortened_notes\": {},\n",
            "  \"shortened_pedal_tails\": {},\n",
            "  \"lengthened_notes\": {},\n",
            "  \"note_count\": {},\n",
            "  \"fit_count\": {},\n",
            "  \"total_beats\": {},\n",
            "  \"warnings\": [{}]\n",
            "}}\n"
        ),
        json_str(&res.key),
        res.bpm,
        res.octave_shift,
        res.original_notes,
        res.kept_notes,
        res.dropped_notes,
        res.folded_notes,
        res.merged_notes,
        res.filtered_notes,
        res.shortened_notes,
        res.shortened_pedal_tails,
        res.lengthened_notes,
        parsed.note_count,
        parsed.fit_count,
        json_num(parsed.total_beats),
        warnings_json,
    );
    if std::fs::write(report, json).is_err() {
        return 1;
    }
    0
}
