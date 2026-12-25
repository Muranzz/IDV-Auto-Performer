#![windows_subsystem = "windows"]
//! IDV Auto Performer (第五人格演奏助手) — application entry point.
//!
//! Modes:
//! * no arguments — launch the egui desktop app (with the system tray);
//! * `--out=version` — write the current version to `version.txt` (packaging);
//! * `--dump <sheet> <out.json>` — parse a sheet and dump JSON (tooling/tests);
//! * `--import-midi <in.mid> <out.txt|out.dms> [report.json]` — convert a MIDI file to
//!   jianpu and write a JSON report (experimental, no admin prompt);
//! * `___ORIGIN_ME___ ...` — internal self-update helper mode.
//!
//! On startup the working directory is switched to the executable's folder so
//! all relative paths (`setting.ini`, `乐谱\`, logs) live next to the binary.

mod app;
mod encrypt;
mod hotkeys;
mod library;
mod logging;
mod meta;
mod midi;
mod midi_import;
mod player;
mod practice;
mod score_view;
mod settings;
mod sheet;
mod sheet_io;
mod update;
mod win;

use std::path::{Path, PathBuf};

use settings::{IniFile, Settings};
use sheet::parse_sheet;

fn main() {
    let args: Vec<String> = std::env::args().collect();

    // self-update helper mode
    if args.len() >= 6 && args[1] == "___ORIGIN_ME___" {
        update::helper_main(&args);
    }

    // build-script compatibility: write version.txt
    for a in args.iter().skip(1) {
        if let Some(value) = a.strip_prefix("--out=") {
            if value == "version" {
                let _ = std::fs::write(meta::VERSION_FILENAME, meta::VERSION);
                return;
            }
        }
    }

    // test / automation hook: parse a sheet and dump JSON
    //   --dump <sheet> <out.json>
    // Always uses the Identity V 36-key layout.
    if args.get(1).is_some_and(|a| a == "--dump") {
        if args.len() < 3 {
            std::process::exit(2);
        }
        let out = args
            .get(3)
            .filter(|a| !a.starts_with("--"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("dump.json"));
        if dump_file(Path::new(&args[2]), &out).is_err() {
            std::process::exit(1);
        }
        return;
    }

    // MIDI import hook: convert .mid to jianpu and write a JSON report.
    // Runs before cwd change and admin elevation so batch/CI use is silent.
    //   --import-midi <in.mid> <out.txt|out.dms> [report.json]
    if args.get(1).is_some_and(|a| a == "--import-midi") {
        if args.len() < 4 {
            std::process::exit(2);
        }
        let report_path = args
            .get(4)
            .filter(|a| !a.starts_with("--"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(format!("{}.json", args[3])));
        let flags = &args[if args.get(4).is_some_and(|s| !s.starts_with("--")) {
            5
        } else {
            4
        }..];
        let code = import_midi_cli(
            Path::new(&args[2]),
            Path::new(&args[3]),
            &report_path,
            flags,
        );
        std::process::exit(code);
    }

    // like `SetWorkingDir %A_ScriptDir%`
    if let Some(dir) = win::current_exe().parent() {
        let _ = std::env::set_current_dir(dir);
    }

    let ini_path = PathBuf::from("setting.ini");
    let settings = Settings::from_ini(&IniFile::load(&ini_path));

    // `UAC()`: relaunch elevated unless non-admin mode is enabled
    if !settings.non_admin && !win::is_admin() && !args.iter().any(|a| a == "/restart") {
        if !win::relaunch_as_admin("/restart") {
            win::message_box_error(
                meta::NAME_ZH,
                "未获得管理员权限，无法启动自动演奏。\n\n\
                 请重新运行并在系统提示中选择「是」；\n\
                 如果只需要编辑和试听谱面，可在 setting.ini 的 [update] 段设置\n\
                 nonAdminMode=1 后再启动。",
            );
        }
        return;
    }

    // Single instance: a second launch (or an old copy still hiding in the
    // tray) must not open another main window / tray icon. Ask the running
    // instance to show its main window and exit this process instead.
    let Some(_single_instance) = win::acquire_single_instance() else {
        return;
    };
    let activate_event = _single_instance.activation_handle();
    if activate_event != 0 {
        std::thread::spawn(move || {
            while win::wait_for_activation_request(activate_event) {
                app::request_show_window();
            }
        });
    }

    logging::init(settings.log_level);
    let t = win::local_time();
    logging::write(&format!("启动于 {}-{:02}-{:02}", t.year, t.month, t.day), 0);

    win::timer_resolution_begin();
    let result = app::run();
    win::timer_resolution_end();
    logging::flush();
    if let Err(e) = result {
        logging::write(&format!("界面运行出错：{e}"), 0);
    }
}

/// 检查输入、乐谱和报告是否指向同一路径，包括相对路径和已存在的链接。
fn same_path(a: &Path, b: &Path) -> bool {
    let resolve = |p: &Path| {
        std::fs::canonicalize(p)
            .or_else(|_| {
                let absolute = std::path::absolute(p)?;
                if let (Some(parent), Some(file)) = (absolute.parent(), absolute.file_name()) {
                    if let Ok(dir) = parent.canonicalize() {
                        return Ok::<_, std::io::Error>(dir.join(file));
                    }
                }
                Ok(absolute)
            })
            .unwrap_or_else(|_| p.to_owned())
    };
    let (a, b) = (resolve(a), resolve(b));
    a == b
        || (cfg!(windows)
            && a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase())
}

fn dump_file(input: &Path, output: &Path) -> Result<(), String> {
    if same_path(input, output) {
        return Err("输出路径与源文件重复".into());
    }
    let data = std::fs::read(input).map_err(|e| e.to_string())?;
    // 离线检查可读取超过曲库大小限制的文本谱。损坏的二进制谱仍需报错。
    let content = if data.len() >= sheet_io::MAX_SHEET_BYTES && !encrypt::is_dms_bytes(&data) {
        sheet_io::playable_body(&sheet_io::decode_text_bytes(&data))
    } else {
        sheet_io::load_from_bytes(&data)?.body
    };
    let parsed = parse_sheet(&content, 0);

    let mut json = String::new();
    json.push_str("{\n");
    json.push_str(&format!("  \"beats\": {},\n", json_num(parsed.total_beats)));
    json.push_str(&format!("  \"note_count\": {},\n", parsed.note_count));
    json.push_str(&format!("  \"fit_count\": {},\n", parsed.fit_count));
    json.push_str(&format!(
        "  \"status\": \"{}\",\n",
        parsed.status_text().replace('"', "\\\"")
    ));

    json.push_str("  \"notes\": [");
    for (i, n) in parsed.notes.iter().enumerate() {
        if i > 0 {
            json.push(',');
        }
        let note = match n.note {
            Some(c) => format!("\"{c}\""),
            None => "null".to_string(),
        };
        json.push_str(&format!("[{},{},{}]", n.delay, n.time, note));
    }
    json.push_str("],\n");

    json.push_str("  \"midi\": {");
    for (i, (offset, events)) in parsed.timeline.map.iter().enumerate() {
        if i > 0 {
            json.push(',');
        }
        json.push_str(&format!("\n    \"{offset}\": ["));
        for (j, ev) in events.iter().enumerate() {
            if j > 0 {
                json.push(',');
            }
            match ev {
                sheet::MidiEvent::Instrument(sound) => {
                    json.push_str(&format!("[\"Instrument\",{sound}]"));
                }
                sheet::MidiEvent::NoteOn { index, velocity } => {
                    json.push_str(&format!("[\"NoteOn\",{index},{velocity}]"));
                }
                sheet::MidiEvent::NoteOff { index, velocity } => {
                    json.push_str(&format!("[\"NoteOff\",{index},{velocity}]"));
                }
            }
        }
        json.push(']');
    }
    json.push_str("\n  }\n}\n");

    std::fs::write(output, json).map_err(|e| e.to_string())
}

fn json_num(v: f64) -> String {
    if !v.is_finite() {
        return "0".to_string();
    }
    let s = format!("{}", v);
    if s.contains('.') || s.contains('e') || s.contains('E') {
        s
    } else {
        format!("{s}.0")
    }
}

fn json_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Convert `input` `.mid` to jianpu at `output` and write a JSON summary to
/// `report`. Returns process exit code `0` on success, `1` on failure.
fn import_midi_cli(input: &Path, output: &Path, report: &Path, flags: &[String]) -> i32 {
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
    if std::fs::metadata(input).is_ok_and(|m| m.len() > 64 * 1024 * 1024) {
        return fail("MIDI 文件超过 64 MB");
    }
    let data = match std::fs::read(input) {
        Ok(d) => d,
        Err(e) => return fail(&format!("无法读取 MIDI 文件：{e}")),
    };
    let file = match midi_import::parse_midi_bytes(&data) {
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
    let res = match midi_import::convert_midi_to_jianpu(&file, &opts) {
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

#[cfg(test)]
mod format_integration_tests {
    use super::*;

    #[test]
    fn cli_keeps_input_and_report_distinct_and_fails_on_read_or_write_errors() {
        let dir = std::env::temp_dir().join(format!(
            "idv-cli-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&dir).unwrap();
        let input = dir.join("source.mid");
        let output = dir.join("output.dms");
        let report = dir.join("report.json");
        assert!(dump_file(&input, &report).is_err());
        assert!(!report.exists());
        std::fs::write(&input, b"original").unwrap();
        assert_ne!(
            import_midi_cli(&input, &output, &dir.join("./source.mid"), &[]),
            0
        );
        assert_ne!(import_midi_cli(&input, &output, &output, &[]), 0);
        assert!(!output.exists());
        assert_ne!(import_midi_cli(&input, &input, &report, &[]), 0);
        assert!(dump_file(&input, &input).is_err());
        assert!(dump_file(&input, &dir).is_err());
        assert_eq!(std::fs::read(&input).unwrap(), b"original");
        for path in [input, report] {
            std::fs::remove_file(path).unwrap();
        }
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn zero_token_playback_semantics_remain_unchanged_and_detectable() {
        // Deliberate baseline guard: `0` keeps the inherited AHK playback rule
        // (sounds at the key base pitch and emits a key press) rather than being
        // silently turned into a pure rest. Callers can detect it via
        // `sheet_io::has_zero_tokens` and warn the user.
        let body = "1=C\nbpm=120\n0-\n";
        let parsed = parse_sheet(body, 0);
        assert_eq!(parsed.note_count, 1);
        assert_eq!(parsed.fit_count, 1);
        assert_eq!(parsed.notes.len(), 1);
        assert_eq!(parsed.notes[0].note, sheet::idv_key(60));
        assert_eq!(parsed.notes[0].delay, 0);
        assert_eq!(
            parsed.notes[0].time, 1000,
            "`0-` lasts two beats (1000ms at 120bpm)"
        );
        assert!(sheet_io::has_zero_tokens(body));
        assert!(sheet_io::has_zero_tokens("1=C\n( 0 3 ) { ~0 2 }"));
        assert!(!sheet_io::has_zero_tokens("1=C\nbpm=120\n1 2 3 -------1"));
    }

    #[test]
    fn text_dms_unified_body_drives_parser_follow_and_roundtrip() {
        // `bpm=` / `1=` above the divider must NOT leak into playback or staff
        // key signature; only the post-divider body is canonical.
        let raw = "标题：测试曲\r\nbpm=999\r\n1=G\r\n==============================\r\n1=C\r\nbpm=120\r\n1 2 ( 3 5 ) | -1 / 4# |\r\n";
        let loaded = sheet_io::load_from_bytes(raw.as_bytes()).unwrap();
        assert!(!loaded.encrypted);
        assert_eq!(loaded.kind, sheet_io::SheetSourceKind::TextDms);
        assert!(
            !loaded.body.contains("bpm=999"),
            "comment header bpm leaked into body"
        );

        let p_body = parse_sheet(&loaded.body, 0);
        let p_playable = parse_sheet(&sheet_io::playable_body(&loaded.full_text), 0);
        assert_eq!(p_body.notes, p_playable.notes);
        assert_eq!(p_body.timeline.map, p_playable.timeline.map);

        // Follow preview built from the same body must use body key signature
        // and produce no comment-header noise cards.
        let prev =
            score_view::build_score_preview(&loaded.body, score_view::FollowTextMode::Staff, 50);
        assert!(!prev.measures.is_empty());
        assert!(prev.measures.iter().all(|m| m.staff_key_label == "1=C"));
        assert!(prev.measures.iter().all(|m| !m.raw_source.contains("标题")));

        // Edit-save roundtrip preserves body timeline and comment header.
        let saved = sheet_io::serialize_edited_document(
            sheet_io::SheetSourceKind::TextDms,
            &loaded.full_text,
            &loaded.comment,
        );
        let reloaded = sheet_io::load_from_bytes(saved.as_bytes()).unwrap();
        assert_eq!(reloaded.comment, loaded.comment);
        assert_eq!(reloaded.body, loaded.body);
        let p_re = parse_sheet(&reloaded.body, 0);
        assert_eq!(p_body.notes, p_re.notes);
        assert_eq!(
            sheet_io::serialize_text_dms(&reloaded.comment, &reloaded.body),
            saved
        );
    }

    #[test]
    fn binary_dms_and_plain_dms_coexist_by_content_sniffing() {
        let src = "曲名：加密测试\n==============================\n1=G\nbpm=90\n1 2 3 4 |\n";
        let bin = encrypt::encrypt_dms(src, [0x11, 0x22, 0x33, 0x44]).unwrap();
        let l_bin = sheet_io::load_from_bytes(&bin).unwrap();
        assert!(l_bin.encrypted);
        assert_eq!(l_bin.kind, sheet_io::SheetSourceKind::BinaryDms);

        let l_txt = sheet_io::load_from_bytes(src.as_bytes()).unwrap();
        assert!(!l_txt.encrypted);
        assert_eq!(l_txt.kind, sheet_io::SheetSourceKind::TextDms);

        // Identical playable body -> identical timeline across containers.
        assert_eq!(
            parse_sheet(&l_bin.body, 0).notes,
            parse_sheet(&l_txt.body, 0).notes
        );
    }
}
