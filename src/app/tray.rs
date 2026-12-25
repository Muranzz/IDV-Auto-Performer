//! System tray icon, menu events, single-instance wake and window icon helpers.

use super::*;

/// Tray menu / icon events forwarded to the UI thread. Custom handlers are
/// installed for tray-icon + muda so each event can also wake the eframe loop
/// immediately via `WM_PAINT`, even while the window is hidden in the tray.
pub(super) enum TrayMsg {
    Menu(String),
    ShowWindow,
}

pub(super) static TRAY_EVENT_TX: Mutex<Option<Sender<TrayMsg>>> = Mutex::new(None);
pub(super) static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);
pub(super) static HIDDEN_TO_TRAY: AtomicBool = AtomicBool::new(false);
pub(super) static WAKE_THREAD: Once = Once::new();

pub(super) fn wake_ui_paint() {
    let hwnd = MAIN_HWND.load(Ordering::SeqCst);
    if hwnd != 0 {
        win::post_paint_wake(hwnd);
    }
}

pub(super) fn send_tray_msg(msg: TrayMsg) {
    if let Ok(guard) = TRAY_EVENT_TX.lock() {
        if let Some(tx) = guard.as_ref() {
            let _ = tx.send(msg);
        }
    }
    // Wake the UI immediately: `update()` is the only place where tray events
    // are consumed, and while hidden Windows gives a window no WM_PAINT at all.
    wake_ui_paint();
}

pub(super) fn tray_icon_shows_window(ev: &TrayIconEvent) -> bool {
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
        unsafe {
            let _ = win::ShowWindow(hwnd, 5 /* SW_SHOW */);
            let _ = win::SetForegroundWindow(hwnd);
        }
    }
}

/// While the main window is hidden, a low-rate `WM_PAINT` wake keeps tray
/// status / playback state fresh without making eframe spin at 100% CPU
/// (which happens when it requests repaints for a hidden window).
pub(super) fn ensure_wake_thread() {
    WAKE_THREAD.call_once(|| {
        std::thread::spawn(|| loop {
            std::thread::sleep(Duration::from_millis(200));
            if HIDDEN_TO_TRAY.load(Ordering::Relaxed) {
                wake_ui_paint();
            }
        });
    });
}

/// Live tray icon plus the menu item handles updated on state changes.
pub(super) struct TrayRuntime {
    pub(super) icon: TrayIcon,
    pub(super) status_item: MenuItem,
    /// Single dynamic item: "显示主窗口" while hidden, "隐藏到托盘" while shown.
    pub(super) window_item: MenuItem,
    pub(super) play_item: MenuItem,
    pub(super) pause_item: MenuItem,
    pub(super) stop_item: MenuItem,
    pub(super) listen_item: MenuItem,
    pub(super) last_sig: String,
    pub(super) last_tooltip: String,
}

/// Tray icon rendered from the new 512px artwork (`assets/icon.png`) at
/// 32×32 with Lanczos resampling, so the notification area shows the crisp new
/// app icon instead of a scaled-down ICO frame.
pub(super) fn load_tray_rgba() -> Option<(Vec<u8>, u32, u32)> {
    let img = image::load_from_memory(include_bytes!("../../assets/icon.png"))
        .ok()?
        .to_rgba8();
    let resized = image::imageops::resize(&img, 32, 32, image::imageops::FilterType::Lanczos3);
    let (w, h) = resized.dimensions();
    Some((resized.into_raw(), w, h))
}

pub(super) fn build_tray() -> Option<TrayRuntime> {
    let (rgba, w, h) = load_tray_rgba()?;
    let icon = tray_icon::Icon::from_rgba(rgba, w, h).ok()?;

    let version_item = MenuItem::with_id(
        "version",
        format!("{} v{}", meta::NAME_ZH, meta::VERSION),
        false,
        None,
    );
    let status_item = MenuItem::with_id("status", "状态：待机", false, None);
    let window_item = MenuItem::with_id("toggle_window", "隐藏到托盘", true, None);
    let setup_item = MenuItem::with_id("setup", "设置…", true, None);
    let play_item = MenuItem::with_id("play", "开始自动演奏（F9）", true, None);
    let pause_item = MenuItem::with_id("pause", "暂停演奏（F10）", false, None);
    let stop_item = MenuItem::with_id("stop", "停止自动演奏（F8）", false, None);
    let listen_item = MenuItem::with_id("listen", "试听当前乐谱", true, None);
    let folder_item = MenuItem::with_id("folder", "打开乐谱文件夹", true, None);
    let github_item = MenuItem::with_id("github", "GitHub 主页", true, None);
    let history_item = MenuItem::with_id("history", "更新历史", true, None);
    let exit_item = MenuItem::with_id("exit", format!("退出{}", meta::NAME_ZH), true, None);

    let menu = Menu::new();
    let _ = menu.append(&version_item);
    let _ = menu.append(&status_item);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&window_item);
    let _ = menu.append(&setup_item);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&play_item);
    let _ = menu.append(&pause_item);
    let _ = menu.append(&stop_item);
    let _ = menu.append(&listen_item);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&folder_item);
    let _ = menu.append(&github_item);
    let _ = menu.append(&history_item);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&exit_item);

    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip(format!("{} v{} · 待机", meta::NAME_ZH, meta::VERSION))
        .with_icon(icon)
        .with_menu_on_left_click(false)
        .build()
        .ok()?;
    Some(TrayRuntime {
        icon: tray,
        status_item,
        window_item,
        play_item,
        pause_item,
        stop_item,
        listen_item,
        last_sig: String::new(),
        last_tooltip: String::new(),
    })
}

pub(super) fn open_history() {
    open_bundled_text("changes.md", include_str!("../../assets/changes.md"));
}

pub(super) fn open_bundled_text(name: &str, content: &str) {
    let dir = std::env::temp_dir().join("idv_assistant");
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join(name);
    if std::fs::write(&file, content).is_ok() {
        let _ = std::process::Command::new("notepad.exe").arg(&file).spawn();
    }
}
