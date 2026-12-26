//! 命令行入口在桌面启动、提权和切换目录之前执行。
use crate::domain::{
    document::{codec as encrypt, format as sheet_io},
    midi_import,
    score::{self as sheet, parse_sheet},
};
use crate::meta;
use std::path::{Path, PathBuf};
mod dump;
mod import_midi;
mod report;
use dump::dump_file;
use import_midi::import_midi_cli;
use report::*;
pub(crate) fn dispatch(args: &[String]) -> Option<i32> {
    // build-script compatibility: write version.txt
    for a in args.iter().skip(1) {
        if let Some(value) = a.strip_prefix("--out=") {
            if value == "version" {
                let _ = std::fs::write(meta::VERSION_FILENAME, meta::VERSION);
                return Some(0);
            }
        }
    }

    // test / automation hook: parse a sheet and dump JSON
    //   --dump <sheet> <out.json>
    // Always uses the Identity V 36-key layout.
    if args.get(1).is_some_and(|a| a == "--dump") {
        if args.len() < 3 {
            return Some(2);
        }
        let out = args
            .get(3)
            .filter(|a| !a.starts_with("--"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("dump.json"));
        if dump_file(Path::new(&args[2]), &out).is_err() {
            return Some(1);
        }
        return Some(0);
    }

    // MIDI import hook: convert .mid to jianpu and write a JSON report.
    // Runs before cwd change and admin elevation so batch/CI use is silent.
    //   --import-midi <in.mid> <out.txt|out.dms> [report.json]
    if args.get(1).is_some_and(|a| a == "--import-midi") {
        if args.len() < 4 {
            return Some(2);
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
        return Some(code);
    }

    None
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

#[cfg(test)]
mod format_integration_tests;
