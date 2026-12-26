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
mod bootstrap;
mod cli;
mod domain;
mod infra;
mod meta;
mod services;
fn main() {
    let args: Vec<String> = std::env::args().collect();

    // self-update helper mode
    if args.len() >= 6 && args[1] == "___ORIGIN_ME___" {
        infra::installer::helper_main(&args);
    }

    if let Some(code) = cli::dispatch(&args) {
        std::process::exit(code);
    }
    bootstrap::run(&args);
}
