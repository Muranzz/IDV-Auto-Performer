//! 乐谱读写上限与曲库扫描、格式解析一致。
use crate::domain::document::format::MAX_SHEET_BYTES;
use std::{
    io::{self, Read},
    path::Path,
};

pub(crate) fn read(path: &Path) -> io::Result<Vec<u8>> {
    let mut data = Vec::new();
    std::fs::File::open(path)?
        .take(MAX_SHEET_BYTES as u64)
        .read_to_end(&mut data)?;
    Ok(data)
}

pub(crate) fn write(path: &Path, data: &[u8]) -> io::Result<()> {
    std::fs::write(path, data)
}
