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
    pub fn CreateMutexW(attr: *mut c_void, initial_owner: BOOL, name: LPCWSTR) -> HANDLE;
    pub fn CreateEventW(
        attr: *mut c_void,
        manual_reset: BOOL,
        initial_state: BOOL,
        name: LPCWSTR,
    ) -> HANDLE;
    pub fn SetEvent(handle: HANDLE) -> BOOL;
    pub fn GetLastError() -> DWORD;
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
    pub fn GetWindowTextW(hwnd: HWND, text: LPWSTR, max_count: i32) -> i32;
    pub fn GetWindowRect(hwnd: HWND, rect: *mut Rect) -> BOOL;
    pub fn ShowWindow(hwnd: HWND, show_cmd: i32) -> BOOL;
    pub fn IsIconic(hwnd: HWND) -> BOOL;
    pub fn PostMessageW(hwnd: HWND, msg: UINT, wparam: usize, lparam: isize) -> BOOL;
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
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("IDV-Auto-Performer.exe"))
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
    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: isize) -> BOOL {
        let found = &mut *(lparam as *mut Option<HWND>);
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
        if text != crate::meta::NAME_ZH {
            return 1;
        }
        *found = Some(hwnd);
        0
    }
    let mut found: Option<HWND> = None;
    unsafe {
        EnumWindows(Some(enum_proc), &mut found as *mut _ as isize);
    }
    found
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

const ERROR_ALREADY_EXISTS: DWORD = 183;

/// Keeps the single-instance mutex + activation event alive for the lifetime
/// of the process. Dropping it releases both handles.
pub struct SingleInstanceGuard {
    mutex: HANDLE,
    activate_event: HANDLE,
}

impl SingleInstanceGuard {
    /// Raw handle of the auto-reset activation event (0 if unavailable).
    pub fn activation_handle(&self) -> isize {
        self.activate_event as isize
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        unsafe {
            if !self.activate_event.is_null() {
                CloseHandle(self.activate_event);
            }
            if !self.mutex.is_null() {
                CloseHandle(self.mutex);
            }
        }
    }
}

/// Kernel object names for the single-instance mutex and activation event.
/// Default (no `IDV_INSTANCE_SCOPE`) returns the exact historical names.
/// Setting `IDV_INSTANCE_SCOPE` to an ASCII token isolates an automated QA run
/// in its own namespace so it never surfaces or disturbs an already running
/// user/test instance. Normal launches never set this variable.
fn instance_object_names_for(scope: Option<&str>) -> (String, String) {
    let cleaned: String = scope
        .unwrap_or("")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(32)
        .collect();
    if cleaned.is_empty() {
        (
            "Local\\IDV_Auto_Performer_SingleInstance".to_string(),
            "Local\\IDV_Auto_Performer_Activate".to_string(),
        )
    } else {
        (
            format!("Local\\IDV_Auto_Performer_SingleInstance_{cleaned}"),
            format!("Local\\IDV_Auto_Performer_Activate_{cleaned}"),
        )
    }
}

/// Only one instance may run per Windows session. The first instance gets
/// `Some(guard)`; any later launch asks the running instance to surface its
/// main window (even if it is hidden in the tray) and gets `None`, so no
/// second main window or tray icon can ever appear.
pub fn acquire_single_instance() -> Option<SingleInstanceGuard> {
    let scope = std::env::var("IDV_INSTANCE_SCOPE").ok();
    let (mutex_name, event_name) = instance_object_names_for(scope.as_deref());
    let mutex_name = to_wide(&mutex_name);
    let event_name = to_wide(&event_name);
    unsafe {
        let mutex = CreateMutexW(std::ptr::null_mut(), 0, mutex_name.as_ptr());
        let already_running = !mutex.is_null() && GetLastError() == ERROR_ALREADY_EXISTS;
        if already_running {
            CloseHandle(mutex);
            let ev = CreateEventW(std::ptr::null_mut(), 0, 0, event_name.as_ptr());
            if !ev.is_null() {
                SetEvent(ev);
                CloseHandle(ev);
            } else if let Some(hwnd) = find_window_by_title(crate::meta::NAME_ZH) {
                // Different integrity level / unexpected ACL: surface directly.
                let _ = ShowWindow(hwnd, 5); // SW_SHOW
                let _ = SetForegroundWindow(hwnd);
            }
            return None;
        }
        if mutex.is_null() {
            // Could not create the guard for an unexpected reason; never block
            // startup because of it.
            return Some(SingleInstanceGuard {
                mutex: std::ptr::null_mut(),
                activate_event: std::ptr::null_mut(),
            });
        }
        let ev = CreateEventW(std::ptr::null_mut(), 0, 0, event_name.as_ptr());
        Some(SingleInstanceGuard {
            mutex,
            activate_event: ev,
        })
    }
}

