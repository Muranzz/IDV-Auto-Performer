use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    CreateRoundRectRgn, DeleteObject, GetMonitorInfoW, MonitorFromPoint, SetWindowRgn, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetWindowRect};

// 部分 Windows OpenGL 子窗口把透明像素显示为黑色。菜单采用实色背景，
// 让系统直接裁掉四角。无法创建区域时仍显示完整的实色矩形。
pub(crate) fn round_popup(title: &str, corner: f32, scale: f32) {
    let Some(handle) = super::find_own_window_by_title(title) else {
        return;
    };
    let hwnd = HWND(handle as *mut _);
    let mut bounds = RECT::default();
    // SAFETY: 使用当前进程刚创建的菜单窗口，区域坐标与窗口尺寸均为物理像素。
    unsafe {
        if GetWindowRect(hwnd, &mut bounds).is_err() {
            return;
        }
        let diameter = (2. * corner * scale).round() as i32;
        let region = CreateRoundRectRgn(
            0,
            0,
            bounds.right - bounds.left + 1,
            bounds.bottom - bounds.top + 1,
            diameter,
            diameter,
        );
        // SetWindowRgn 成功后区域由 Windows 管理。
        if !region.is_invalid() && SetWindowRgn(hwnd, region, true) == 0 {
            let _ = DeleteObject(region);
        }
    }
}

pub(crate) fn cursor_position() -> Option<(i32, i32)> {
    let mut pt = POINT::default();
    unsafe { GetCursorPos(&mut pt) }.ok()?;
    Some((pt.x, pt.y))
}

pub(crate) fn monitor_at(x: i32, y: i32) -> (Option<[i32; 4]>, Option<u32>) {
    let mut monitor = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let handle = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let (mut dx, mut dy) = (0, 0);
        let dpi = (GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_ok() && dx > 0)
            .then_some(dx);
        let work = GetMonitorInfoW(handle, &mut monitor).as_bool().then(|| {
            let r = monitor.rcWork;
            [r.left, r.top, r.right, r.bottom]
        });
        (work, dpi)
    }
}
