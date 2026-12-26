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

pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn from_wide_buf(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

mod device;
mod folders;
mod instance;
mod keyboard;
mod process;
mod time;
mod window;
pub(crate) use device::*;
pub(crate) use folders::*;
pub(crate) use instance::*;
pub(crate) use keyboard::*;
pub(crate) use process::*;
pub(crate) use time::*;
pub(crate) use window::*;
pub(crate) mod hotkeys;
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
}

pub(crate) mod picker;