/// Block until a later launch signals the activation event. Returns false if
/// the handle is unusable or waiting failed.
pub fn wait_for_activation_request(event: isize) -> bool {
    if event == 0 {
        return false;
    }
    let r = unsafe { WaitForSingleObject(event as HANDLE, u32::MAX) };
    r == 0
}

/// Post a synthetic `WM_PAINT` to the main window. Winit turns `WM_PAINT`
/// into `RedrawRequested`, which makes eframe run `App::update` even when the
/// window is hidden (Windows never delivers `WM_PAINT` to hidden windows on
/// its own, so ordinary repaint requests stall while hidden in the tray).
pub fn post_paint_wake(hwnd: HWND) {
    if hwnd != 0 {
        unsafe {
            PostMessageW(hwnd, 0x000F /* WM_PAINT */, 0, 0);
        }
    }
}

/// Send a key press/release through `SendInput` with both virtual key and
/// scan code (matches AHK's Event send mode closely enough for game input).
pub fn send_key_vk(vk: u8, down: bool) {
    unsafe {
        let scan = MapVirtualKeyW(vk as u32, 0) as u16;
        let flags = if down { 0 } else { 0x0002 }; // KEYEVENTF_KEYUP
        let mut inputs = [Input {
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
    } else {
        (false, url.strip_prefix("http://")?)
    };
    let (host, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    Some((secure, host.to_string(), path.to_string()))
}

/// Resolve an HTTP `Location` header against the request URL that produced it.
fn resolve_redirect_url(current: &str, location: &str) -> Option<String> {
    let location = location.trim();
    if location.is_empty() {
        return None;
    }
    if location.starts_with("http://") || location.starts_with("https://") {
        return Some(location.to_string());
    }
    let scheme = if current.starts_with("https://") {
        "https"
    } else {
        "http"
    };
    if let Some(rest) = location.strip_prefix("//") {
        return Some(format!("{scheme}://{rest}"));
    }
    let rest = current
        .strip_prefix("https://")
        .or_else(|| current.strip_prefix("http://"))?;
    let host = rest.split('/').next().unwrap_or("");
    if host.is_empty() {
        return None;
    }
    if location.starts_with('/') {
        return Some(format!("{scheme}://{host}{location}"));
    }
    let path = &rest[host.len()..];
    let dir = match path.rfind('/') {
        Some(i) => &path[..=i],
        None => "/",
    };
    Some(format!("{scheme}://{host}{dir}{location}"))
}

/// Query a single response header (e.g. `Location`) as text.
unsafe fn query_response_header(request: HANDLE, name: &str) -> Option<String> {
    const WINHTTP_QUERY_CUSTOM: DWORD = 0xFFFF;
    let name_w = to_wide(name);
    let mut buf = [0u16; 1024];
    let mut len = (buf.len() * std::mem::size_of::<u16>()) as DWORD;
    let ok = WinHttpQueryHeaders(
        request,
        WINHTTP_QUERY_CUSTOM,
        name_w.as_ptr(),
        buf.as_mut_ptr() as *mut c_void,
        &mut len,
        std::ptr::null_mut(),
    );
    if ok == 0 {
        return None;
    }
    let units = (len as usize / std::mem::size_of::<u16>()).min(buf.len());
    let text = String::from_utf16_lossy(&buf[..units]);
    Some(text.trim_matches('\0').trim().to_string())
}

/// Perform one HTTP(S) GET hop. Returns `(status, location, body)`; the body
/// is only read for `200 OK` responses.
unsafe fn http_get_once(
    url: &str,
    timeout_ms: i32,
) -> Result<(u32, Option<String>, Vec<u8>), String> {
    const WINHTTP_QUERY_STATUS_CODE: DWORD = 19;
    const WINHTTP_QUERY_FLAG_NUMBER: DWORD = 0x2000_0000;

    let (secure, host, path) = parse_http_url(url).ok_or_else(|| format!("网址格式无效：{url}"))?;
    let agent = to_wide("IdentityVAssistant/1.1");
    let session = WinHttpOpen(
        agent.as_ptr(),
        4, /* WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY */
        std::ptr::null(),
        std::ptr::null(),
        0,
    );
    let session = if session.is_null() {
        WinHttpOpen(
            agent.as_ptr(),
            0, /* WINHTTP_ACCESS_TYPE_DEFAULT_PROXY */
            std::ptr::null(),
            std::ptr::null(),
            0,
        )
    } else {
        session
    };
    if session.is_null() {
        return Err("初始化网络会话失败".into());
    }
    let result = (|| -> Result<(u32, Option<String>, Vec<u8>), String> {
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
        let out = (|| -> Result<(u32, Option<String>, Vec<u8>), String> {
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
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                std::ptr::null(),
                &mut status as *mut u32 as *mut c_void,
                &mut len,
                std::ptr::null_mut(),
            );
            if ok == 0 {
                status = 200;
            }
            if status != 200 {
                let location = query_response_header(request, "Location");
                return Ok((status, location, Vec::new()));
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
            Ok((status, None, body))
        })();
        WinHttpCloseHandle(request);
        WinHttpCloseHandle(connect);
        out
    })();
    WinHttpCloseHandle(session);
    result
}

/// Blocking HTTP(S) GET implemented with WinHTTP. Returns the body bytes;
/// redirects (301/302/303/307/308) are followed up to 5 times and non-200
/// responses are reported as errors.
pub fn http_get(url: &str, timeout_ms: i32) -> Result<Vec<u8>, String> {
    let mut current = url.to_string();
    for _hop in 0..6 {
        let (status, location, body) = unsafe { http_get_once(&current, timeout_ms) }?;
        if status == 200 {
            return Ok(body);
        }
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            if let Some(next) = location
                .as_deref()
                .and_then(|loc| resolve_redirect_url(&current, loc))
            {
                current = next;
                continue;
            }
            return Err(format!("重定向缺少有效地址（状态码 {status}）"));
        }
        return Err(format!("服务器返回状态码 {status}"));
    }
    Err("重定向次数过多".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instance_scope_defaults_to_legacy_names_and_isolates_explicit_qa_scope() {
        let (m_default, e_default) = instance_object_names_for(None);
        assert_eq!(m_default, "Local\\IDV_Auto_Performer_SingleInstance");
        assert_eq!(e_default, "Local\\IDV_Auto_Performer_Activate");
        assert_eq!(
            instance_object_names_for(Some("  ")),
            instance_object_names_for(None)
        );

        let (m_qa, e_qa) = instance_object_names_for(Some("dms-qa1"));
        assert_eq!(m_qa, "Local\\IDV_Auto_Performer_SingleInstance_dms-qa1");
        assert_eq!(e_qa, "Local\\IDV_Auto_Performer_Activate_dms-qa1");
        let (m_bad, _) = instance_object_names_for(Some("bad\\name!*"));
        assert_eq!(m_bad, "Local\\IDV_Auto_Performer_SingleInstance_badname");
    }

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

    #[test]
    fn redirect_location_resolution() {
        // Absolute URL is kept as-is.
        assert_eq!(
            resolve_redirect_url(
                "https://github.com/o/r/releases/download/v1/a.zip",
                "https://objects.githubusercontent.com/x/y?sig=1"
            ),
            Some("https://objects.githubusercontent.com/x/y?sig=1".into())
        );
        // Scheme-relative and root-relative paths reuse the original scheme/host.
        assert_eq!(
            resolve_redirect_url("https://github.com/a/b", "//cdn.example.com/c"),
            Some("https://cdn.example.com/c".into())
        );
        assert_eq!(
            resolve_redirect_url("https://github.com/a/b", "/new/path"),
            Some("https://github.com/new/path".into())
        );
        // Relative path resolves against the current directory.
        assert_eq!(
            resolve_redirect_url("https://example.com/a/b/c.zip", "d.zip"),
            Some("https://example.com/a/b/d.zip".into())
        );
        assert_eq!(resolve_redirect_url("https://example.com/a", ""), None);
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
