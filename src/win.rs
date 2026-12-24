//! Thin, dependency-free Win32 bindings used by the Rust port.
//!
//! Every function is declared directly against the system DLLs, so the binary
//! has no extra native dependencies beyond what Windows itself ships.

use std::ffi::c_void;
use std::path::PathBuf;

pub type HANDLE = *mut c_void;
pub type HWND = isize;
pub type BOOL = i32;
pub type DWORD = u32;
pub type UINT = u32;
pub type LPCWSTR = *const u16;
pub type LPWSTR = *mut u16;

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemTime {
    pub year: u16,
    pub month: u16,
    pub day_of_week: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
    pub milliseconds: u16,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
pub struct TokenElevation {
    pub token_is_elevated: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct KeybdInput {
    w_vk: u16,
    w_scan: u16,
    dw_flags: u32,
    time: u32,
    dw_extra_info: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct MouseInput {
    dx: i32,
    dy: i32,
    mouse_data: u32,
    dw_flags: u32,
    time: u32,
    dw_extra_info: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct HardwareInput {
    u_msg: u32,
    w_param_l: u16,
    w_param_h: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
union InputUnion {
    mi: MouseInput,
    ki: KeybdInput,
    hi: HardwareInput,
}

#[repr(C)]
pub struct Input {
    r#type: u32,
    u: InputUnion,
}

#[link(name = "kernel32")]
extern "system" {
    pub fn GetCurrentProcess() -> HANDLE;
    pub fn GetCurrentProcessId() -> DWORD;
    pub fn OpenProcess(desired_access: DWORD, inherit_handle: BOOL, process_id: DWORD) -> HANDLE;
    pub fn QueryFullProcessImageNameW(
        process: HANDLE,
        flags: DWORD,
        exe_name: LPWSTR,
        size: *mut DWORD,
    ) -> BOOL;
    pub fn CloseHandle(object: HANDLE) -> BOOL;
    pub fn GetLocalTime(time: *mut SystemTime);
    pub fn Sleep(ms: DWORD);
    pub fn WaitForSingleObject(handle: HANDLE, ms: DWORD) -> DWORD;
}

#[link(name = "user32")]
extern "system" {
    pub fn GetForegroundWindow() -> HWND;
    pub fn SetForegroundWindow(hwnd: HWND) -> BOOL;
    pub fn IsWindowVisible(hwnd: HWND) -> BOOL;
    pub fn IsWindow(hwnd: HWND) -> BOOL;
    pub fn EnumWindows(
        enum_func: Option<unsafe extern "system" fn(HWND, isize) -> BOOL>,
        lparam: isize,
    ) -> BOOL;
    pub fn GetWindowThreadProcessId(hwnd: HWND, process_id: *mut DWORD) -> DWORD;
    pub fn GetAsyncKeyState(vkey: i32) -> i16;
    pub fn MapVirtualKeyW(code: UINT, map_type: UINT) -> UINT;
    pub fn SendInput(count: UINT, inputs: *const Input, size: i32) -> UINT;
    pub fn GetWindow(hwnd: HWND, cmd: UINT) -> HWND;
    pub fn GetWindowTextLengthW(hwnd: HWND) -> i32;
    pub fn GetWindowRect(hwnd: HWND, rect: *mut Rect) -> BOOL;
    pub fn ShowWindow(hwnd: HWND, show_cmd: i32) -> BOOL;
    pub fn IsIconic(hwnd: HWND) -> BOOL;
    pub fn MessageBoxW(hwnd: HWND, text: LPCWSTR, caption: LPCWSTR, flags: UINT) -> i32;
}

#[link(name = "advapi32")]
extern "system" {
    fn OpenProcessToken(process: HANDLE, desired_access: DWORD, token: *mut HANDLE) -> BOOL;
    fn GetTokenInformation(
        token: HANDLE,
        class: u32,
        info: *mut c_void,
        length: DWORD,
        return_length: *mut DWORD,
    ) -> BOOL;
}

#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteW(
        hwnd: HWND,
        operation: LPCWSTR,
        file: LPCWSTR,
        parameters: LPCWSTR,
        directory: LPCWSTR,
        show_cmd: i32,
    ) -> isize;
}

#[link(name = "winmm")]
extern "system" {
    pub fn midiOutOpen(
        hmo: *mut HANDLE,
        device_id: UINT,
        callback: usize,
        instance: usize,
        flags: DWORD,
    ) -> UINT;
    pub fn midiOutClose(hmo: HANDLE) -> UINT;
    pub fn midiOutShortMsg(hmo: HANDLE, msg: DWORD) -> UINT;
    pub fn midiOutSetVolume(hmo: HANDLE, volume: DWORD) -> UINT;
    pub fn midiOutReset(hmo: HANDLE) -> UINT;
    pub fn timeBeginPeriod(period: UINT) -> UINT;
    pub fn timeEndPeriod(period: UINT) -> UINT;
}

#[link(name = "winhttp")]
extern "system" {
    fn WinHttpOpen(
        agent: LPCWSTR,
        access_type: DWORD,
        proxy: LPCWSTR,
        proxy_bypass: LPCWSTR,
        flags: DWORD,
    ) -> HANDLE;
    fn WinHttpConnect(session: HANDLE, server: LPCWSTR, port: u16, reserved: DWORD) -> HANDLE;
    fn WinHttpOpenRequest(
        connect: HANDLE,
        verb: LPCWSTR,
        object_name: LPCWSTR,
        version: LPCWSTR,
        referrer: LPCWSTR,
        accept_types: *const LPCWSTR,
        flags: DWORD,
    ) -> HANDLE;
    fn WinHttpSetTimeouts(
        internet: HANDLE,
        resolve_timeout: i32,
        connect_timeout: i32,
        send_timeout: i32,
        receive_timeout: i32,
    ) -> BOOL;
    fn WinHttpSendRequest(
        request: HANDLE,
        headers: LPCWSTR,
        headers_length: DWORD,
        optional: *const c_void,
        optional_length: DWORD,
        total_length: DWORD,
        context: usize,
    ) -> BOOL;
    fn WinHttpReceiveResponse(request: HANDLE, reserved: *mut c_void) -> BOOL;
    fn WinHttpQueryHeaders(
        request: HANDLE,
        info_level: DWORD,
        name: LPCWSTR,
        buffer: *mut c_void,
        buffer_length: *mut DWORD,
        index: *mut DWORD,
    ) -> BOOL;
    fn WinHttpQueryDataAvailable(request: HANDLE, number_of_bytes: *mut DWORD) -> BOOL;
    fn WinHttpReadData(
        request: HANDLE,
        buffer: *mut c_void,
        bytes_to_read: DWORD,
        bytes_read: *mut DWORD,
    ) -> BOOL;
    fn WinHttpCloseHandle(internet: HANDLE) -> BOOL;
}

pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn from_wide_buf(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

pub fn current_exe() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("Domiso-Genshin.exe"))
}

pub fn is_admin() -> bool {
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), 0x0008, &mut token) == 0 {
            return false;
        }
        let mut elevation = TokenElevation {
            token_is_elevated: 0,
        };
        let mut ret_len = 0u32;
        let ok = GetTokenInformation(
            token,
            20, // TokenElevation
            &mut elevation as *mut _ as *mut c_void,
            std::mem::size_of::<TokenElevation>() as u32,
            &mut ret_len,
        );
        CloseHandle(token);
        ok != 0 && elevation.token_is_elevated != 0
    }
}

