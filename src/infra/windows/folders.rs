use super::*;
/// 使用当前账户实际的下载目录，包括被重定向到其他磁盘的位置。
pub fn downloads_dir() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{
        FOLDERID_Downloads, SHGetKnownFolderPath, KF_FLAG_DONT_VERIFY,
    };

    // SAFETY: 复制系统分配的宽字符串后立即释放，返回值不引用原缓冲区。
    unsafe {
        let raw = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DONT_VERIFY, None).ok()?;
        let path = std::ffi::OsString::from_wide(raw.as_wide());
        CoTaskMemFree(Some(raw.0.cast()));
        Some(path.into())
    }
}

/// 仅在系统资源管理器仍是默认处理程序时使用它的文件选中功能。
fn explorer_handles_folders() -> bool {
    use windows::core::{w, PWSTR};
    use windows::Win32::UI::Shell::{
        AssocQueryStringW, ASSOCF_INIT_FIXED_PROGID, ASSOCSTR_EXECUTABLE,
    };

    let mut buffer = [0u16; 1024];
    let mut len = buffer.len() as u32;
    // SAFETY: len 为输出缓冲区可容纳的 UTF-16 单元数，仅使用完整的查询结果。
    let status = unsafe {
        AssocQueryStringW(
            ASSOCF_INIT_FIXED_PROGID,
            ASSOCSTR_EXECUTABLE,
            w!("Folder"),
            w!("open"),
            PWSTR(buffer.as_mut_ptr()),
            &mut len,
        )
    };
    if status != windows::core::HRESULT(0) {
        return false;
    }
    let exe = String::from_utf16_lossy(&buffer[..len.saturating_sub(1) as usize]);
    std::path::Path::new(&exe)
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("explorer.exe"))
}

/// 由后台线程调用。交给 Windows 注册的文件夹处理程序，不向第三方文件管理器传递文件路径或 /select 参数。
pub fn open_folder(
    folder: &std::path::Path,
    select: Option<&std::path::Path>,
) -> Result<(), String> {
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::System::Com::{
        CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{
        ILCreateFromPathW, SHOpenFolderAndSelectItems, ShellExecuteExW, SEE_MASK_FLAG_NO_UI,
        SEE_MASK_NOASYNC, SHELLEXECUTEINFOW,
    };

    if !folder.is_dir() {
        return Err(format!("目录不存在或无法访问：{}", folder.display()));
    }
    let path = HSTRING::from(folder.as_os_str());
    // SAFETY: 此线程独立初始化 STA，调用期间保持路径有效，等 Shell 完成交接再清理 COM。
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .map_err(|e| e.to_string())?;
        let selected = select.is_some_and(|file| {
            if !explorer_handles_folders() {
                return false;
            }
            let item = ILCreateFromPathW(&HSTRING::from(file.as_os_str()));
            if item.is_null() {
                return false;
            }
            let ok = SHOpenFolderAndSelectItems(item, None, 0).is_ok();
            CoTaskMemFree(Some(item.cast()));
            ok
        });
        let result = if selected {
            Ok(())
        } else {
            ShellExecuteExW(&mut SHELLEXECUTEINFOW {
                cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
                fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
                lpVerb: w!("open"),
                lpFile: PCWSTR(path.as_ptr()),
                nShow: 1,
                ..Default::default()
            })
        };
        CoUninitialize();
        result.map_err(|e| format!("{}\n{e}", folder.display()))
    }
}

pub fn open_url(url: &str) {
    let verb = to_wide("open");
    let file = to_wide(url);
    unsafe {
        ShellExecuteW(
            0,
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        );
    }
}

/// 仅请求 Windows 将单个文件移入回收站。独立 STA 避免改变主线程的 COM 模式。
pub fn recycle_sheet(path: &std::path::Path) -> Result<(), String> {
    use windows::core::HSTRING;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{
        FileOperation, IFileOperation, IShellItem, SHCreateItemFromParsingName, FOFX_EARLYFAILURE,
        FOFX_RECYCLEONDELETE, FOF_NOERRORUI, FOF_SILENT,
    };
    let source = path.to_owned();
    let aborted = std::thread::spawn(move || -> windows::core::Result<bool> {
        // SAFETY: COM 对象在该线程创建和释放，操作结束后再匹配调用 CoUninitialize。
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let result = (|| {
                let op: IFileOperation =
                    CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
                let item: IShellItem =
                    SHCreateItemFromParsingName(&HSTRING::from(source.as_os_str()), None)?;
                op.SetOperationFlags(
                    FOFX_RECYCLEONDELETE | FOFX_EARLYFAILURE | FOF_NOERRORUI | FOF_SILENT,
                )?;
                op.DeleteItem(&item, None)?;
                op.PerformOperations()?;
                Ok(op.GetAnyOperationsAborted()?.as_bool())
            })();
            CoUninitialize();
            result
        }
    })
    .join()
    .map_err(|_| "回收站操作中断".to_owned())?
    .map_err(|err| err.to_string())?;
    if aborted || path.try_exists().unwrap_or(true) {
        return Err("操作已取消，或该位置不支持回收站。".into());
    }
    Ok(())
}

pub(crate) fn open_bundled_text(name: &str, content: &str) {
    let dir = std::env::temp_dir().join("idv_assistant");
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join(name);
    if std::fs::write(&file, content).is_ok() {
        let _ = std::process::Command::new("notepad.exe").arg(&file).spawn();
    }
}
