//! System tray icon, menu events, single-instance wake and window icon helpers.

use crate::app::shell::tray::menu::{TrayAction, TrayPopup};
use crate::infra::windows as win;
use crate::meta;
use egui::Pos2;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Mutex, Once};
use std::time::Duration;
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

pub(in crate::app) mod menu;
mod sync;

/// 托盘操作发往主窗口，在窗口隐藏时也会主动唤醒界面。
pub(in crate::app) enum TrayMsg {
    OpenMenu(Pos2),
    Menu(TrayAction),
    FolderError(String),
    ShowWindow,
}

pub(in crate::app) static TRAY_EVENT_TX: Mutex<Option<Sender<TrayMsg>>> = Mutex::new(None);
pub(in crate::app) static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);
pub(in crate::app) static HIDDEN_TO_TRAY: AtomicBool = AtomicBool::new(false);
pub(in crate::app) static WAKE_THREAD: Once = Once::new();

pub(in crate::app) fn wake_ui_paint() {
    let hwnd = MAIN_HWND.load(Ordering::SeqCst);
    if hwnd != 0 {
        win::post_paint_wake(hwnd);
    }
}

pub(in crate::app) fn send_tray_msg(msg: TrayMsg) {
    if let Ok(guard) = TRAY_EVENT_TX.lock() {
        if let Some(tx) = guard.as_ref() {
            let _ = tx.send(msg);
        }
    }
    // Wake the UI immediately: `update()` is the only place where tray events
    // are consumed, and while hidden Windows gives a window no WM_PAINT at all.
    wake_ui_paint();
}

pub(in crate::app) fn tray_icon_shows_window(ev: &TrayIconEvent) -> bool {
    matches!(
        ev,
        TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } | TrayIconEvent::DoubleClick {
            button: MouseButton::Left,
            ..
        }
    )
}

/// Surface the main window of the already-running instance. Called on a
/// background thread when the user launches the exe a second time: the new
/// process exits and this instance restores/focuses its single window (even
/// while hidden in the tray) instead of opening a second main window.
pub fn request_show_window() {
    // The tray channel is installed during UI start-up; give it a moment.
    for _ in 0..100 {
        let ready = TRAY_EVENT_TX
            .lock()
            .map(|guard| guard.is_some())
            .unwrap_or(false);
        if ready {
            send_tray_msg(TrayMsg::ShowWindow);
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    // UI never initialised: fall back to showing our own window directly.
    if let Some(hwnd) = win::find_window_by_title(meta::NAME_ZH) {
        win::show(hwnd);
        win::focus(hwnd);
    }
}

/// While the main window is hidden, a low-rate `WM_PAINT` wake keeps tray
/// status / playback state fresh without making eframe spin at 100% CPU
/// (which happens when it requests repaints for a hidden window).
pub(in crate::app) fn ensure_wake_thread() {
    WAKE_THREAD.call_once(|| {
        std::thread::spawn(|| loop {
            std::thread::sleep(Duration::from_millis(200));
            if HIDDEN_TO_TRAY.load(Ordering::Relaxed) {
                wake_ui_paint();
            }
        });
    });
}

pub(in crate::app) struct TrayRuntime {
    pub(in crate::app) icon: TrayIcon,
    pub(in crate::app) popup: Option<TrayPopup>,
    pub(in crate::app) last_tooltip: String,
}

/// Tray icon rendered from the new 512px artwork (`assets/icon.png`) at
/// 32×32 with Lanczos resampling, so the notification area shows the crisp new
/// app icon instead of a scaled-down ICO frame.
pub(in crate::app) fn load_tray_rgba() -> Option<(Vec<u8>, u32, u32)> {
    let img = image::load_from_memory(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/assets/icon.png"
    )))
    .ok()?
    .to_rgba8();
    let resized = image::imageops::resize(&img, 32, 32, image::imageops::FilterType::Lanczos3);
    let (w, h) = resized.dimensions();
    Some((resized.into_raw(), w, h))
}

pub(in crate::app) fn build_tray() -> Option<TrayRuntime> {
    let (rgba, w, h) = load_tray_rgba()?;
    let icon = tray_icon::Icon::from_rgba(rgba, w, h).ok()?;

    let tray = TrayIconBuilder::new()
        .with_tooltip(format!("{} v{} · 待机", meta::NAME_ZH, meta::VERSION))
        .with_icon(icon)
        .with_menu_on_left_click(false)
        .build()
        .ok()?;
    Some(TrayRuntime {
        icon: tray,
        popup: None,
        last_tooltip: String::new(),
    })
}

pub(in crate::app) fn open_history() {
    win::open_bundled_text(
        "changes.md",
        include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/changes.md")),
    );
}
