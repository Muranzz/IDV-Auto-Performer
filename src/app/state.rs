//! Application state structs and construction (`AssistantApp::new`).

use crate::app::build_sample_sheet;
use crate::app::design::{load_icon_texture, setup_fonts, setup_style};
use crate::app::dialogs::midi::MidiImportForm;
use crate::app::score::FollowViewState;
use crate::app::settings::{PreferencesState, SetupForm};
use crate::app::shell::tray::{
    build_tray, ensure_wake_thread, send_tray_msg, tray_icon_shows_window, TrayMsg, TRAY_EVENT_TX,
};
use crate::app::shell::ShellState;
use crate::infra::storage::ini::IniFile;
use crate::infra::windows as win;
use crate::infra::windows::hotkeys;
use crate::services::document::DocumentSession;
use crate::services::library::LibraryState;
use crate::services::playback::PlaybackSession;
use crate::services::update::UpdateSource;
use crate::services::{library, update};
use eframe::egui;
use std::sync::atomic::AtomicBool;
use std::sync::{mpsc, Arc};
use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::app) enum UpdateStatus {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available,
    Failed,
    Downloading,
    Ready,
}

impl UpdateStatus {
    pub fn can_check(self) -> bool {
        !matches!(self, Self::Checking | Self::Downloading | Self::Ready)
    }
}

/// What clicking the main window's close button should do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum CloseAction {
    /// Keep the process and playback alive in the notification area.
    HideToTray,
    /// Terminate the process (tray "退出" always does this).
    Exit,
}

/// Resolve the close-button behaviour from the saved preference. When no tray
/// icon could be created there is nowhere to hide, so fall back to exiting.
pub(in crate::app) fn close_action(has_tray: bool, close_to_tray: bool) -> CloseAction {
    if has_tray && close_to_tray {
        CloseAction::HideToTray
    } else {
        CloseAction::Exit
    }
}

/// Tray window item is a single toggle reflecting the live window state, so
/// "显示主窗口" is never offered while the main window is already visible.
pub(in crate::app) fn tray_window_item_label(hidden_to_tray: bool) -> &'static str {
    if hidden_to_tray {
        "显示主窗口"
    } else {
        "隐藏到托盘"
    }
}

#[derive(Clone)]
pub(in crate::app) enum DialogAction {
    DownloadUpdate { source: UpdateSource },
    RestartUpdater,
    RecycleSheet(library::DeleteTarget),
}

#[derive(Clone)]
pub(in crate::app) struct Dialog {
    pub(in crate::app) title: String,
    pub(in crate::app) text: String,
    pub(in crate::app) yes_no: bool,
    pub(in crate::app) action: Option<DialogAction>,
}

impl Dialog {
    pub(in crate::app) fn info(title: &str, text: &str) -> Self {
        Dialog {
            title: title.to_string(),
            text: text.to_string(),
            yes_no: false,
            action: None,
        }
    }
}

/// Top-level state of the single UI thread.
///
/// Everything here is owned by the egui thread; the background workers
/// (library scanner, update checker/downloader, tray thread, hotkey poller)
/// never touch these fields directly and instead report back through the
/// `*_rx` channels, which are drained once per frame in [`poll_channels`].
pub struct AssistantApp {
    pub(super) document: DocumentSession,
    pub(super) catalog: LibraryState,
    pub(super) playback: PlaybackSession,
    pub(super) follow: FollowViewState,
    pub(super) preferences: PreferencesState,
    pub(super) shell: ShellState,
}

impl AssistantApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = &cc.egui_ctx;
        let ini_path = win::current_exe().with_file_name("setting.ini");
        let ini_boot = IniFile::load(&ini_path);
        let setup_form = SetupForm::load(&ini_boot);
        let ui_theme = setup_form.ui_theme;
        let follow_text_mode =
            crate::domain::notation::FollowTextMode::from_index(setup_form.follow_text_mode);
        setup_fonts(ctx);
        setup_style(ctx, ui_theme);
        let settings = setup_form.config.clone();
        let instrument = settings.instrument as u8;
        let view = settings.view.clone();
        if view.topmost {
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                egui::WindowLevel::AlwaysOnTop,
            ));
        }
        let playback = PlaybackSession::new(instrument, &view);
        let (update_tx, update_rx) = mpsc::channel();
        let update_status = if settings.auto_update && settings.last_update != update::today_mmdd()
        {
            update::check_in_background(settings.mirror, update_tx.clone());
            UpdateStatus::Checking
        } else {
            UpdateStatus::Idle
        };

        let hotkey_stop = Arc::new(AtomicBool::new(false));
        let hotkey_rx = hotkeys::spawn(hotkey_stop.clone());

        let tray = build_tray();
        let sample = build_sample_sheet();

        // Route tray events through our own channel and wake eframe on every
        // event, instead of relying on the UI repaint loop (which stalls while
        // the window is hidden to the tray).
        let (tray_tx, tray_rx) = mpsc::channel::<TrayMsg>();
        if let Ok(mut guard) = TRAY_EVENT_TX.lock() {
            *guard = Some(tray_tx);
        }
        TrayIconEvent::set_event_handler(Some(|ev: TrayIconEvent| {
            if tray_icon_shows_window(&ev) {
                send_tray_msg(TrayMsg::ShowWindow);
            } else if let TrayIconEvent::Click {
                button: MouseButton::Right,
                button_state: MouseButtonState::Up,
                position,
                ..
            } = ev
            {
                send_tray_msg(TrayMsg::OpenMenu(egui::pos2(
                    position.x as f32,
                    position.y as f32,
                )));
            }
        }));
        ensure_wake_thread();

        let catalog = LibraryState::load(&ini_path, &view);
        let mut app = AssistantApp {
            document: DocumentSession::new(sample),
            catalog,
            playback,
            follow: FollowViewState {
                show_key_preview: setup_form.default_show_keys,
                score_follow_view: view.follow_on_start,
                follow_text_mode,
                key_click_flash: None,
                score_more_open: false,
                stack_chords: setup_form.stack_chords,
                follow_grid: None,
                previews: Default::default(),
                follow_last_row: None,
                follow_was_live: false,
            },
            preferences: PreferencesState {
                ini_path,
                settings,
                setup_open: false,
                setup_category: 0,
                setup_form,
                license_tab: None,
                ui_theme,
                setup_initial_ui_theme: ui_theme,
                setup_error: None,
            },
            shell: ShellState {
                tray,
                tray_evt_rx: tray_rx,
                hotkey_rx,
                hotkey_stop,
                update_status,
                update_tx,
                update_rx,
                was_focused: true,
                icon_tex: load_icon_texture(ctx),
                hidden_to_tray: false,
                always_on_top: view.topmost,
                quitting: false,
                dialog: None,
                song_form: None,
                midi_form: MidiImportForm::default(),
                dms_export: None,
            },
        };
        app.start_scan(ctx);
        app
    }
}