/// Relaunch the current executable elevated (`ShellExecuteW` with "runas").
pub fn relaunch_as_admin(args: &str) -> bool {
    let exe = to_wide(&current_exe().to_string_lossy());
    let verb = to_wide("runas");
    let params = to_wide(args);
    unsafe {
        let r = ShellExecuteW(
            0,
            verb.as_ptr(),
            exe.as_ptr(),
            params.as_ptr(),
            std::ptr::null(),
            1, // SW_SHOWNORMAL
        );
        r > 32
    }
}

pub fn open_url(url: &str) {
    let verb = to_wide("open");
    let file = to_wide(url);
    unsafe {
        ShellExecuteW(0, verb.as_ptr(), file.as_ptr(), std::ptr::null(), std::ptr::null(), 1);
    }
}

pub fn local_time() -> SystemTime {
    let mut st = SystemTime::default();
    unsafe {
        GetLocalTime(&mut st);
    }
    st
}

/// `(hour, minute, second, millisecond)` for log lines.
pub fn local_clock() -> (u16, u16, u16, u16) {
    let st = local_time();
    (st.hour, st.minute, st.second, st.milliseconds)
}

pub fn timer_resolution_begin() {
    unsafe {
        timeBeginPeriod(1);
    }
}

pub fn timer_resolution_end() {
    unsafe {
        timeEndPeriod(1);
    }
}

