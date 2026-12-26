use crate::app::dialogs::midi::MidiImportForm;
use crate::app::dialogs::{dms as dms_export, song as song_ui};
use crate::app::shell::tray::{TrayMsg, TrayRuntime};
use crate::app::state::{Dialog, UpdateStatus};
use crate::infra::windows::hotkeys::Hotkey;
use crate::services::update::UpdateEvent;
use eframe::egui;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;

pub(in crate::app) struct ShellState {
    pub(in crate::app) tray: Option<TrayRuntime>,
    pub(in crate::app) tray_evt_rx: Receiver<TrayMsg>,
    pub(in crate::app) hotkey_rx: Receiver<Hotkey>,
    pub(in crate::app) hotkey_stop: Arc<AtomicBool>,
    pub(in crate::app) update_status: UpdateStatus,
    pub(in crate::app) update_tx: Sender<UpdateEvent>,
    pub(in crate::app) update_rx: Receiver<UpdateEvent>,
    pub(in crate::app) was_focused: bool,
    /// Decoded `assets/icon.png` shown in the title bar / empty state.
    pub(in crate::app) icon_tex: Option<egui::TextureHandle>,
    /// True while the main window is hidden in the system tray.
    pub(in crate::app) hidden_to_tray: bool,
    /// Window "always on top" (置顶) toggle. Off by default.
    pub(in crate::app) always_on_top: bool,
    /// Set when the user really wants to quit (tray "退出" or no tray).
    pub(in crate::app) quitting: bool,
    pub(in crate::app) dialog: Option<Dialog>,
    pub(in crate::app) song_form: Option<song_ui::SongForm>,
    /// Experimental MIDI import modal state.
    pub(in crate::app) midi_form: MidiImportForm,
    pub(in crate::app) dms_export: Option<dms_export::DmsExport>,
}
