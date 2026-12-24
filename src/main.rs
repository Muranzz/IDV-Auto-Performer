#![windows_subsystem = "windows"]
//! Rust rewrite of Nigh/DoMiSo-Universal (AutoHotkey v1) — entry point.
//!
//! CLI modes kept for automation/testing:
//!   `--out=version`            write `version.txt` (like the ahk2exe build step)
//!   `--dump <sheet> <out.json>` parse a sheet and dump the result as JSON
//!   `___ORIGIN_ME___ ...`       self-update helper mode (internal)

mod app;
mod encrypt;
mod genshin;
mod hotkeys;
mod logging;
mod meta;
mod midi;
mod settings;
mod sheet;
mod update;
mod win;

use std::path::{Path, PathBuf};

use settings::{IniFile, Settings};
use sheet::{parse_sheet_layout, BlackKeyMode, GameMode, KeyLayout};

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
    //   --dump <sheet> <out.json> [--mode=idv] [--idv-blackkeys] [--blackmode=0..3]
    // Without extra flags this stays on the Genshin / ignore-black-keys baseline.
    if args.len() >= 3 && args[1] == "--dump" {
        let out = args
            .get(3)
            .filter(|a| !a.starts_with("--"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("dump.json"));
        let mut mode = GameMode::Genshin;
        let mut idv_black = false;
        let mut black_mode = BlackKeyMode::Off;
        for a in args.iter().skip(3) {
            if let Some(v) = a.strip_prefix("--mode=") {
                mode = if v == "idv" || v == "identityv" || v == "第五人格" {
                    GameMode::IdentityV
                } else {
                    GameMode::Genshin
                };
            } else if a == "--idv-blackkeys" {
                idv_black = true;
            } else if let Some(v) = a.strip_prefix("--blackmode=") {
                black_mode = BlackKeyMode::from_code(v.parse().unwrap_or(0));
            }
        }
        let layout = KeyLayout::new(mode, idv_black, black_mode);
        dump_file(Path::new(&args[2]), &out, layout);
        return;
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

    logging::init(settings.log_level);
    let t = win::local_time();
    logging::write(
        &format!("启动于 {}-{:02}-{:02}", t.year, t.month, t.day),
        0,
    );

    win::timer_resolution_begin();
    let result = app::run();
    win::timer_resolution_end();
    logging::flush();
    if let Err(e) = result {
        logging::write(&format!("界面运行出错：{e}"), 0);
    }
}

fn dump_file(input: &Path, output: &Path, layout: KeyLayout) {
    let data = std::fs::read(input).unwrap_or_default();
    let content: String = if encrypt::is_dms_bytes(&data) {
        encrypt::decrypt_dms(&data)
            .map(|(_, cipher)| cipher)
            .unwrap_or_default()
    } else {
        let text = String::from_utf8_lossy(&data).into_owned();
        if encrypt::has_publish_mark(&text) {
            encrypt::dms_parser(&text).1
        } else {
            text
        }
    };
    let parsed = parse_sheet_layout(&content, 0, layout);

    let mut json = String::new();
    json.push_str("{\n");
    json.push_str(&format!("  \"beats\": {},\n", json_num(parsed.total_beats)));
    json.push_str(&format!("  \"note_count\": {},\n", parsed.note_count));
    json.push_str(&format!(
        "  \"genshin_fit_count\": {},\n",
        parsed.genshin_fit_count
    ));
    json.push_str(&format!(
        "  \"status\": \"{}\",\n",
        parsed.status_text().replace('"', "\\\"")
    ));

    json.push_str("  \"genshin\": [");
    for (i, n) in parsed.genshin.iter().enumerate() {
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

    let _ = std::fs::write(output, json);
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