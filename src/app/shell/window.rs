use crate::app::shell::tray::{HIDDEN_TO_TRAY, MAIN_HWND};
use crate::app::state::{AssistantApp, Dialog};
use crate::infra::{logging, windows as win};
use eframe::egui;
use std::sync::atomic::Ordering;

impl AssistantApp {
    pub(in crate::app) fn show_msg(&mut self, title: &str, text: &str) {
        self.shell.dialog = Some(Dialog::info(title, text));
    }

    /// Restore and focus the main window (tray click / menu "显示主窗口").
    /// When the window is already visible this only brings it to the front —
    /// it never re-shows/re-creates the window, so a tray click can't produce
    /// a second main window.
    pub(in crate::app) fn show_window(&mut self, ctx: &egui::Context) {
        let was_hidden = self.shell.hidden_to_tray;
        self.shell.hidden_to_tray = false;
        HIDDEN_TO_TRAY.store(false, Ordering::SeqCst);
        let hwnd = MAIN_HWND.load(Ordering::SeqCst);
        let visible = win::visible(hwnd);
        let minimized = win::minimized(hwnd);
        if was_hidden || !visible {
            // Hidden in the tray (or HWND not known yet): restore visibility.
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            // Also restore directly through Win32 in case the window was
            // hidden with SW_HIDE and winit ignores a redundant Visible(true).
            win::show(hwnd);
        } else if minimized {
            // Minimized to the taskbar: restore in place, never re-show.
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            win::restore(hwnd);
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        win::focus(hwnd);
        ctx.request_repaint();
    }

    /// Hide the main window while keeping the process, playback and tray icon
    /// alive. Playback continues while hidden; only tray "退出" (or closing
    /// when the close preference is "直接退出", or no tray could be created)
    /// ends the process.
    pub(in crate::app) fn hide_to_tray(&mut self, ctx: &egui::Context) {
        if self.shell.tray.is_none() || self.shell.hidden_to_tray {
            return;
        }
        self.shell.hidden_to_tray = true;
        HIDDEN_TO_TRAY.store(true, Ordering::SeqCst);
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        // Hide immediately as well so the actual win32 visibility always
        // matches `hidden_to_tray` (the tray menu label depends on it).
        let hwnd = MAIN_HWND.load(Ordering::SeqCst);
        win::hide(hwnd);
        logging::write(
            "主窗口已隐藏到系统托盘（左键托盘图标可重新显示，右键菜单「退出程序」可完全退出）",
            0,
        );
    }
}
