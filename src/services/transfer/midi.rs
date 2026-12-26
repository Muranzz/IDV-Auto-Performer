//! 桌面与命令行共用读取、解析和转换入口。预览额外检查加密导出的长度限制。
pub(crate) use crate::domain::midi_import::convert_midi_to_jianpu as convert;
use crate::domain::{
    document::{
        codec as encrypt,
        song_info::{Field, SongInfo},
    },
    midi_import::{parse_midi_bytes, ConvertOptions, ConvertResult, ParsedMidiFile},
};
use std::path::{Path, PathBuf};

pub(crate) fn read(path: &Path) -> Result<ParsedMidiFile, String> {
    use std::io::Read;
    const LIMIT: u64 = 64 * 1024 * 1024;
    let mut data = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(LIMIT + 1).read_to_end(&mut data))
        .map_err(|e| format!("无法读取 MIDI 文件：{e}"))?;
    if data.len() as u64 > LIMIT {
        return Err("MIDI 文件超过 64 MB".into());
    }
    parse_midi_bytes(&data)
}

pub(crate) fn preview(
    file: &ParsedMidiFile,
    opts: &ConvertOptions,
) -> Result<ConvertResult, String> {
    let mut result = convert(file, opts);
    if let Ok(converted) = &mut result {
        let (header, body) = encrypt::dms_section_lengths(&converted.jianpu);
        if header.max(body) > u16::MAX as usize {
            converted
                .warnings
                .push("谱面超过加密 DMS 的单段上限，仍可保存为未加密 DMS。".into());
        }
    }

    result
}

pub(crate) fn prepare(
    res: &ConvertResult,
    title: &str,
    author: &str,
) -> Result<String, &'static str> {
    let mut info = SongInfo::from_document(&res.jianpu);
    if !title.trim().is_empty() {
        *info.value_mut(Field::Title) = title.to_owned();
    }
    *info.value_mut(Field::Author) = author.to_owned();
    info.apply(&res.jianpu)
}
pub(crate) fn store(root: &Path, stem: &str, document: &str) -> Result<PathBuf, String> {
    let stem = stem.trim_start_matches('.').trim();
    let title = if stem.is_empty() { "MIDI" } else { stem };
    let base = format!(
        "{}（MIDI转简谱）",
        title.chars().take(100).collect::<String>()
    );
    super::dms::write_copy(root, &base, document.as_bytes())
}
