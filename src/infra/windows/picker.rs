//! Windows 原生选择器。打开期间仅纠正未经用户操作的自动跳转。

use std::cell::Cell;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};

use std::time::{Duration, Instant};
use windows::core::{implement, w, Result, HRESULT, HSTRING};
use windows::Win32::Foundation::{ERROR_CANCELLED, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Shell::{Common::COMDLG_FILTERSPEC, *};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, SetWindowsHookExW, UnhookWindowsHookEx, MSG, PM_REMOVE, WH_GETMESSAGE,
    WH_MOUSE, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_POINTERDOWN,
    WM_RBUTTONDOWN, WM_SYSKEYDOWN, WM_XBUTTONDOWN,
};

#[derive(Clone, Copy)]
pub(crate) enum Picker {
    Sheet,
    Sheets,
    Midi,
    Export,
}

impl Picker {
    pub(crate) fn select(self, dir: Option<&Path>, owner: isize) -> Result<Vec<PathBuf>> {
        // 所有 Shell 接口都在 show 返回前释放，取消和报错时也配对清理 COM。
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let result = self.show(dir, owner);
            CoUninitialize();
            result
        }
    }
    unsafe fn show(self, dir: Option<&Path>, owner: isize) -> Result<Vec<PathBuf>> {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        let mut options = dialog.GetOptions()? | FOS_NOCHANGEDIR | FOS_FORCEFILESYSTEM;
        options |= match self {
            Self::Export => FOS_PICKFOLDERS,
            Self::Sheets => FOS_FILEMUSTEXIST | FOS_ALLOWMULTISELECT,
            _ => FOS_FILEMUSTEXIST,
        };
        dialog.SetOptions(options)?;
        let sheet = COMDLG_FILTERSPEC {
            pszName: w!("乐谱 (*.txt; *.dms)"),
            pszSpec: w!("*.txt;*.dms"),
        };
        let midi = COMDLG_FILTERSPEC {
            pszName: w!("MIDI 文件 (*.mid; *.midi)"),
            pszSpec: w!("*.mid;*.midi"),
        };
        match self {
            Self::Sheets => {
                dialog.SetTitle(w!("选择要导入的乐谱或 MIDI 文件"))?;
                dialog.SetFileTypes(&[
                    COMDLG_FILTERSPEC {
                        pszName: w!("所有支持的格式 (*.txt; *.dms; *.mid; *.midi)"),
                        pszSpec: w!("*.txt;*.dms;*.mid;*.midi"),
                    },
                    sheet,
                    midi,
                ])?;
            }
            Self::Sheet => {
                dialog.SetTitle(w!("选择谱面文件并导入乐谱文件夹"))?;
                dialog.SetFileTypes(&[sheet])?;
            }
            Self::Midi => {
                dialog.SetTitle(w!("选择要转换的 MIDI 文件"))?;
                dialog.SetFileTypes(&[midi])?;
            }
            Self::Export => dialog.SetTitle(w!("选择 DMS 导出目录"))?,
        }

        let cookie = if let Some(path) = dir {
            let initial: IShellItem =
                SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None)?;
            dialog.SetFolder(&initial)?;
            let events: IFileDialogEvents = FolderEvents {
                initial,
                state: Cell::new(Opening::Waiting),
            }
            .into();
            Some(dialog.Advise(&events)?)
        } else {
            None
        };
        let owner = HWND(owner as *mut _);
        // 只观察本线程的模态消息循环。无法识别用户操作时，保留系统的导航行为。
        let thread_id = GetCurrentThreadId();
        let mouse = SetWindowsHookExW(WH_MOUSE, Some(observe_mouse), None, thread_id);
        let messages = SetWindowsHookExW(WH_GETMESSAGE, Some(observe_message), None, thread_id);
        INTERACTED.set(mouse.is_err() || messages.is_err());
        let shown = dialog.Show(owner);
        for hook in [mouse, messages].into_iter().flatten() {
            let _ = UnhookWindowsHookEx(hook);
        }
        if let Some(cookie) = cookie {
            dialog.Unadvise(cookie)?;
        }
        if matches!(&shown, Err(e) if e.code() == HRESULT::from_win32(ERROR_CANCELLED.0)) {
            return Ok(Vec::new());
        }
        shown?;
        let items = dialog.GetResults()?;
        (0..items.GetCount()?)
            .map(|i| {
                let raw = items.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?;
                let path = std::ffi::OsString::from_wide(raw.as_wide());
                CoTaskMemFree(Some(raw.0.cast()));
                Ok(PathBuf::from(path))
            })
            .collect()
    }
}

thread_local! {
    static INTERACTED: Cell<bool> = const { Cell::new(false) };
}

