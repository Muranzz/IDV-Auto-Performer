use crate::infra::windows as win;
use crate::meta;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

const WAIT_INFINITE: u32 = 0xFFFF_FFFF;
/// Updater helper mode. Never returns.
///
/// Args: `___ORIGIN_ME___ <parent_pid> <zip_path> <target_dir> <binary_name>`
pub fn helper_main(args: &[String]) -> ! {
    let parent_pid: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
    let zip_path = PathBuf::from(args.get(3).cloned().unwrap_or_default());
    let target_dir = PathBuf::from(args.get(4).cloned().unwrap_or_default());
    let binary_name = args
        .get(5)
        .cloned()
        .unwrap_or_else(|| meta::BINARY_FILENAME.to_string());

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
        let _ = std::process::Command::new(&exe)
            .current_dir(&target_dir)
            .spawn();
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
