//! Auto-update + self-update helper.
//!
//! Port of `update.ahk` / `updater.c`:
//! * once per day, fetch `version.txt` from the first reachable mirror;
//! * ask the user before downloading when a newer semantic version exists;
//! * download `DomisoGenshin.zip`, then run the same executable in updater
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

        let mirror_count = meta::MIRROR_LIST.len();
        let start = {
            let m = settings.mirror;
            if m > mirror_count as i32 || m <= 0 {
                1usize
            } else {
                m as usize
            }
        };

        for attempt in 0..mirror_count {
            let idx = (start - 1 + attempt) % mirror_count;
            let base = format!("{}{}", meta::MIRROR_LIST[idx], meta::DOWNLOAD_URL_PATH);
            let url = format!("{base}{}", meta::VERSION_FILENAME);
            match win::http_get(&url, 10_000) {
                Ok(body) => {
                    let remote = String::from_utf8_lossy(&body).trim().to_string();
                    crate::logging::write(&format!("更新请求成功，最新版本={remote}"), 1);
                    if is_newer(&remote, meta::VERSION) {
                        let _ = tx.send(UpdateEvent::Available {
                            version: remote,
                            base_url: base,
                        });
                    } else {
                        mark_checked(&ini_path);
                        let _ = tx.send(UpdateEvent::UpToDate);
                    }
                    return;
                }
                Err(e) => {
                    crate::logging::write(&format!("更新镜像 {} 请求失败：{e}", idx + 1), 1);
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
        let url = format!("{base_url}{}", meta::DOWNLOAD_FILENAME);
        let body = match win::http_get(&url, 60_000) {
            Ok(b) => b,
            Err(e) => {
                let _ = tx.send(UpdateEvent::DownloadFailed(e));
                return;
            }
        };
        if let Err(e) = std::fs::write(&zip_path, &body) {
            let _ = tx.send(UpdateEvent::DownloadFailed(e.to_string()));
            return;
        }
        mark_checked(&ini_path);

        // Copy ourselves to a temp helper so the install dir binary isn't locked.
        let self_exe = win::current_exe();
        let helper = std::env::temp_dir().join(format!("domiso_updater_{}.exe", std::process::id()));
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

    // 1. wait for the previous instance to exit
    if parent_pid != 0 {
        unsafe {
            let handle = win::OpenProcess(0x0010_0000 /* SYNCHRONIZE */, 0, parent_pid);
            if !handle.is_null() {
                win::WaitForSingleObject(handle, 60_000);
                win::CloseHandle(handle);
            }
        }
    }

    // 2. extract the archive over the install directory
    let extract_result = extract_zip(&zip_path, &target_dir);
    let _ = std::fs::remove_file(&zip_path);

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
}