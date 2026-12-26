use super::*;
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
pub(super) fn instance_object_names_for(scope: Option<&str>) -> (String, String) {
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

const ERROR_ALREADY_EXISTS: DWORD = 183;