// 对话框助手可能直接向地址栏投递 WM_LBUTTONDOWN。只将本线程鼠标队列中的
// 实际点击视为手动操作，忽略投递的模拟点击、鼠标移动和其他窗口的输入。
fn is_mouse_click(message: u32) -> bool {
    matches!(
        message,
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_MBUTTONDOWN | WM_RBUTTONDOWN | WM_XBUTTONDOWN
    )
}

unsafe extern "system" fn observe_mouse(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0 && is_mouse_click(wp.0 as u32) {
        INTERACTED.set(true);
    }
    CallNextHookEx(None, code, wp, lp)
}

fn is_key_or_touch(message: u32) -> bool {
    matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN | WM_POINTERDOWN)
}

// 只判断消息类型，不读取按键内容。
unsafe extern "system" fn observe_message(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0 && wp.0 == PM_REMOVE.0 as usize && !INTERACTED.get() {
        let message = (*(lp.0 as *const MSG)).message;
        if is_key_or_touch(message) {
            INTERACTED.set(true);
        }
    }
    CallNextHookEx(None, code, wp, lp)
}

// 部分文件对话框助手会在首个目录加载完成后再次导航。仅在刚打开、
// 用户没有操作时纠正一次。先消费状态再调用 SetFolder，避免重入循环。
#[derive(Clone, Copy)]
enum Opening {
    Waiting,
    Loaded(Instant),
    Done,
}

impl Opening {
    fn restore_once(state: &Cell<Self>, now: Instant, interacted: bool) -> bool {
        match state.replace(Self::Done) {
            _ if interacted => false,
            Self::Waiting => {
                state.set(Self::Loaded(now));
                false
            }
            Self::Loaded(start) => now.duration_since(start) < Duration::from_secs(1),
            Self::Done => false,
        }
    }
}

#[implement(IFileDialogEvents)]
struct FolderEvents {
    initial: IShellItem,
    state: Cell<Opening>,
}

impl IFileDialogEvents_Impl for FolderEvents_Impl {
    fn OnFolderChange(&self, dialog: Option<&IFileDialog>) -> Result<()> {
        let Some(dialog) = dialog else { return Ok(()) };
        if matches!(self.state.get(), Opening::Done) {
            return Ok(());
        }
        if Opening::restore_once(&self.state, Instant::now(), INTERACTED.get()) {
            unsafe {
                let cmp = dialog
                    .GetFolder()
                    .and_then(|folder| folder.Compare(&self.initial, SICHINT_CANONICAL.0 as u32));
                if !matches!(cmp, Ok(0)) {
                    let _ = dialog.SetFolder(&self.initial);
                }
            }
        }
        Ok(())
    }

    fn OnFolderChanging(&self, _: Option<&IFileDialog>, _: Option<&IShellItem>) -> Result<()> {
        Ok(())
    }
    fn OnFileOk(&self, _: Option<&IFileDialog>) -> Result<()> {
        Ok(())
    }
    fn OnSelectionChange(&self, _: Option<&IFileDialog>) -> Result<()> {
        Ok(())
    }
    fn OnTypeChange(&self, _: Option<&IFileDialog>) -> Result<()> {
        Ok(())
    }
    fn OnShareViolation(
        &self,
        _: Option<&IFileDialog>,
        _: Option<&IShellItem>,
    ) -> Result<FDE_SHAREVIOLATION_RESPONSE> {
        Ok(FDESVR_DEFAULT)
    }
    fn OnOverwrite(
        &self,
        _: Option<&IFileDialog>,
        _: Option<&IShellItem>,
    ) -> Result<FDE_OVERWRITE_RESPONSE> {
        Ok(FDEOR_DEFAULT)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_restores_an_automatic_jump_during_opening() {
        let start = Instant::now();
        use windows::Win32::UI::WindowsAndMessaging::WM_MOUSEMOVE;
        assert!(!is_key_or_touch(WM_LBUTTONDOWN));
        for (ms, message, restore) in [
            (450, WM_MOUSEMOVE, true),
            (450, WM_LBUTTONDOWN, false),
            (450, WM_KEYDOWN, false),
            (450, WM_POINTERDOWN, false),
            (1200, WM_MOUSEMOVE, false),
        ] {
            let state = Cell::new(Opening::Waiting);
            assert!(!Opening::restore_once(&state, start, false));
            let now = start + Duration::from_millis(ms);
            assert_eq!(
                Opening::restore_once(
                    &state,
                    now,
                    is_key_or_touch(message) || is_mouse_click(message)
                ),
                restore
            );
            assert!(!Opening::restore_once(&state, now, false));
        }
    }
}
