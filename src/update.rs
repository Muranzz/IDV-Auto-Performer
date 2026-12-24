//! Auto-update + self-update helper.
//!
//! Port of `update.ahk` / `updater.c`:
//! * once per day, fetch `version.txt` from the configured feed(s) in
//!   `setting.ini` `[update] feed=...` (semicolon-separated base URLs);
//! * ask the user before downloading when a newer semantic version exists;
//! * download `AutoPianoPuppet.zip`, verify its SHA-256 sidecar
//!   (`AutoPianoPuppet.zip.sha256`), then run the same executable in updater
//!   mode (`___ORIGIN_ME___`) from a temporary copy: wait for the parent to
//!   exit, extract the zip over the install directory, start the new binary
//!   and delete the temporary helper.
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

use crate::meta;
use crate::settings::{IniFile, Settings};
use crate::win;

const WAIT_INFINITE: u32 = 0xFFFF_FFFF;

#[derive(Debug, Clone)]
pub enum UpdateEvent {
    Available { version: String, base_url: String },
    UpToDate,
    Failed,
    DownloadReady,
    DownloadFailed(String),
}

pub fn today_mmdd() -> String {
    let t = win::local_time();
    format!("{:02}{:02}", t.month, t.day)
}

fn parse_version(v: &str) -> Option<(u32, u32, u32)> {
    let mut it = v.trim().split('.');
    let a = it.next()?.parse().ok()?;
    let b = it.next()?.parse().ok()?;
    let c = it.next()?.parse().ok()?;
    if it.next().is_some() {
        return None;
    }
    Some((a, b, c))
}

fn is_newer(remote: &str, current: &str) -> bool {
    match (parse_version(remote), parse_version(current)) {
        (Some(r), Some(c)) => r > c,
        _ => false,
    }
}

/// Split `[update] feed` into normalized base URLs. Each entry is trimmed
/// and guaranteed to end with `/`.
pub fn parse_feeds(raw: &str) -> Vec<String> {
    raw.split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            if s.ends_with('/') {
                s.to_string()
            } else {
                format!("{s}/")
            }
        })
        .collect()
}

/// Parse a SHA-256 sidecar file (`<hex>  filename` is also accepted).
pub fn parse_sha256_text(text: &str) -> Option<String> {
    let token = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())?
        .split_whitespace()
        .next()?;
    if token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(token.to_ascii_lowercase())
    } else {
        None
    }
}

/// SHA-256 (FIPS 180-4), used to verify downloaded update archives without
/// adding a third-party dependency.
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, word) in chunk.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = String::with_capacity(64);
    for part in h {
        out.push_str(&format!("{part:08x}"));
    }
    out
}

fn mark_checked(ini_path: &Path) {
    let mut ini = IniFile::load(ini_path);
    ini.set("update", "last", &today_mmdd());
    let _ = ini.save(ini_path);
}

/// Spawn the background update check (no-op in non-admin builds is not
/// required; the check itself never needs elevation).
pub fn check_in_background(
    settings: Settings,
    ini_path: PathBuf,
    tx: Sender<UpdateEvent>,
) {
    std::thread::spawn(move || {
        let today = today_mmdd();
        if !settings.auto_update {
            crate::logging::write("已关闭自动更新，跳过检查", 0);
            if settings.last_update != today {
                mark_checked(&ini_path);
            }
            return;
        }
        if settings.last_update == today {
            return;
        }
        crate::logging::write("正在检查更新", 0);

        let feeds = parse_feeds(&settings.update_feed);
        if feeds.is_empty() {
            crate::logging::write(
                "未配置更新源（setting.ini 的 [update] feed），跳过自动更新检查",
                0,
            );
            mark_checked(&ini_path);
            let _ = tx.send(UpdateEvent::UpToDate);
            return;
        }

        for (idx, base) in feeds.iter().enumerate() {
            let url = format!("{base}{}", meta::VERSION_FILENAME);
            match win::http_get(&url, 10_000) {
                Ok(body) => {
                    let remote = String::from_utf8_lossy(&body).trim().to_string();
                    crate::logging::write(&format!("更新请求成功，最新版本={remote}"), 1);
                    if is_newer(&remote, meta::VERSION) {
                        let _ = tx.send(UpdateEvent::Available {
                            version: remote,
                            base_url: base.clone(),
                        });
                    } else {
                        mark_checked(&ini_path);
                        let _ = tx.send(UpdateEvent::UpToDate);
                    }
                    return;
                }
                Err(e) => {
                    crate::logging::write(&format!("更新源 {} 请求失败：{e}", idx + 1), 1);
                }
            }
        }
        let _ = tx.send(UpdateEvent::Failed);
    });
}