pub fn sleep_ms(ms: u32) {
    unsafe {
        Sleep(ms);
    }
}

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
    let mut cache: std::collections::HashMap<u32, Option<String>> = std::collections::HashMap::new();
    let mut best: Option<(HWND, (bool, bool, i64))> = None;
    for hwnd in windows {
        let pid = window_pid(hwnd);
        if pid == 0 {
            continue;
        }
        let name = cache.entry(pid).or_insert_with(|| {
            process_exe_name(pid).map(|p| {
                p.rsplit(['\\', '/'])
                    .next()
                    .unwrap_or(&p)
                    .to_string()
            })
        });
        if let Some(name) = name {
            if exe_names.iter().any(|n| name.eq_ignore_ascii_case(n)) {
                let owned = unsafe { GetWindow(hwnd, 4 /* GW_OWNER */) != 0 };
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

/// Send a key press/release through `SendInput` with both virtual key and
/// scan code (matches AHK's Event send mode closely enough for game input).
pub fn send_key_vk(vk: u8, down: bool) {
    unsafe {
        let scan = MapVirtualKeyW(vk as u32, 0) as u16;
        let flags = if down { 0 } else { 0x0002 }; // KEYEVENTF_KEYUP
        let mut inputs = vec![Input {
            r#type: 1, // INPUT_KEYBOARD
            u: InputUnion {
                ki: KeybdInput {
                    w_vk: vk as u16,
                    w_scan: scan,
                    dw_flags: flags,
                    time: 0,
                    dw_extra_info: 0,
                },
            },
        }];
        // The game's PC key hints are physical-key based. Send only the
        // left-bracket scan code so the virtual-key event cannot be mapped
        // to the wrong character by the game's keyboard layout.
        if vk == 0xDB {
            inputs[0].u.ki.w_vk = 0;
            inputs[0].u.ki.dw_flags = 0x0008 | flags; // KEYEVENTF_SCANCODE
        }
        SendInput(
            inputs.len() as UINT,
            inputs.as_ptr(),
            std::mem::size_of::<Input>() as i32,
        );
    }
}

/// Is the virtual key currently held down? (used for global F8/F9 hotkeys)
pub fn is_key_down(vk: i32) -> bool {
    unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
}

// ---------------------------------------------------------------------------
// WinHTTP helpers
// ---------------------------------------------------------------------------

fn parse_http_url(url: &str) -> Option<(bool, String, String)> {
    let (secure, rest) = if let Some(r) = url.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = url.strip_prefix("http://") {
        (false, r)
    } else {
        return None;
    };
    let (host, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    Some((secure, host.to_string(), path.to_string()))
}

/// Blocking HTTP(S) GET implemented with WinHTTP.
/// Returns the body bytes; non-200 responses are reported as errors.
pub fn http_get(url: &str, timeout_ms: i32) -> Result<Vec<u8>, String> {
    let (secure, host, path) = parse_http_url(url).ok_or_else(|| format!("网址格式无效：{url}"))?;
    unsafe {
        let agent = to_wide("Domiso/0.99");
        let session = WinHttpOpen(agent.as_ptr(), 4 /* AUTOMATIC_PROXY */, std::ptr::null(), std::ptr::null(), 0);
        let session = if session.is_null() {
            WinHttpOpen(agent.as_ptr(), 0 /* DEFAULT_PROXY */, std::ptr::null(), std::ptr::null(), 0)
        } else {
            session
        };
        if session.is_null() {
            return Err("初始化网络会话失败".into());
        }
        let result = (|| -> Result<Vec<u8>, String> {
            WinHttpSetTimeouts(session, timeout_ms, timeout_ms, timeout_ms, timeout_ms);
            let host_w = to_wide(&host);
            let port = if secure { 443 } else { 80 };
            let connect = WinHttpConnect(session, host_w.as_ptr(), port, 0);
            if connect.is_null() {
                return Err("连接更新服务器失败".into());
            }
            let verb_w = to_wide("GET");
            let path_w = to_wide(&path);
            let flags = if secure { 0x0080_0000 } else { 0 };
            let request = WinHttpOpenRequest(
                connect,
                verb_w.as_ptr(),
                path_w.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                flags,
            );
            if request.is_null() {
                WinHttpCloseHandle(connect);
                return Err("创建下载请求失败".into());
            }
            let out = (|| -> Result<Vec<u8>, String> {
                if WinHttpSendRequest(request, std::ptr::null(), 0, std::ptr::null(), 0, 0, 0) == 0 {
                    return Err("发送下载请求失败".into());
                }
                if WinHttpReceiveResponse(request, std::ptr::null_mut()) == 0 {
                    return Err("接收服务器响应失败".into());
                }
                // HTTP status code
                let mut status: u32 = 0;
                let mut len = std::mem::size_of::<u32>() as u32;
                let ok = WinHttpQueryHeaders(
                    request,
                    19 | 0x2000_0000, // WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER
                    std::ptr::null(),
                    &mut status as *mut u32 as *mut c_void,
                    &mut len,
                    std::ptr::null_mut(),
                );
                if ok != 0 && status != 200 {
                    return Err(format!("服务器返回状态码 {status}"));
                }
                let mut body = Vec::new();
                loop {
                    let mut available: u32 = 0;
                    if WinHttpQueryDataAvailable(request, &mut available) == 0 {
                        return Err("读取下载数据失败".into());
                    }
                    if available == 0 {
                        break;
                    }
                    let mut buf = vec![0u8; available.min(64 * 1024) as usize];
                    let mut read: u32 = 0;
                    if WinHttpReadData(
                        request,
                        buf.as_mut_ptr() as *mut c_void,
                        buf.len() as u32,
                        &mut read,
                    ) == 0
                    {
                        return Err("读取响应内容失败".into());
                    }
                    if read == 0 {
                        break;
                    }
                    body.extend_from_slice(&buf[..read as usize]);
                }
                Ok(body)
            })();
            WinHttpCloseHandle(request);
            WinHttpCloseHandle(connect);
            out
        })();
        WinHttpCloseHandle(session);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_parsing() {
        assert_eq!(
            parse_http_url("https://github.com/a/b.txt"),
            Some((true, "github.com".into(), "/a/b.txt".into()))
        );
        assert_eq!(
            parse_http_url("http://example.com"),
            Some((false, "example.com".into(), "/".into()))
        );
        assert_eq!(parse_http_url("ftp://x"), None);
    }
}