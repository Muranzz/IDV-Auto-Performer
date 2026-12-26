use super::*;
pub fn foreground_window() -> HWND {
    unsafe { GetForegroundWindow() }
}

/// Restore a minimized game window and ask Windows to bring it to the
/// foreground. `SetForegroundWindow` can still be refused by the foreground
/// lock; callers should verify `foreground_window() == hwnd` afterwards.
pub fn activate_window(hwnd: HWND) -> bool {
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, 9); // SW_RESTORE
        }
        SetForegroundWindow(hwnd) != 0
    }
}

/// Show a native blocking message box (used before the egui loop exists,
/// e.g. when UAC elevation is refused or on exit-time settings failure).
pub fn message_box_error(title: &str, text: &str) {
    let title_w = to_wide(title);
    let text_w = to_wide(text);
    unsafe {
        MessageBoxW(
            0,
            text_w.as_ptr(),
            title_w.as_ptr(),
            0x0000_0010, // MB_OK | MB_ICONERROR
        );
    }
}

pub fn window_pid(hwnd: HWND) -> u32 {
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
    }
    pid
}

pub fn foreground_is_self() -> bool {
    let fg = foreground_window();
    fg != 0 && window_pid(fg) == unsafe { GetCurrentProcessId() }
}

fn process_exe_name(pid: u32) -> Option<String> {
    unsafe {
        let handle = OpenProcess(0x1000, 0, pid); // PROCESS_QUERY_LIMITED_INFORMATION
        if handle.is_null() {
            return None;
        }
        let mut buf = [0u16; 520];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut size);
        CloseHandle(handle);
        if ok == 0 {
            return None;
        }
        Some(from_wide_buf(&buf[..size as usize]))
    }
}

fn collect_visible_windows() -> Vec<HWND> {
    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: isize) -> BOOL {
        let list = &mut *(lparam as *mut Vec<HWND>);
        if IsWindowVisible(hwnd) != 0 {
            list.push(hwnd);
        }
        1
    }
    let mut list: Vec<HWND> = Vec::new();
    unsafe {
        EnumWindows(Some(enum_proc), &mut list as *mut _ as isize);
    }
    list
}

fn window_area(hwnd: HWND) -> i64 {
    let mut rect = Rect::default();
    let ok = unsafe { GetWindowRect(hwnd, &mut rect as *mut Rect) };
    if ok == 0 {
        return 0;
    }
    let w = (rect.right - rect.left).max(0) as i64;
    let h = (rect.bottom - rect.top).max(0) as i64;
    w * h
}

/// Find the most plausible main window belonging to one of `exe_names`
/// (compared case-insensitively on the executable file name).
///
/// A process can own several visible top-level windows (splash screens,
/// overlays, IME helpers). Prefer an unowned window with a non-empty title
/// and the largest client area instead of blindly taking the first match.
pub fn find_window_by_exe(exe_names: &[&str]) -> Option<HWND> {
    let windows = collect_visible_windows();
    let mut cache: std::collections::HashMap<u32, Option<String>> =
        std::collections::HashMap::new();
    let mut best: Option<(HWND, (bool, bool, i64))> = None;
    for hwnd in windows {
        let pid = window_pid(hwnd);
        if pid == 0 {
            continue;
        }
        let name = cache.entry(pid).or_insert_with(|| {
            process_exe_name(pid).map(|p| p.rsplit(['\\', '/']).next().unwrap_or(&p).to_string())
        });
        if let Some(name) = name {
            if exe_names.iter().any(|n| name.eq_ignore_ascii_case(n)) {
                let owned = unsafe {
                    GetWindow(hwnd, 4 /* GW_OWNER */) != 0
                };
                let has_title = unsafe { GetWindowTextLengthW(hwnd) > 0 };
                let score = (!owned, has_title, window_area(hwnd));
                if best.map_or(true, |(_, current)| score > current) {
                    best = Some((hwnd, score));
                }
            }
        }
    }
    best.map(|(hwnd, _)| hwnd)
}

pub fn window_exists(hwnd: HWND) -> bool {
    hwnd != 0 && unsafe { IsWindow(hwnd) != 0 }
}

/// Locate this process's own main window, including while it is hidden in the
/// notification area. Used to wake the eframe UI loop from tray events.
pub fn find_own_main_window() -> Option<HWND> {
    find_own_window_by_title(crate::meta::NAME_ZH)
}

/// 只匹配本进程的窗口，避免多个实例之间互相修改窗口外观。
pub fn find_own_window_by_title(wanted: &str) -> Option<HWND> {
    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: isize) -> BOOL {
        let (wanted, found) = &mut *(lparam as *mut (&str, Option<HWND>));
        if window_pid(hwnd) != GetCurrentProcessId() {
            return 1;
        }
        // Match the exact window title so OpenGL/pbuffer/IME helper windows
        // (which may also be large and carry a title) are never picked.
        let mut title = [0u16; 128];
        let len = GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32);
        if len <= 0 {
            return 1;
        }
        let text = from_wide_buf(&title[..len as usize]);
        if text != *wanted {
            return 1;
        }
        *found = Some(hwnd);
        0
    }
    let mut ctx: (&str, Option<HWND>) = (wanted, None);
    unsafe {
        EnumWindows(Some(enum_proc), &mut ctx as *mut _ as isize);
    }
    ctx.1
}

/// Find any top-level window with the exact title (used as a fallback to
/// surface an already-running instance of the app).
pub fn find_window_by_title(wanted: &str) -> Option<HWND> {
    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: isize) -> BOOL {
        let (wanted, found) = &mut *(lparam as *mut (&str, Option<HWND>));
        let mut title = [0u16; 128];
        let len = GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32);
        if len <= 0 {
            return 1;
        }
        let text = from_wide_buf(&title[..len as usize]);
        if text != *wanted {
            return 1;
        }
        *found = Some(hwnd);
        0
    }
    let mut ctx: (&str, Option<HWND>) = (wanted, None);
    unsafe {
        EnumWindows(Some(enum_proc), &mut ctx as *mut _ as isize);
    }
    ctx.1
}

// ---------------------------------------------------------------------------
// Single-instance guard
// ---------------------------------------------------------------------------

mod popup;
pub(crate) use popup::{cursor_position, monitor_at, round_popup};

pub(crate) fn visible(hwnd: HWND) -> bool {
    hwnd != 0 && unsafe { IsWindowVisible(hwnd) != 0 }
}
pub(crate) fn minimized(hwnd: HWND) -> bool {
    hwnd != 0 && unsafe { IsIconic(hwnd) != 0 }
}
pub(crate) fn focus(hwnd: HWND) {
    if hwnd != 0 {
        unsafe {
            SetForegroundWindow(hwnd);
        }
    }
}
fn show_window(hwnd: HWND, command: i32) {
    if hwnd != 0 {
        unsafe {
            ShowWindow(hwnd, command);
        }
    }
}
pub(crate) fn show(hwnd: HWND) {
    show_window(hwnd, 5)
} // SW_SHOW
pub(crate) fn restore(hwnd: HWND) {
    show_window(hwnd, 9)
} // SW_RESTORE
pub(crate) fn hide(hwnd: HWND) {
    show_window(hwnd, 0)
} // SW_HIDE