/// Download the release zip and launch the temporary updater helper.
pub fn download_in_background(base_url: String, ini_path: PathBuf, tx: Sender<UpdateEvent>) {
    std::thread::spawn(move || {
        let target_dir = win::current_exe()
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."));
        let zip_path = target_dir.join(meta::DOWNLOAD_FILENAME);
        if zip_path.exists() {
            let _ = std::fs::remove_file(&zip_path);
        }
        let checksum_url = format!("{base_url}{}", meta::CHECKSUM_FILENAME);
        let checksum_body = match win::http_get(&checksum_url, 30_000) {
            Ok(b) => b,
            Err(e) => {
                let _ = tx.send(UpdateEvent::DownloadFailed(format!(
                    "无法获取更新包校验文件：{e}"
                )));
                return;
            }
        };
        let expected = match parse_sha256_text(&String::from_utf8_lossy(&checksum_body)) {
            Some(v) => v,
            None => {
                let _ = tx.send(UpdateEvent::DownloadFailed(
                    "更新包校验文件格式无效（应为 64 位十六进制 SHA-256）".to_string(),
                ));
                return;
            }
        };

        let url = format!("{base_url}{}", meta::DOWNLOAD_FILENAME);
        let body = match win::http_get(&url, 60_000) {
            Ok(b) => b,
            Err(e) => {
                let _ = tx.send(UpdateEvent::DownloadFailed(e));
                return;
            }
        };
        let actual = sha256_hex(&body);
        if !actual.eq_ignore_ascii_case(&expected) {
            let _ = tx.send(UpdateEvent::DownloadFailed(format!(
                "更新包完整性校验失败：期望 SHA-256 {expected}，实际 {actual}。已取消安装。"
            )));
            return;
        }
        if let Err(e) = std::fs::write(&zip_path, &body) {
            let _ = tx.send(UpdateEvent::DownloadFailed(e.to_string()));
            return;
        }
        mark_checked(&ini_path);

        // Copy ourselves to a temp helper so the install dir binary isn't locked.
        let self_exe = win::current_exe();
        let helper = std::env::temp_dir().join(format!("auto_piano_puppet_updater_{}.exe", std::process::id()));
        if let Err(e) = std::fs::copy(&self_exe, &helper) {
            let _ = tx.send(UpdateEvent::DownloadFailed(e.to_string()));
            return;
        }
        let spawned = std::process::Command::new(&helper)
            .arg("___ORIGIN_ME___")
            .arg(std::process::id().to_string())
            .arg(&zip_path)
            .arg(&target_dir)
            .arg(meta::BINARY_FILENAME)
            .spawn();
        match spawned {
            Ok(_) => {
                let _ = tx.send(UpdateEvent::DownloadReady);
            }
            Err(e) => {
                let _ = tx.send(UpdateEvent::DownloadFailed(e.to_string()));
            }
        }
    });
}

/// Updater helper mode. Never returns.
///
/// Args: `___ORIGIN_ME___ <parent_pid> <zip_path> <target_dir> <binary_name>`
pub fn helper_main(args: &[String]) -> ! {
    let parent_pid: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
    let zip_path = PathBuf::from(args.get(3).cloned().unwrap_or_default());
    let target_dir = PathBuf::from(args.get(4).cloned().unwrap_or_default());
    let binary_name = args.get(5).cloned().unwrap_or_else(|| meta::BINARY_FILENAME.to_string());

    // 1. wait for the previous instance to exit. No fixed timeout: the update
    // dialog may stay open for a long time before the user clicks "立即重启",
    // and overwriting the running exe would fail.
    if parent_pid != 0 {
        unsafe {
            let handle = win::OpenProcess(0x0010_0000 /* SYNCHRONIZE */, 0, parent_pid);
            if !handle.is_null() {
                win::WaitForSingleObject(handle, WAIT_INFINITE);
                win::CloseHandle(handle);
            }
        }
    }

    // 2. extract the archive over the install directory
    let extract_result = extract_zip(&zip_path, &target_dir);
    let _ = std::fs::remove_file(&zip_path);

    if let Err(e) = &extract_result {
        // The main UI has already exited, so leave a diagnostic file next to
        // the app for troubleshooting instead of failing silently.
        let _ = std::fs::write(
            target_dir.join("update_error.log"),
            format!("更新解压失败：{e}\r\n"),
        );
    }

    if extract_result.is_ok() {
        // 3. start the new binary
        let exe = target_dir.join(&binary_name);
        let _ = std::process::Command::new(&exe).current_dir(&target_dir).spawn();
    }

    // 4. delete this temporary helper shortly after exit
    let self_path = win::current_exe();
    if let Ok(self_str) = self_path.into_os_string().into_string() {
        let _ = std::process::Command::new("cmd")
            .args([
                "/C",
                "ping -n 2 127.0.0.1 > NUL & del /f /q",
                &format!("\"{self_str}\""),
            ])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
    std::process::exit(extract_result.map(|_| 0).unwrap_or(1));
}

fn extract_zip(zip_path: &Path, target_dir: &Path) -> Result<(), String> {
    let file = File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = entry.enclosed_name() else {
            continue;
        };
        let out_path = target_dir.join(rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&out_path).map_err(|e| e.to_string())?;
        } else {
            if let Some(parent) = out_path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let mut out_file = File::create(&out_path).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut out_file).map_err(|e| e.to_string())?;
            let _ = out_file.flush();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison() {
        assert!(is_newer("0.99.10", "0.99.9"));
        assert!(is_newer("1.0.0", "0.99.9"));
        assert!(!is_newer("0.99.9", "0.99.9"));
        assert!(!is_newer("0.99.8", "0.99.9"));
        assert!(!is_newer("garbage", "0.99.9"));
    }

    #[test]
    fn sha256_matches_standard_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"The quick brown fox jumps over the lazy dog"),
            "d7a8fbb307d7809469ca9abcb0082e4f8d5651e46d3cdb762d02d0bf37c9e592"
        );
    }

    #[test]
    fn sha256_sidecar_parsing() {
        let h = "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD";
        assert_eq!(parse_sha256_text(h), Some(h.to_ascii_lowercase()));
        assert_eq!(
            parse_sha256_text(&format!("{h}  AutoPianoPuppet.zip\n")),
            Some(h.to_ascii_lowercase())
        );
        assert_eq!(parse_sha256_text("not-a-hash"), None);
        assert_eq!(parse_sha256_text(""), None);
    }

    #[test]
    fn feed_list_parsing() {
        assert_eq!(
            parse_feeds(" https://example.com/releases/ ; ;https://mirror.example.com/rel "),
            vec![
                "https://example.com/releases/".to_string(),
                "https://mirror.example.com/rel/".to_string()
            ]
        );
        assert!(parse_feeds("  ").is_empty());
    }
}