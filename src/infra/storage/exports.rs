/// Pick a non-existing `.dms` path in `dir` for `base_name`
/// (`base_name.dms`, `base_name_2.dms`, ...), avoiding same-second overwrites.

pub fn unique_publish_path(dir: &std::path::Path, base_name: &str) -> std::path::PathBuf {
    let first = dir.join(format!("{base_name}.dms"));
    if !first.exists() {
        return first;
    }
    for n in 2..=9999u32 {
        let candidate = dir.join(format!("{base_name}_{n}.dms"));
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(format!(
        "{base_name}_{}.dms",
        crate::infra::windows::local_time().milliseconds
    ))
}

/// Small non-cryptographic RNG for the 4-byte header key (the original used
/// `Random, rands, 0x00, 0xFF`; the cipher is obfuscation, not security).
pub fn random_key() -> [u8; 4] {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x1234_5678);
    let mut x = nanos ^ ((std::process::id() as u64) << 32) ^ 0x9E37_79B9_7F4A_7C15;
    let mut out = [0u8; 4];
    for v in out.iter_mut() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        *v = (x & 0xFF) as u8;
    }
    out
}

#[test]
fn unique_publish_path_avoids_same_second_overwrite() {
    let dir = std::env::temp_dir().join(format!("idv_publish_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let base = "IDVCipher_20261224120000";
    let first = unique_publish_path(&dir, base);
    assert_eq!(first.file_name().unwrap(), "IDVCipher_20261224120000.dms");
    std::fs::write(&first, b"x").unwrap();
    let second = unique_publish_path(&dir, base);
    assert_eq!(
        second.file_name().unwrap(),
        "IDVCipher_20261224120000_2.dms"
    );
    std::fs::write(&second, b"x").unwrap();
    let third = unique_publish_path(&dir, base);
    assert_eq!(third.file_name().unwrap(), "IDVCipher_20261224120000_3.dms");
    let _ = std::fs::remove_dir_all(&dir);
}

use std::io::{self, Write};

use std::path::{Path, PathBuf};
/// 只接受文件名。目录由文件夹选择器指定，避免名称改变写入位置。
pub(crate) fn checked_stem(name: &str) -> Result<&str, &'static str> {
    let name = name.trim();
    let stem = match name.rsplit_once('.') {
        Some((stem, ext)) if ext.eq_ignore_ascii_case("dms") => stem.trim(),
        _ => name,
    };
    if stem.is_empty() || stem.starts_with('.') || stem.ends_with('.') {
        return Err("请输入有效的文件名，开头和结尾不能是点。");
    }
    if stem
        .chars()
        .any(|c| c.is_control() || r#"<>:"/\|?*"#.contains(c))
    {
        return Err("文件名不能包含路径分隔符、冒号、引号或其他特殊符号。");
    }
    if stem.encode_utf16().count() > 240 {
        return Err("文件名过长，请缩短后重试。");
    }
    let first = stem
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    if matches!(
        first.as_str(),
        "CON" | "AUX" | "PRN" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|prefix| {
        first.strip_prefix(*prefix).is_some_and(|n| {
            matches!(
                n,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    }) {
        return Err("这是 Windows 保留名称，请换一个文件名。");
    }
    Ok(stem)
}

/// 预选的路径也可能被其他进程抢先创建。新文件独占创建，冲突时自动编号。
pub(crate) fn write_copy(dir: &Path, name: &str, data: &[u8]) -> Result<PathBuf, String> {
    let stem = checked_stem(name)?;
    std::fs::create_dir_all(dir).map_err(|e| format!("无法创建目录\n{}\n{e}", dir.display()))?;
    for _ in 0..16 {
        let path = unique_publish_path(dir, stem);
        let mut file = match std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)
        {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("无法创建文件\n{}\n{e}", path.display())),
        };
        if let Err(e) = file.write_all(data).and_then(|_| file.flush()) {
            drop(file);
            let _ = std::fs::remove_file(&path);
            return Err(format!("写入失败\n{}\n{e}", path.display()));
        }
        return Ok(path);
    }
    Err("同名文件过多，请更换文件名。".into())
}
