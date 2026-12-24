//! egui front-end: main window, setup modal, message dialogs, tray & hotkeys.
//!
//! The layout keeps the original 500x782 frameless always-on-top window, but
//! the visuals are a clean card-based design (soft gradient background, rounded
//! cards, filled / outlined buttons with vector icons) and all labels, buttons,
//! options, messages and dialogs are in Simplified Chinese.

use std::collections::HashMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex, Once};
use std::time::Duration;

use eframe::egui;
use egui::{Align2, Color32, FontFamily, FontId, Pos2, Rect, Rounding, Sense, Stroke};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::encrypt;
use crate::hotkeys::{self, Hotkey};
use crate::library::{self, CachedMeta, LibraryView, SeedSheet, SheetMeta};
use crate::logging;
use crate::meta;
use crate::midi::NotePlayer;
use crate::player::{self, IdvPlayer, StartError};
use crate::settings::{IniFile, Settings};
use crate::sheet::{midi_data, parse_sheet, ParsedSheet};
use crate::update::{self, UpdateEvent, UpdateSource};
use crate::win;

const WIN_W: f32 = 1040.0;
const WIN_H: f32 = 660.0;
const MIN_WIN_W: f32 = 900.0;
const MIN_WIN_H: f32 = 640.0;
const TOPBAR_H: f32 = 52.0;
const STATUSBAR_H: f32 = 28.0;
const SIDEBAR_W: f32 = 272.0;
const OVERVIEW_H: f32 = 128.0;
const LIST_ROW_H: f32 = 50.0;
/// Corner radius of the main window body.
const WIN_RADIUS: f32 = 14.0;
/// Transparent margin around the window body reserved for the soft shadow.
/// Sized to contain `WIN_SHADOW_BLUR / 2 + WIN_SHADOW_OFFSET_Y`.
const WIN_SHADOW_PAD: f32 = 12.0;
const WIN_SHADOW_BLUR: f32 = 16.0;
const WIN_SHADOW_OFFSET_Y: f32 = 4.0;

/// Bundled Public Domain sheets. On first run they are released into the
/// `乐谱` folder so every sheet (including these) has a single source of
/// truth: the folder on disk.
pub const BUILTIN_SHEETS: [(&str, &str, &str); 4] = [
    (
        "致爱丽丝（主题节选）",
        "致爱丽丝（主题节选）.txt",
        include_str!("../assets/builtin_sheets/fur_elise_theme.txt"),
    ),
    (
        "G大调小步舞曲",
        "G大调小步舞曲.txt",
        include_str!("../assets/builtin_sheets/minuet_g.txt"),
    ),
    (
        "欢乐颂",
        "欢乐颂.txt",
        include_str!("../assets/builtin_sheets/ode_to_joy.txt"),
    ),
    (
        "C大调前奏曲（BWV 846）",
        "C大调前奏曲（BWV 846）.txt",
        include_str!("../assets/builtin_sheets/prelude_c.txt"),
    ),
];

// ---- palette ---------------------------------------------------------------
const BG: Color32 = Color32::from_rgb(0xF2, 0xF4, 0xF8);
const BG_TOP: Color32 = Color32::from_rgb(0xFA, 0xF5, 0xF7);
const BG_BOTTOM: Color32 = Color32::from_rgb(0xEB, 0xF0, 0xF6);
const CARD: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
const BORDER: Color32 = Color32::from_rgb(0xE1, 0xE5, 0xEB);
const TEXT_DARK: Color32 = Color32::from_rgb(0x1F, 0x29, 0x37);
const TEXT_BODY: Color32 = Color32::from_rgb(0x37, 0x41, 0x51);
const TEXT_MUTED: Color32 = Color32::from_rgb(0x8A, 0x94, 0xA3);
const ACCENT: Color32 = Color32::from_rgb(0xE2, 0x5C, 0x7E);
const ACCENT_DEEP: Color32 = Color32::from_rgb(0xC2, 0x44, 0x66);
const ACCENT_HOVER: Color32 = Color32::from_rgb(0xEC, 0x74, 0x94);
const TEAL: Color32 = Color32::from_rgb(0x2B, 0xA6, 0xA0);
const TEAL_DEEP: Color32 = Color32::from_rgb(0x1F, 0x86, 0x81);
const GREEN_DEEP: Color32 = Color32::from_rgb(0x25, 0x85, 0x5C);

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SheetMode {
    Normal,
    Cipher,
}

/// Editable copy of the persisted settings shown inside the setup modal.
/// Nothing is written back to `Settings` / `setting.ini` until the user saves.
#[derive(Clone)]
struct SetupForm {
    log_level: i32,
    auto_update: bool,
    global_mode: bool,
    non_admin: bool,
    startup_music: bool,
    close_to_tray: bool,
}

/// What clicking the main window's close button should do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CloseAction {
    /// Keep the process and playback alive in the notification area.
    HideToTray,
    /// Terminate the process (tray "退出" always does this).
    Exit,
}

/// Resolve the close-button behaviour from the saved preference. When no tray
/// icon could be created there is nowhere to hide, so fall back to exiting.
fn close_action(has_tray: bool, close_to_tray: bool) -> CloseAction {
    if has_tray && close_to_tray {
        CloseAction::HideToTray
    } else {
        CloseAction::Exit
    }
}

/// Tray window item is a single toggle reflecting the live window state, so
/// "显示主窗口" is never offered while the main window is already visible.
fn tray_window_item_label(hidden_to_tray: bool) -> &'static str {
    if hidden_to_tray {
        "显示主窗口"
    } else {
        "隐藏到托盘"
    }
}

#[derive(Clone)]
enum DialogAction {
    DownloadUpdate { source: UpdateSource },
    RestartUpdater,
}

#[derive(Clone)]
struct Dialog {
    title: String,
    text: String,
    yes_no: bool,
    action: Option<DialogAction>,
}

impl Dialog {
    fn info(title: &str, text: &str) -> Self {
        Dialog {
            title: title.to_string(),
            text: text.to_string(),
            yes_no: false,
            action: None,
        }
    }
}

// ---- button styling --------------------------------------------------------

#[derive(Clone, Copy)]
#[allow(dead_code)]
enum Icon {
    Play,
    Stop,
    Sound,
    Exit,
    Folder,
    Lock,
    Gear,
    Pin,
}

#[derive(Clone, Copy)]
struct BtnStyle {
    bg: Color32,
    bg_hover: Color32,
    bg_press: Color32,
    fg: Color32,
    border: Option<Color32>,
    border_hover: Option<Color32>,
}

fn filled(bg: Color32, hover: Color32, press: Color32, fg: Color32) -> BtnStyle {
    BtnStyle {
        bg,
        bg_hover: hover,
        bg_press: press,
        fg,
        border: None,
        border_hover: None,
    }
}

fn outlined(
    bg: Color32,
    hover: Color32,
    press: Color32,
    fg: Color32,
    border: Color32,
    border_hover: Color32,
) -> BtnStyle {
    BtnStyle {
        bg,
        bg_hover: hover,
        bg_press: press,
        fg,
        border: Some(border),
        border_hover: Some(border_hover),
    }
}

fn primary_style() -> BtnStyle {
    filled(ACCENT, ACCENT_HOVER, ACCENT_DEEP, Color32::WHITE)
}

fn secondary_style() -> BtnStyle {
    outlined(
        Color32::WHITE,
        rgb(0xF4, 0xF6, 0xFA),
        rgb(0xE8, 0xEC, 0xF2),
        TEXT_BODY,
        rgb(0xD5, 0xDB, 0xE4),
        rgb(0xB9, 0xC2, 0xCE),
    )
}

/// Quiet grey button used for toolbar / footer actions.
fn soft_style() -> BtnStyle {
    outlined(
        rgb(0xF3, 0xF5, 0xF8),
        rgb(0xEA, 0xEE, 0xF3),
        rgb(0xE1, 0xE6, 0xED),
        TEXT_BODY,
        rgb(0xE2, 0xE6, 0xEC),
        rgb(0xD2, 0xD8, 0xE1),
    )
}

fn accent_outline_style() -> BtnStyle {
    outlined(
        rgb(0xFD, 0xF0, 0xF3),
        rgb(0xFB, 0xE3, 0xE9),
        rgb(0xF8, 0xD4, 0xDE),
        ACCENT_DEEP,
        rgb(0xF6, 0xCD, 0xD9),
        rgb(0xF0, 0xB2, 0xC5),
    )
}

fn teal_outline_style() -> BtnStyle {
    outlined(
        Color32::WHITE,
        rgb(0xEA, 0xF7, 0xF6),
        rgb(0xD8, 0xF0, 0xEE),
        TEAL_DEEP,
        rgb(0xBE, 0xE6, 0xE3),
        rgb(0x8F, 0xD8, 0xD3),
    )
}

fn green_outline_style() -> BtnStyle {
    outlined(
        rgb(0xF0, 0xFA, 0xF5),
        rgb(0xE3, 0xF6, 0xED),
        rgb(0xD3, 0xEF, 0xE2),
        GREEN_DEEP,
        rgb(0xBF, 0xE4, 0xD3),
        rgb(0x9A, 0xD8, 0xBE),
    )
}

/// Lay out `text` on one line, trimming with an ellipsis when wider than
/// `max_w`. Used for dense list rows / cards so long titles never overflow.
fn truncate_galley(
    p: &egui::Painter,
    text: &str,
    font: FontId,
    color: Color32,
    max_w: f32,
) -> std::sync::Arc<egui::Galley> {
    let g = p.layout_no_wrap(text.to_string(), font.clone(), color);
    if g.size().x <= max_w {
        return g;
    }
    let chars: Vec<char> = text.chars().collect();
    let mut lo = 0usize;
    let mut hi = chars.len();
    while lo < hi {
        let mid = lo + (hi - lo).div_ceil(2);
        let mut s: String = chars[..mid].iter().collect();
        s.push('…');
        let w = p.layout_no_wrap(s, font.clone(), color).size().x;
        if w <= max_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let mut s: String = chars[..lo].iter().collect();
    s.push('…');
    p.layout_no_wrap(s, font, color)
}

/// Tray menu / icon events forwarded to the UI thread. Custom handlers are
/// installed for tray-icon + muda so each event can also wake the eframe loop
/// immediately via `WM_PAINT`, even while the window is hidden in the tray.
enum TrayMsg {
    Menu(String),
    ShowWindow,
}

static TRAY_EVENT_TX: Mutex<Option<Sender<TrayMsg>>> = Mutex::new(None);
static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);
static HIDDEN_TO_TRAY: AtomicBool = AtomicBool::new(false);
static WAKE_THREAD: Once = Once::new();

fn wake_ui_paint() {
    let hwnd = MAIN_HWND.load(Ordering::SeqCst);
    if hwnd != 0 {
        win::post_paint_wake(hwnd);
    }
}

fn send_tray_msg(msg: TrayMsg) {
    if let Ok(guard) = TRAY_EVENT_TX.lock() {
        if let Some(tx) = guard.as_ref() {
            let _ = tx.send(msg);
        }
    }
    // Wake the UI immediately: `update()` is the only place where tray events
    // are consumed, and while hidden Windows gives a window no WM_PAINT at all.
    wake_ui_paint();
}

fn tray_icon_shows_window(ev: &TrayIconEvent) -> bool {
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
fn ensure_wake_thread() {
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
struct TrayRuntime {
    icon: TrayIcon,
    status_item: MenuItem,
    /// Single dynamic item: "显示主窗口" while hidden, "隐藏到托盘" while shown.
    window_item: MenuItem,
    play_item: MenuItem,
    pause_item: MenuItem,
    stop_item: MenuItem,
    listen_item: MenuItem,
    last_sig: String,
    last_tooltip: String,
}

/// Top-level state of the single UI thread.
///
/// Everything here is owned by the egui thread; the background workers
/// (library scanner, update checker/downloader, tray thread, hotkey poller)
/// never touch these fields directly and instead report back through the
/// `*_rx` channels, which are drained once per frame in [`poll_channels`].
pub struct AssistantApp {
    ini_path: PathBuf,
    settings: Settings,
    sheet_mode: SheetMode,
    plain_content: String,
    sheet_content: String,
    parsed: ParsedSheet,
    instrument: u8,
    midi: NotePlayer,
    midi_device: bool,
    is_btn2_playing: bool,
    player: IdvPlayer,
    is_btn1_playing: bool,
    status_text: String,
    dialog: Option<Dialog>,
    setup_open: bool,
    setup_form: SetupForm,
    tray: Option<TrayRuntime>,
    tray_evt_rx: Receiver<TrayMsg>,
    hotkey_rx: Receiver<Hotkey>,
    hotkey_stop: Arc<AtomicBool>,
    update_tx: Sender<UpdateEvent>,
    update_rx: Receiver<UpdateEvent>,
    /// Left-pane recursive sheet library (in-memory index + search state).
    library: LibraryView,
    /// Metadata cache shared with the background scanner.
    library_cache: HashMap<PathBuf, CachedMeta>,
    library_rx: Option<Receiver<library::ScanOutput>>,
    rescan_after_scan: bool,
    pending_select: Option<String>,
    /// Currently opened sheet (relative key inside the library + absolute path).
    current_rel: Option<String>,
    current_path: Option<PathBuf>,
    /// True when the editable text differs from the file on disk.
    dirty: bool,
    editing: bool,
    /// Set after the one-shot startup chime has been considered, so it never
    /// replays when the library finishes refreshing.
    startup_music_started: bool,
    was_focused: bool,
    /// Decoded `assets/icon.png` shown in the title bar / empty state.
    icon_tex: Option<egui::TextureHandle>,
    /// True while the main window is hidden in the system tray.
    hidden_to_tray: bool,
    /// Window "always on top" (置顶) toggle. Off by default.
    always_on_top: bool,
    /// Set when the user really wants to quit (tray "退出" or no tray).
    quitting: bool,
}

impl AssistantApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = &cc.egui_ctx;
        setup_fonts(ctx);
        setup_style(ctx);

        let ini_path = PathBuf::from("setting.ini");
        let settings = Settings::from_ini(&IniFile::load(&ini_path));
        let instrument = if (0..=127).contains(&settings.instrument) {
            settings.instrument as u8
        } else {
            0
        };

        let midi = NotePlayer::new();
        let midi_device = midi.has_device();
        let (update_tx, update_rx) = mpsc::channel();
        update::check_in_background(settings.clone(), ini_path.clone(), update_tx.clone());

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
        MenuEvent::set_event_handler(Some(|ev: MenuEvent| {
            send_tray_msg(TrayMsg::Menu(ev.id.0));
        }));
        TrayIconEvent::set_event_handler(Some(|ev: TrayIconEvent| {
            if tray_icon_shows_window(&ev) {
                send_tray_msg(TrayMsg::ShowWindow);
            }
        }));
        ensure_wake_thread();

        // Library root: `<exe dir>\乐谱` (the process cwd is set to the exe
        // directory in `main`). Seeding happens once; afterwards the folder is
        // the single source of truth.
        let root = std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(library::LIBRARY_DIR);
        let ini0 = IniFile::load(&ini_path);
        let seeded = ini0.get_bool("library", "seeded", false);
        if !seeded {
            let seeds: Vec<SeedSheet> = BUILTIN_SHEETS
                .iter()
                .map(|(_, file, content)| SeedSheet {
                    file_name: file,
                    content,
                })
                .collect();
            let _ = library::ensure_library_seeded(&root, &seeds);
            let mut ini = ini0.clone();
            ini.set("library", "seeded", "1");
            let _ = ini.save(&ini_path);
        } else {
            let _ = std::fs::create_dir_all(&root);
        }
        let pinned = LibraryView::parse_pinned(ini0.get("library", "pinned").unwrap_or(""));
        let last_rel = ini0.get_string("library", "last", "");
        let mut library = LibraryView::new(pinned);
        library.root = root;

        let mut app = AssistantApp {
            ini_path,
            settings,
            sheet_mode: SheetMode::Normal,
            plain_content: sample,
            sheet_content: String::new(),
            parsed: ParsedSheet::default(),
            instrument,
            midi,
            midi_device,
            is_btn2_playing: false,
            player: IdvPlayer::new(),
            is_btn1_playing: false,
            status_text: String::new(),
            dialog: None,
            setup_open: false,
            setup_form: SetupForm {
                log_level: 0,
                auto_update: true,
                global_mode: false,
                non_admin: false,
                startup_music: true,
                close_to_tray: true,
            },
            tray,
            tray_evt_rx: tray_rx,
            hotkey_rx,
            hotkey_stop,
            update_tx,
            update_rx,
            library,
            library_cache: HashMap::new(),
            library_rx: None,
            rescan_after_scan: false,
            pending_select: if last_rel.is_empty() {
                None
            } else {
                Some(last_rel)
            },
            current_rel: None,
            current_path: None,
            dirty: false,
            editing: false,
            startup_music_started: false,
            was_focused: true,
            icon_tex: load_icon_texture(ctx),
            hidden_to_tray: false,
            always_on_top: false,
            quitting: false,
        };
        app.setup_form = SetupForm {
            log_level: app.settings.log_level,
            auto_update: app.settings.auto_update,
            global_mode: app.settings.global_mode,
            non_admin: app.settings.non_admin,
            startup_music: app.settings.startup_music,
            close_to_tray: app.settings.close_to_tray,
        };
        app.start_scan(ctx);
        app
    }

    /// Spawn the recursive folder scan on a background thread. Parsing happens
    /// once per changed file; unchanged files come from `library_cache`.
    fn start_scan(&mut self, ctx: &egui::Context) {
        if self.library.scanning {
            self.rescan_after_scan = true;
            return;
        }
        let root = self.library.root.clone();
        let pinned = self.library.pinned.clone();
        let instrument = self.instrument.min(127);
        let cache = std::mem::take(&mut self.library_cache);
        let (tx, rx) = mpsc::channel();
        self.library.scanning = true;
        self.library_rx = Some(rx);
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let out = library::scan_library(&root, &pinned, instrument, cache);
            let _ = tx.send(out);
            ctx2.request_repaint();
        });
    }

    /// Receive a finished background scan, restore selection and kick off the
    /// one-time startup audition.
    fn poll_library(&mut self, ctx: &egui::Context) {
        let msg = match &self.library_rx {
            Some(rx) => match rx.try_recv() {
                Ok(out) => Some(Ok(out)),
                Err(TryRecvError::Disconnected) => Some(Err(())),
                Err(TryRecvError::Empty) => None,
            },
            None => None,
        };
        match msg {
            Some(Ok(out)) => {
                self.library_rx = None;
                self.library.scanning = false;
                self.library_cache = out.cache;
                let keep_rel = self
                    .current_rel
                    .clone()
                    .filter(|r| out.entries.iter().any(|e| &e.rel_path == r));
                let had_pending = self.pending_select.is_some();
                let pending = self
                    .pending_select
                    .take()
                    .filter(|r| out.entries.iter().any(|e| &e.rel_path == r));
                self.library.set_entries(out.entries);
                // A freshly imported / published sheet takes precedence over
                // the previously open one; otherwise keep the current choice.
                let target = pending.or(keep_rel).or_else(|| {
                    self.library
                        .visible
                        .first()
                        .map(|&i| self.library.entries[i].rel_path.clone())
                });
                match target {
                    Some(rel) => {
                        if self.current_rel.as_deref() != Some(rel.as_str())
                            || self.current_path.is_none()
                        {
                            self.open_sheet(&rel, had_pending);
                        }
                    }
                    None => {
                        self.current_rel = None;
                        self.current_path = None;
                        self.plain_content.clear();
                        self.sheet_content.clear();
                        self.parsed = ParsedSheet::default();
                        self.status_text.clear();
                        self.dirty = false;
                        self.editing = false;
                    }
                }
                if !self.startup_music_started {
                    self.startup_music_started = true;
                    if self.midi_device && self.settings.startup_music {
                        // Startup sound effect: a single short chime, never
                        // the whole sheet preview.
                        self.midi.play_chime(84, self.instrument.clamp(0, 127));
                    }
                }
                if self.rescan_after_scan {
                    self.rescan_after_scan = false;
                    self.start_scan(ctx);
                }
            }
            Some(Err(())) => {
                self.library_rx = None;
                self.library.scanning = false;
            }
            None => {}
        }
    }

    fn request_rescan(&mut self, ctx: &egui::Context) {
        if self.library.scanning {
            self.rescan_after_scan = true;
        } else {
            self.start_scan(ctx);
        }
    }

    /// Open a sheet from the library by its relative key. When `save_prev` is
    /// true and the current sheet has unsaved edits, those edits are written
    /// back first (so switching never loses changes).
    fn open_sheet(&mut self, rel: &str, save_prev: bool) {
        if self.current_rel.as_deref() == Some(rel) && self.current_path.is_some() {
            return;
        }
        if save_prev && self.dirty && !self.save_current_sheet() {
            return;
        }
        let Some(entry) = self.library.entry(rel).cloned() else {
            return;
        };
        if !self.load_sheet_file(&entry.abs_path) {
            return;
        }
        self.current_rel = Some(entry.rel_path.clone());
        self.current_path = Some(entry.abs_path.clone());
        self.dirty = false;
        self.editing = false;
        self.save_last_opened();
    }

    fn save_last_opened(&mut self) {
        let mut ini = IniFile::load(&self.ini_path);
        ini.set("library", "last", self.current_rel.as_deref().unwrap_or(""));
        let _ = ini.save(&self.ini_path);
    }

    fn save_pinned(&mut self) {
        let mut ini = IniFile::load(&self.ini_path);
        ini.set("library", "pinned", &self.library.pinned_ini_value());
        let _ = ini.save(&self.ini_path);
    }

    fn toggle_pin(&mut self, rel: &str) {
        self.library.toggle_pin(rel);
        self.save_pinned();
        logging::write(
            &format!(
                "{}乐谱：{}",
                if self.library.is_pinned(rel) {
                    "置顶"
                } else {
                    "取消置顶"
                },
                rel
            ),
            1,
        );
    }

    /// Write the editor buffer back to the current `.txt` sheet.
    fn save_current_sheet(&mut self) -> bool {
        if self.sheet_mode != SheetMode::Normal {
            self.dirty = false;
            return true;
        }
        let Some(path) = self.current_path.clone() else {
            return true;
        };
        match std::fs::write(&path, self.plain_content.as_bytes()) {
            Ok(()) => {
                self.dirty = false;
                logging::write(
                    &format!("已保存乐谱：{}", self.current_rel.as_deref().unwrap_or("")),
                    1,
                );
                true
            }
            Err(e) => {
                self.show_msg("保存失败", &format!("无法写入乐谱文件：\n{e}"));
                false
            }
        }
    }

    /// Copy external files into the library folder and select the last one.
    fn import_paths(&mut self, paths: &[PathBuf], ctx: &egui::Context) {
        if paths.is_empty() {
            return;
        }
        let root = self.library.root.clone();
        let mut last_dest: Option<PathBuf> = None;
        for p in paths {
            match library::import_into_library(&root, p) {
                Ok(dest) => last_dest = Some(dest),
                Err(e) => {
                    self.show_msg("导入失败", &e);
                }
            }
        }
        if let Some(dest) = last_dest {
            let rel = library::normalize_rel(&root, &dest);
            self.pending_select = Some(rel);
            self.request_rescan(ctx);
        }
    }

    // ------------------------------------------------------------------
    // Core actions (ports of the AHK labels / functions)
    // ------------------------------------------------------------------

    /// `resolve:` — parse the current sheet and rebuild the MIDI timeline.
    fn resolve(&mut self) {
        let inst = self.instrument.min(127);
        let parse_content: String = if self.sheet_mode == SheetMode::Normal {
            self.sheet_content = self.plain_content.clone();
            if encrypt::has_publish_mark(&self.sheet_content) {
                encrypt::dms_parser(&self.sheet_content).1
            } else {
                self.sheet_content.clone()
            }
        } else {
            self.sheet_content.clone()
        };
        self.parsed = parse_sheet(&parse_content, inst);
        self.status_text = self.parsed.status_text();
        self.midi.reset();
        self.midi.timeline = self.parsed.timeline.clone();
    }

    /// Read a `.txt` / `.dms` sheet into the editor. Returns false (after
    /// showing a dialog) on any error.
    fn load_sheet_file(&mut self, path: &Path) -> bool {
        let data = match std::fs::read(path) {
            Ok(d) => d,
            Err(e) => {
                self.show_msg("错误", &format!("无法读取文件：\n{e}"));
                return false;
            }
        };
        // `FileGetSize, size, % FileArray[1], K` -> reject >= 256 KiB
        if data.len() >= 256 * 1024 {
            self.show_msg("错误", "文件过大（超过 256 KB），无法打开。");
            return false;
        }
        if encrypt::is_dms_bytes(&data) {
            match encrypt::decrypt_dms(&data) {
                Some((plain, cipher)) => {
                    self.sheet_mode = SheetMode::Cipher;
                    self.plain_content = plain;
                    self.sheet_content = cipher;
                    self.resolve();
                    true
                }
                None => {
                    self.show_msg("错误", "无效的 .dms 加密文件。");
                    false
                }
            }
        } else {
            self.sheet_mode = SheetMode::Normal;
            self.plain_content = String::from_utf8_lossy(&data).into_owned();
            self.sheet_content = self.plain_content.clone();
            self.resolve();
            true
        }
    }

    fn btn_play_clicked(&mut self) {
        if self.settings.global_mode {
            self.show_msg("提示", "全局模式下请使用热键（F9）开始演奏。");
            return;
        }
        self.do_hotkey_play();
    }

    /// `func_hotkey_play:` (F9 and the Play button in non-global mode)
    fn do_hotkey_play(&mut self) {
        if self.settings.non_admin {
            self.show_msg(
                "提示",
                "非管理员模式下无法自动演奏，请以管理员身份重新启动软件。",
            );
            return;
        }
        if self.is_btn1_playing {
            return;
        }
        self.resolve();
        let notes = self.parsed.sorted_notes();
        if self.midi_device && self.is_btn2_playing {
            self.midi.reset();
            self.is_btn2_playing = false;
        }
        match self.player.start(notes, self.settings.global_mode) {
            Ok(()) => {
                if self.player.is_playing() {
                    self.is_btn1_playing = true;
                }
            }
            Err(StartError::NotRunning) => {
                self.show_msg("提示", "未检测到《第五人格》正在运行！请先打开游戏。")
            }
            Err(StartError::ActivateFailed) => {
                self.show_msg(
                    "提示",
                    "已找到《第五人格》窗口，但无法将其切换到前台。\n请先手动点击游戏窗口，再按 F9 或点击「播放」。",
                )
            }
            Err(StartError::SelfFocused) => {
                self.show_msg(
                    "提示",
                    "全局模式下请先切换到游戏窗口，再按 F9 开始演奏。",
                )
            }
        }
    }

    /// Stop playback and release every held key.
    fn do_play_stop(&mut self) {
        self.is_btn1_playing = false;
        self.player.stop();
    }

    /// F10 hotkey and the "F10 暂停/继续" chip: freeze / resume playback.
    fn do_pause_toggle(&mut self) {
        if !self.is_btn1_playing || !self.player.is_playing() {
            return;
        }
        self.player.toggle_pause();
    }

    fn btn_listen_clicked(&mut self) {
        if !self.midi_device {
            self.show_msg("提示", "未找到可用的 MIDI 输出设备，无法试听。");
            return;
        }
        if !self.is_btn2_playing {
            self.resolve();
            self.midi.start();
            self.is_btn2_playing = true;
        } else {
            self.midi.reset();
            self.is_btn2_playing = false;
        }
    }

    fn btn_file_clicked(&mut self, ctx: &egui::Context) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("选择谱面文件并导入乐谱文件夹")
            .add_filter(
                format!("{}谱面 (*.txt; *.dms)", meta::NAME_ZH),
                &["txt", "dms"],
            )
            .pick_file()
        {
            self.import_paths(&[path], ctx);
        }
    }

    /// `func_btn_publish:` — write `IDVCipher_<timestamp>.dms` into the
    /// library folder so a published copy shows up in the sheet list.
    fn btn_publish_clicked(&mut self, ctx: &egui::Context) {
        if self.sheet_mode != SheetMode::Normal {
            self.show_msg(
                "提示",
                "当前打开的是只读加密谱面，无法再次加密发布。\n请先打开普通谱面（.txt）后再试。",
            );
            return;
        }
        let pub_txt = self.plain_content.clone();
        if !encrypt::has_publish_mark(&pub_txt) {
            self.show_msg(
                "提示",
                "未检测到发布标记（6 个等号 ======），无法加密发布。",
            );
            return;
        }
        let bytes = match encrypt::encrypt_dms(&pub_txt, encrypt::random_key()) {
            Ok(b) => b,
            Err(e) => {
                self.show_msg("无法发布", &e);
                return;
            }
        };
        let t = win::local_time();
        let base = format!(
            "IDVCipher_{:04}{:02}{:02}{:02}{:02}{:02}",
            t.year, t.month, t.day, t.hour, t.minute, t.second
        );
        let root = self.library.root.clone();
        let _ = std::fs::create_dir_all(&root);
        // Avoid same-second overwrites: foo.dms -> foo_2.dms -> foo_3.dms.
        let mut path = encrypt::unique_publish_path(&root, &base);
        let mut written = false;
        let mut last_err = String::new();
        for _ in 0..16 {
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(mut f) => match f.write_all(&bytes).and_then(|_| f.flush()) {
                    Ok(()) => {
                        written = true;
                        break;
                    }
                    Err(e) => {
                        last_err = e.to_string();
                        break;
                    }
                },
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    path = encrypt::unique_publish_path(&root, &base);
                }
                Err(e) => {
                    last_err = e.to_string();
                    break;
                }
            }
        }
        let filename = path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| base.clone());
        if written {
            if path.parent() == Some(root.as_path()) {
                self.pending_select = Some(filename.clone());
                self.request_rescan(ctx);
            }
            self.show_msg(
                "发布成功",
                &format!("已加密发布为【{filename}】，已加入乐谱列表。"),
            );
        } else {
            if last_err.is_empty() {
                last_err = "同名文件过多，写入失败".to_string();
            }
            self.show_msg("错误", &format!("发布失败：{last_err}"));
        }
    }

    fn open_setup(&mut self) {
        self.setup_form = SetupForm {
            log_level: self.settings.log_level,
            auto_update: self.settings.auto_update,
            global_mode: self.settings.global_mode,
            non_admin: self.settings.non_admin,
            startup_music: self.settings.startup_music,
            close_to_tray: self.settings.close_to_tray,
        };
        self.setup_open = true;
    }

    fn save_setup(&mut self, ctx: &egui::Context) {
        let f = self.setup_form.clone();
        self.setup_open = false;
        let mut ini = IniFile::load(&self.ini_path);
        ini.set("update", "nonAdminMode", b01(f.non_admin));
        ini.set("update", "startupMusic", b01(f.startup_music));
        ini.set("setup", "globalMode", b01(f.global_mode));
        ini.set("setup", "closeToTray", b01(f.close_to_tray));
        ini.set("update", "log", &f.log_level.to_string());
        ini.set("update", "autoupdate", b01(f.auto_update));
        let save_error = ini.save(&self.ini_path).err().map(|e| e.to_string());
        self.settings.non_admin = f.non_admin;
        self.settings.startup_music = f.startup_music;
        self.settings.global_mode = f.global_mode;
        self.settings.close_to_tray = f.close_to_tray;
        self.settings.log_level = f.log_level;
        self.settings.auto_update = f.auto_update;
        logging::set_level(f.log_level);
        logging::write(
            &format!(
                "设置已保存：日志级别={}，自动更新={}，全局模式={}，非管理员模式={}，启动音效={}，关闭主窗口={}",
                f.log_level,
                if f.auto_update { "开启" } else { "关闭" },
                if f.global_mode { "开启" } else { "关闭" },
                if f.non_admin { "开启" } else { "关闭" },
                if f.startup_music { "开启" } else { "关闭" },
                if f.close_to_tray {
                    "最小化到托盘"
                } else {
                    "直接退出"
                },
            ),
            1,
        );
        // re-parse so the status bar / playback pick up the new instrument
        self.resolve();
        // Fit percentages depend on the instrument: rescan metadata in the
        // background (unchanged files are re-parsed only if the instrument changed).
        let ctx = ctx.clone();
        self.request_rescan(&ctx);
        if let Some(e) = save_error {
            self.show_msg(
                "设置保存失败",
                &format!(
                    "无法写入 setting.ini：{e}\n\n本次修改仅在当前运行期间生效，请检查程序目录的写入权限或磁盘空间。"
                ),
            );
        }
    }

    fn show_msg(&mut self, title: &str, text: &str) {
        self.dialog = Some(Dialog::info(title, text));
    }

    /// Restore and focus the main window (tray click / menu "显示主窗口").
    /// When the window is already visible this only brings it to the front —
    /// it never re-shows/re-creates the window, so a tray click can't produce
    /// a second main window.
    fn show_window(&mut self, ctx: &egui::Context) {
        let was_hidden = self.hidden_to_tray;
        self.hidden_to_tray = false;
        HIDDEN_TO_TRAY.store(false, Ordering::SeqCst);
        let hwnd = MAIN_HWND.load(Ordering::SeqCst);
        let visible = hwnd != 0 && unsafe { win::IsWindowVisible(hwnd) != 0 };
        let minimized = hwnd != 0 && unsafe { win::IsIconic(hwnd) != 0 };
        if was_hidden || !visible {
            // Hidden in the tray (or HWND not known yet): restore visibility.
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            // Also restore directly through Win32 in case the window was
            // hidden with SW_HIDE and winit ignores a redundant Visible(true).
            if hwnd != 0 {
                unsafe {
                    let _ = win::ShowWindow(hwnd, 5 /* SW_SHOW */);
                }
            }
        } else if minimized {
            // Minimized to the taskbar: restore in place, never re-show.
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            if hwnd != 0 {
                unsafe {
                    let _ = win::ShowWindow(hwnd, 9 /* SW_RESTORE */);
                }
            }
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        if hwnd != 0 {
            unsafe {
                let _ = win::SetForegroundWindow(hwnd);
            }
        }
        ctx.request_repaint();
    }

    /// Hide the main window while keeping the process, playback and tray icon
    /// alive. Playback continues while hidden; only tray "退出" (or closing
    /// when the close preference is "直接退出", or no tray could be created)
    /// ends the process.
    fn hide_to_tray(&mut self, ctx: &egui::Context) {
        if self.tray.is_none() || self.hidden_to_tray {
            return;
        }
        self.hidden_to_tray = true;
        HIDDEN_TO_TRAY.store(true, Ordering::SeqCst);
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        // Hide immediately as well so the actual win32 visibility always
        // matches `hidden_to_tray` (the tray menu label depends on it).
        let hwnd = MAIN_HWND.load(Ordering::SeqCst);
        if hwnd != 0 {
            unsafe {
                let _ = win::ShowWindow(hwnd, 0 /* SW_HIDE */);
            }
        }
        logging::write(
            "主窗口已隐藏到系统托盘（左键托盘图标可重新显示，右键菜单「退出第五人格演奏助手」可完全退出）",
            0,
        );
    }

    /// Keep the tray tooltip and playback menu items in sync with app state.
    fn tray_view_model(&self) -> (&'static str, bool, bool, bool, String) {
        let auto_playing = self.player.is_playing();
        let paused = auto_playing && self.player.is_paused();
        let listening = self.midi.is_playing();
        let status = if auto_playing {
            if paused {
                "已暂停"
            } else {
                "演奏中"
            }
        } else if listening {
            "试听中"
        } else {
            "待机"
        };
        let sheet = self
            .current_rel
            .as_deref()
            .map(|r| r.rsplit('/').next().unwrap_or(r))
            .map(|n| {
                n.strip_suffix(".txt")
                    .or_else(|| n.strip_suffix(".dms"))
                    .unwrap_or(n)
            })
            .filter(|s| !s.is_empty())
            .unwrap_or("未选择乐谱");
        let mut sheet_short: String = sheet.chars().take(36).collect();
        if sheet.chars().count() > 36 {
            sheet_short.push('…');
        }
        (status, auto_playing, paused, listening, sheet_short)
    }

    fn sync_tray(&mut self) {
        let (status, auto_playing, paused, listening, sheet) = self.tray_view_model();
        let hidden = self.hidden_to_tray;
        let sig = format!("{status}|{auto_playing}|{paused}|{listening}|{hidden}|{sheet}");
        let tooltip = format!(
            "{} v{} · {}\n{}",
            meta::NAME_ZH,
            meta::VERSION,
            status,
            sheet
        );
        let midi_available = self.midi_device;
        let Some(tray) = self.tray.as_mut() else {
            return;
        };
        if tray.last_sig != sig {
            tray.status_item.set_text(format!("状态：{status}"));
            tray.play_item.set_enabled(!auto_playing);
            tray.pause_item.set_text(if paused {
                "继续演奏（F10）"
            } else {
                "暂停演奏（F10）"
            });
            tray.pause_item.set_enabled(auto_playing);
            tray.stop_item.set_enabled(auto_playing);
            tray.listen_item.set_text(if listening {
                "停止试听"
            } else {
                "试听当前乐谱"
            });
            tray.listen_item.set_enabled(midi_available);
            tray.window_item.set_text(tray_window_item_label(hidden));
            tray.last_sig = sig;
        }
        if tray.last_tooltip != tooltip {
            let _ = tray.icon.set_tooltip(Some(tooltip.as_str()));
            tray.last_tooltip = tooltip;
        }
    }

    fn shutdown(&mut self) {
        if self.dirty && self.sheet_mode == SheetMode::Normal {
            self.save_current_sheet();
        }
        self.player.stop();
        self.midi.stop();
        let mut ini = IniFile::load(&self.ini_path);
        ini.set("update", "inst", &self.instrument.to_string());
        ini.set("update", "ver", meta::VERSION);
        ini.set("library", "last", self.current_rel.as_deref().unwrap_or(""));
        let save_result = ini.save(&self.ini_path);
        if let Err(e) = &save_result {
            logging::write(&format!("退出时保存 setting.ini 失败：{e}"), 0);
        }
        self.hotkey_stop.store(true, Ordering::SeqCst);
        logging::flush();
        if let Err(e) = save_result {
            win::message_box_error(
                "设置保存失败",
                &format!("退出时无法保存 setting.ini：{e}\n请检查程序目录写入权限或磁盘空间。"),
            );
        }
    }

    // ------------------------------------------------------------------
    // Event pumping
    // ------------------------------------------------------------------

    /// Non-blocking drain of every background channel: global hotkeys, tray
    /// clicks/menu commands, update notifications and library scan results.
    /// Runs once at the top of each frame before the UI is drawn.
    fn poll_channels(&mut self, ctx: &egui::Context) {
        while let Ok(hk) = self.hotkey_rx.try_recv() {
            match hk {
                Hotkey::Stop => self.do_play_stop(),
                Hotkey::Play => self.do_hotkey_play(),
                Hotkey::PauseToggle => self.do_pause_toggle(),
            }
        }
        while let Ok(ev) = self.tray_evt_rx.try_recv() {
            match ev {
                TrayMsg::ShowWindow => self.show_window(ctx),
                TrayMsg::Menu(id) => match id.as_str() {
                    // One dynamic item: hide while shown, show while hidden.
                    "toggle_window" => {
                        if self.hidden_to_tray {
                            self.show_window(ctx);
                        } else {
                            self.hide_to_tray(ctx);
                        }
                    }
                    "setup" => {
                        self.show_window(ctx);
                        self.open_setup();
                    }
                    "play" => {
                        self.do_hotkey_play();
                        // Errors (no game / not admin / self-focused) are shown in
                        // the main window dialog, so surface the window for them.
                        if self.dialog.is_some() {
                            self.show_window(ctx);
                        }
                    }
                    "pause" => self.do_pause_toggle(),
                    "stop" => self.do_play_stop(),
                    "listen" => {
                        self.btn_listen_clicked();
                        if self.dialog.is_some() {
                            self.show_window(ctx);
                        }
                    }
                    "folder" => {
                        let _ = std::process::Command::new("explorer")
                            .arg(&self.library.root)
                            .spawn();
                    }
                    "github" => win::open_url(meta::GITHUB_PAGE),
                    "history" => open_history(),
                    "exit" => {
                        self.quitting = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    _ => {}
                },
            }
        }
        while let Ok(ev) = self.update_rx.try_recv() {
            match ev {
                UpdateEvent::Available { version, source } => {
                    self.dialog = Some(Dialog {
                        title: "发现新版本".to_string(),
                        text: format!(
                            "检测到新版本 {version}，是否立即下载？\n\n下载将在后台进行，完成后会提示重启安装。"
                        ),
                        yes_no: true,
                        action: Some(DialogAction::DownloadUpdate { source }),
                    });
                }
                UpdateEvent::UpToDate => {}
                UpdateEvent::Failed => {
                    logging::write("检查更新失败", 0);
                }
                UpdateEvent::DownloadReady => {
                    self.dialog = Some(Dialog {
                        title: "更新完成".to_string(),
                        text:
                            "更新包已下载完成。\n点击「立即重启」后，软件将自动完成替换并重新启动。"
                                .to_string(),
                        yes_no: false,
                        action: Some(DialogAction::RestartUpdater),
                    });
                }
                UpdateEvent::DownloadFailed(e) => {
                    self.show_msg("更新失败", &format!("更新失败：{e}"));
                }
            }
        }
        if self.is_btn2_playing && !self.midi.is_playing() {
            self.is_btn2_playing = false;
        }
        if self.is_btn1_playing && !self.player.is_playing() {
            self.is_btn1_playing = false;
        }
        if let Some(err) = logging::take_error() {
            self.show_msg(
                "日志写入失败",
                &format!(
                    "无法写入 idv_assistant.log：{err}\n\n日志记录可能不完整，请检查程序目录的写入权限或磁盘空间。"
                ),
            );
        }
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if dropped.is_empty() {
            return;
        }
        self.import_paths(&dropped, ctx);
    }

    // ------------------------------------------------------------------
    // Main window
    // ------------------------------------------------------------------

    fn mode_description(&self) -> String {
        "第五人格 · 36 键（21 白键 + 15 黑键）".to_string()
    }

    fn ui_main(&mut self, ui: &mut egui::Ui, _origin: Pos2, blocked: bool) {
        let ctx = ui.ctx().clone();
        let screen = ui.max_rect();
        let sx = screen.min.x;
        let sy = screen.min.y;
        let w = screen.width();
        let h = screen.height();
        let rect = |x: f32, y: f32, ww: f32, hh: f32| {
            Rect::from_min_size(egui::pos2(sx + x, sy + y), egui::vec2(ww, hh))
        };
        let prop = FontFamily::Proportional;
        let icon_id = self.icon_tex.as_ref().map(|t| t.id());

        let p = ui.painter().clone();
        // Rounded window body with a soft vertical gradient.
        paint_gradient_rounded(&p, screen, WIN_RADIUS, BG_TOP, BG_BOTTOM);
        // Soft ambient colour blobs for a little depth on the gradient. They
        // stay clear of the rounded corners so the transparent margin keeps
        // the window silhouette clean.
        p.circle_filled(
            egui::pos2(sx + w - 95.0, sy + 95.0),
            84.0,
            Color32::from_rgba_unmultiplied(226, 92, 126, 14),
        );
        p.circle_filled(
            egui::pos2(sx + SIDEBAR_W * 0.5, sy + h - 150.0),
            118.0,
            Color32::from_rgba_unmultiplied(43, 166, 160, 12),
        );

        // ==================================================================
        // Top bar (52 px)
        // ==================================================================
        let top_rect = rect(0.0, 0.0, w, TOPBAR_H);
        let top_rounding = Rounding {
            nw: WIN_RADIUS,
            ne: WIN_RADIUS,
            sw: 0.0,
            se: 0.0,
        };
        p.rect_filled(
            top_rect,
            top_rounding,
            Color32::from_rgba_unmultiplied(255, 255, 255, 214),
        );
        p.line_segment(
            [
                egui::pos2(top_rect.left(), top_rect.bottom()),
                egui::pos2(top_rect.right(), top_rect.bottom()),
            ],
            Stroke::new(1.0_f32, rgb(0xE3, 0xE8, 0xEF)),
        );

        let name_x;
        if let Some(id) = icon_id {
            let icon_rect = rect(16.0, 12.0, 28.0, 28.0);
            p.image(
                id,
                icon_rect,
                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
            name_x = sx + 52.0;
        } else {
            p.rect_filled(rect(18.0, 15.0, 4.0, 22.0), Rounding::same(2.0), ACCENT);
            name_x = sx + 30.0;
        }
        let name_galley = p.layout_no_wrap(
            meta::NAME_ZH.to_string(),
            FontId::new(19.0, FontFamily::Proportional),
            TEXT_DARK,
        );
        p.galley(
            egui::pos2(name_x, sy + TOPBAR_H / 2.0 - name_galley.size().y / 2.0),
            name_galley.clone(),
            TEXT_DARK,
        );
        let ver_rect = Rect::from_min_size(
            egui::pos2(name_x + name_galley.size().x + 10.0, sy + 17.0),
            egui::vec2(46.0, 19.0),
        );
        p.rect_filled(
            ver_rect,
            Rounding::same(9.5),
            Color32::from_white_alpha(235),
        );
        p.rect_stroke(ver_rect, Rounding::same(9.5), Stroke::new(1.0_f32, BORDER));
        p.text(
            ver_rect.center(),
            Align2::CENTER_CENTER,
            format!("v{}", meta::VERSION),
            FontId::new(10.5, FontFamily::Proportional),
            TEXT_MUTED,
        );

        // Window buttons (close / minimize) on the far right.
        let close_rect = Rect::from_center_size(
            egui::pos2(sx + w - 28.0, sy + TOPBAR_H / 2.0),
            egui::vec2(26.0, 26.0),
        );
        let min_rect = close_rect.translate(egui::vec2(-30.0, 0.0));
        let mut win_close = false;
        let mut win_min = false;
        if !blocked {
            if draw_window_button(ui, close_rect, "win_close", true).clicked() {
                win_close = true;
            }
            if draw_window_button(ui, min_rect, "win_min", false).clicked() {
                win_min = true;
            }
        }

        // Settings button.
        let set_rect = Rect::from_min_size(
            egui::pos2(min_rect.left() - 10.0 - 78.0, sy + 12.0),
            egui::vec2(78.0, 28.0),
        );
        let mut settings_clicked = false;
        if draw_button(
            ui,
            egui::Id::new("open_setup"),
            set_rect,
            "设置",
            Some(Icon::Gear),
            soft_style(),
            !blocked,
            12.5,
            8.0,
        )
        .clicked()
        {
            settings_clicked = true;
        }

        // Always-on-top ("置顶") toggle. Off by default; clicking turns it on
        // and pins the window above other windows, clicking again releases it.
        let pin_rect = Rect::from_min_size(
            egui::pos2(set_rect.left() - 8.0 - 78.0, sy + 12.0),
            egui::vec2(78.0, 28.0),
        );
        let pin_style = if self.always_on_top {
            accent_outline_style()
        } else {
            soft_style()
        };
        let mut pin_toggle = false;
        let pin_resp = draw_button(
            ui,
            egui::Id::new("toggle_pin"),
            pin_rect,
            "置顶",
            Some(Icon::Pin),
            pin_style,
            !blocked,
            12.5,
            8.0,
        )
        .on_hover_text(if self.always_on_top {
            "窗口已置顶，点击取消置顶"
        } else {
            "窗口置顶：点击后保持在其他窗口之上"
        });
        if pin_resp.clicked() {
            pin_toggle = true;
        }

        // Game-window status indicator. It is informational only and never
        // opens settings or intercepts clicks intended for the title bar.
        let game_running = player::find_game_window().is_some();
        let mode_txt = if game_running {
            "第五人格 · 游戏正在运行".to_string()
        } else {
            "第五人格 · 游戏未打开".to_string()
        };
        let mode_color = if game_running {
            GREEN_DEEP
        } else {
            rgb(0xB4, 0x3A, 0x3A)
        };
        let mode_galley = p.layout_no_wrap(
            mode_txt.clone(),
            FontId::new(11.5, FontFamily::Proportional),
            mode_color,
        );
        let mode_width = mode_galley.size().x + 30.0;
        let mode_rect = Rect::from_min_size(
            egui::pos2(pin_rect.left() - 8.0 - mode_width, sy + 13.0),
            egui::vec2(mode_width, 26.0),
        );
        ui.interact(mode_rect, egui::Id::new("game_status"), Sense::hover());
        let (status_bg, status_border, status_dot) = if game_running {
            (
                Color32::from_rgb(0xE8, 0xF7, 0xEF),
                Color32::from_rgb(0x9E, 0xD8, 0xB8),
                GREEN_DEEP,
            )
        } else {
            (
                Color32::from_rgb(0xFD, 0xEC, 0xEC),
                Color32::from_rgb(0xF2, 0xBF, 0xBF),
                rgb(0xC0, 0x45, 0x45),
            )
        };
        p.rect_filled(mode_rect, Rounding::same(9.0), status_bg);
        p.rect_stroke(
            mode_rect,
            Rounding::same(9.0),
            Stroke::new(1.0_f32, status_border),
        );
        p.circle_filled(
            egui::pos2(mode_rect.left() + 11.0, mode_rect.center().y),
            3.0,
            status_dot,
        );
        p.galley(
            egui::pos2(
                mode_rect.left() + 19.0,
                mode_rect.center().y - mode_galley.size().y / 2.0,
            ),
            mode_galley,
            mode_color,
        );

        // Dragging the empty part of the title bar moves the window.
        let drag_rect = Rect::from_min_max(
            egui::pos2(sx, sy),
            egui::pos2(mode_rect.left() - 10.0, sy + TOPBAR_H),
        );
        let drag_resp = ui.interact(
            drag_rect,
            egui::Id::new("title_drag"),
            Sense::click_and_drag(),
        );
        if drag_resp.drag_started() {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }

        // Frameless windows have no native resize border. Add a transparent
        // hit area along the outer edge of the native window (covering both
        // the shadow margin and a few pixels of the rounded body) and show
        // the matching resize cursor on hover, so the edges and corners can
        // be grabbed and dragged to resize the window freely.
        let outer = screen.expand(WIN_SHADOW_PAD);
        let resize_border = WIN_SHADOW_PAD + 4.0;
        let corner = WIN_RADIUS + WIN_SHADOW_PAD;
        let resize_rects = [
            (
                "resize_n",
                Rect::from_min_size(
                    egui::pos2(outer.left() + corner, outer.top()),
                    egui::vec2(outer.width() - corner * 2.0, resize_border),
                ),
                egui::ResizeDirection::North,
                egui::CursorIcon::ResizeNorth,
            ),
            (
                "resize_s",
                Rect::from_min_size(
                    egui::pos2(outer.left() + corner, outer.bottom() - resize_border),
                    egui::vec2(outer.width() - corner * 2.0, resize_border),
                ),
                egui::ResizeDirection::South,
                egui::CursorIcon::ResizeSouth,
            ),
            (
                "resize_w",
                Rect::from_min_size(
                    egui::pos2(outer.left(), outer.top() + corner),
                    egui::vec2(resize_border, outer.height() - corner * 2.0),
                ),
                egui::ResizeDirection::West,
                egui::CursorIcon::ResizeWest,
            ),
            (
                "resize_e",
                Rect::from_min_size(
                    egui::pos2(outer.right() - resize_border, outer.top() + corner),
                    egui::vec2(resize_border, outer.height() - corner * 2.0),
                ),
                egui::ResizeDirection::East,
                egui::CursorIcon::ResizeEast,
            ),
            (
                "resize_nw",
                Rect::from_min_size(outer.min, egui::vec2(corner, corner)),
                egui::ResizeDirection::NorthWest,
                egui::CursorIcon::ResizeNorthWest,
            ),
            (
                "resize_ne",
                Rect::from_min_size(
                    egui::pos2(outer.right() - corner, outer.top()),
                    egui::vec2(corner, corner),
                ),
                egui::ResizeDirection::NorthEast,
                egui::CursorIcon::ResizeNorthEast,
            ),
            (
                "resize_sw",
                Rect::from_min_size(
                    egui::pos2(outer.left(), outer.bottom() - corner),
                    egui::vec2(corner, corner),
                ),
                egui::ResizeDirection::SouthWest,
                egui::CursorIcon::ResizeSouthWest,
            ),
            (
                "resize_se",
                Rect::from_min_size(
                    egui::pos2(outer.right() - corner, outer.bottom() - corner),
                    egui::vec2(corner, corner),
                ),
                egui::ResizeDirection::SouthEast,
                egui::CursorIcon::ResizeSouthEast,
            ),
        ];
        for (id, resize_rect, direction, cursor) in resize_rects {
            let resp = ui
                .interact(resize_rect, egui::Id::new(id), Sense::click_and_drag())
                .on_hover_cursor(cursor);
            if resp.drag_started() {
                ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
            }
        }

        // ==================================================================
        // Left sidebar: sheet library (272 px)
        // ==================================================================
        let side_h = h - TOPBAR_H - STATUSBAR_H;
        let sb = rect(0.0, TOPBAR_H, SIDEBAR_W, side_h);
        p.rect_filled(sb, 0.0, rgb(0xFC, 0xFD, 0xFE));
        p.line_segment(
            [
                egui::pos2(sb.right(), sb.top()),
                egui::pos2(sb.right(), sb.bottom()),
            ],
            Stroke::new(1.0_f32, rgb(0xE4, 0xE8, 0xEE)),
        );

        let top = sy + TOPBAR_H;
        let title_g = p.layout_no_wrap(
            "乐谱文件夹".to_string(),
            FontId::new(14.5, FontFamily::Proportional),
            TEXT_DARK,
        );
        p.galley(
            egui::pos2(sx + 16.0, top + 13.0),
            title_g.clone(),
            TEXT_DARK,
        );
        let count_str = self.library.entries.len().to_string();
        let cg = p.layout_no_wrap(
            count_str.clone(),
            FontId::new(10.5, FontFamily::Proportional),
            TEXT_MUTED,
        );
        let count_rect = Rect::from_min_size(
            egui::pos2(sx + 16.0 + title_g.size().x + 8.0, top + 16.0),
            egui::vec2(cg.size().x + 12.0, 17.0),
        );
        p.rect_filled(count_rect, Rounding::same(8.5), rgb(0xF1, 0xF4, 0xF8));
        p.text(
            count_rect.center(),
            Align2::CENTER_CENTER,
            count_str,
            FontId::new(10.5, FontFamily::Proportional),
            TEXT_MUTED,
        );

        // Refresh button.
        let ref_rect = Rect::from_min_size(
            egui::pos2(sb.right() - 16.0 - 26.0, top + 10.0),
            egui::vec2(26.0, 26.0),
        );
        let ref_resp = ui.interact(
            ref_rect,
            egui::Id::new("lib_refresh"),
            if blocked {
                Sense::hover()
            } else {
                Sense::click()
            },
        );
        if ref_resp.hovered() && !blocked {
            p.rect_filled(ref_rect, Rounding::same(7.0), rgb(0xF3, 0xF5, 0xF9));
        }
        p.text(
            ref_rect.center(),
            Align2::CENTER_CENTER,
            "↻",
            FontId::new(15.0, prop.clone()),
            if ref_resp.hovered() && !blocked {
                ACCENT_DEEP
            } else {
                rgb(0x6B, 0x76, 0x86)
            },
        );
        if ref_resp.clicked() {
            self.request_rescan(&ctx);
        }

        // "Only pinned" filter chip.
        let pin_label = "★ 收藏";
        let pg = p.layout_no_wrap(
            pin_label.to_string(),
            FontId::new(11.0, FontFamily::Proportional),
            TEXT_BODY,
        );
        let fchip = Rect::from_min_size(
            egui::pos2(ref_rect.left() - 6.0 - (pg.size().x + 18.0), top + 11.0),
            egui::vec2(pg.size().x + 18.0, 24.0),
        );
        let f_resp = ui.interact(
            fchip,
            egui::Id::new("lib_only_pinned"),
            if blocked {
                Sense::hover()
            } else {
                Sense::click()
            },
        );
        let pinned_filter_on = self.library.only_pinned;
        let (fc_bg, fc_border, fc_fg) = if pinned_filter_on {
            (rgb(0xFD, 0xF0, 0xF3), rgb(0xF4, 0xC6, 0xD4), ACCENT_DEEP)
        } else if f_resp.hovered() && !blocked {
            (rgb(0xF7, 0xF9, 0xFB), rgb(0xD5, 0xDB, 0xE4), TEXT_BODY)
        } else {
            (Color32::WHITE, rgb(0xDF, 0xE4, 0xEB), rgb(0x5B, 0x66, 0x77))
        };
        p.rect_filled(fchip, Rounding::same(12.0), fc_bg);
        p.rect_stroke(fchip, Rounding::same(12.0), Stroke::new(1.0_f32, fc_border));
        p.text(
            fchip.center(),
            Align2::CENTER_CENTER,
            pin_label,
            FontId::new(11.0, FontFamily::Proportional),
            fc_fg,
        );
        if f_resp.clicked() {
            self.library.only_pinned = !self.library.only_pinned;
            self.library.rebuild_visible();
        }

        // Path / search summary line.
        let query_trim = self.library.query.trim().to_string();
        let info_line = if self.library.scanning && self.library.entries.is_empty() {
            "正在扫描乐谱…".to_string()
        } else if !query_trim.is_empty() {
            format!(
                "找到 {} 份 · 搜索“{}”",
                self.library.visible.len(),
                query_trim
            )
        } else if self.library.only_pinned {
            format!(
                "根目录 / 乐谱 · 置顶 {} 份 / 共 {} 份",
                self.library.pinned.len(),
                self.library.entries.len()
            )
        } else {
            format!("根目录 / 乐谱 · 共 {} 份", self.library.entries.len())
        };
        let info_g = truncate_galley(
            &p,
            &info_line,
            FontId::new(11.0, prop.clone()),
            TEXT_MUTED,
            SIDEBAR_W - 32.0,
        );
        p.galley(egui::pos2(sx + 16.0, top + 41.0), info_g, TEXT_MUTED);

        // Search box.
        let search_id = egui::Id::new("lib_search");
        let search_focused = ui.memory(|m| m.has_focus(search_id));
        let search_rect = rect(10.0, TOPBAR_H + 66.0, SIDEBAR_W - 20.0, 32.0);
        let search_painter = p.clone();
        if search_focused {
            search_painter.rect_stroke(
                search_rect.expand(2.0),
                Rounding::same(11.0),
                Stroke::new(2.0_f32, Color32::from_rgba_unmultiplied(226, 92, 126, 45)),
            );
        }
        search_painter.rect_filled(
            search_rect,
            Rounding::same(9.0),
            if search_focused {
                Color32::WHITE
            } else {
                rgb(0xF5, 0xF7, 0xFA)
            },
        );
        search_painter.rect_stroke(
            search_rect,
            Rounding::same(9.0),
            Stroke::new(
                1.0_f32,
                if search_focused {
                    rgb(0xF0, 0xB4, 0xC6)
                } else {
                    rgb(0xE4, 0xE8, 0xEE)
                },
            ),
        );
        let pc = egui::pos2(search_rect.left() + 15.0, search_rect.center().y - 1.0);
        let search_icon_col = if search_focused {
            ACCENT_DEEP
        } else {
            TEXT_MUTED
        };
        search_painter.circle_stroke(pc, 4.4, Stroke::new(1.6_f32, search_icon_col));
        search_painter.line_segment(
            [
                egui::pos2(pc.x + 3.2, pc.y + 3.2),
                egui::pos2(pc.x + 6.4, pc.y + 6.4),
            ],
            Stroke::new(1.6_f32, search_icon_col),
        );
        let search_edit_rect = Rect::from_min_max(
            egui::pos2(search_rect.left() + 26.0, search_rect.top()),
            egui::pos2(search_rect.right() - 7.0, search_rect.bottom()),
        );
        let mut query_changed = false;
        ui.scope_builder(egui::UiBuilder::new().max_rect(search_edit_rect), |ui| {
            ui.style_mut().override_font_id = Some(FontId::new(12.5, prop.clone()));
            ui.style_mut().visuals.widgets.inactive.bg_stroke = Stroke::NONE;
            ui.style_mut().visuals.widgets.hovered.bg_stroke = Stroke::NONE;
            ui.style_mut().visuals.widgets.active.bg_stroke = Stroke::NONE;
            let resp = ui.add_sized(
                [search_edit_rect.width(), search_edit_rect.height()],
                egui::TextEdit::singleline(&mut self.library.query)
                    .id(search_id)
                    .frame(false)
                    .vertical_align(egui::Align::Center)
                    .hint_text(egui::RichText::new("按名称搜索…").color(rgb(0x9A, 0xA4, 0xB2)))
                    .desired_width(f32::INFINITY),
            );
            if resp.changed() {
                query_changed = true;
            }
        });
        if query_changed {
            self.library.rebuild_visible();
        }

        // The list occupies the space between the search field and the
        // bottom action buttons in the normal layout.
        let list_rect = rect(
            10.0,
            TOPBAR_H + 104.0,
            SIDEBAR_W - 20.0,
            side_h - 104.0 - 44.0,
        );
        let mut select_rel: Option<String> = None;
        let mut pin_rel: Option<String> = None;
        if self.library.visible.is_empty() {
            let (msg, sub) = if self.library.scanning {
                ("正在扫描乐谱…", "稍候片刻，正在读取乐谱文件夹")
            } else if self.library.entries.is_empty() {
                ("乐谱文件夹为空", "点击下方「打开文件」导入谱面")
            } else if self.library.only_pinned && query_trim.is_empty() {
                ("还没有置顶的乐谱", "点击乐谱右侧的 ☆ 即可置顶收藏")
            } else {
                ("没有找到匹配的乐谱", "换个关键词，或清空搜索条件")
            };
            p.text(
                egui::pos2(list_rect.center().x, list_rect.center().y - 10.0),
                Align2::CENTER_CENTER,
                msg,
                FontId::new(13.0, FontFamily::Proportional),
                rgb(0x7C, 0x87, 0x98),
            );
            p.text(
                egui::pos2(list_rect.center().x, list_rect.center().y + 10.0),
                Align2::CENTER_CENTER,
                sub,
                FontId::new(11.5, prop.clone()),
                TEXT_MUTED,
            );
        } else {
            let entries = &self.library.entries;
            let visible = &self.library.visible;
            let pinned_set = &self.library.pinned_set;
            let cur_rel = self.current_rel.clone();
            ui.scope_builder(egui::UiBuilder::new().max_rect(list_rect), |ui| {
                ui.set_clip_rect(list_rect);
                ui.style_mut().visuals.selection.bg_fill = Color32::from_rgb(0xE8, 0xF0, 0xFE);
                ui.style_mut().visuals.selection.stroke = Stroke::new(1.0_f32, TEXT_DARK);
                egui::ScrollArea::vertical()
                    .id_salt("library_list")
                    .auto_shrink([false, false])
                    .show_rows(ui, LIST_ROW_H, visible.len(), |ui, range| {
                        // Clip the row painter to the scroll viewport so rows
                        // scrolled past the bottom of the list never bleed out
                        // over the footer buttons or the status bar.
                        let p = ui
                            .painter()
                            .with_clip_rect(list_rect.intersect(ui.clip_rect()));
                        for vi in range {
                            let idx = visible[vi];
                            let e = &entries[idx];
                            let selected = cur_rel.as_deref() == Some(e.rel_path.as_str());
                            let pinned = pinned_set.contains(&e.rel_path);
                            let row_w = ui.available_width();
                            let (row_full, _) = ui
                                .allocate_exact_size(egui::vec2(row_w, LIST_ROW_H), Sense::hover());
                            let row = Rect::from_min_size(
                                row_full.min,
                                egui::vec2(row_full.width(), LIST_ROW_H - 4.0),
                            );
                            let row_resp =
                                ui.interact(row, ui.id().with(("sheet_row", vi)), Sense::click());
                            let star_rect = Rect::from_center_size(
                                egui::pos2(row.right() - 14.0, row.center().y),
                                egui::vec2(22.0, 22.0),
                            );
                            let star_resp = ui.interact(
                                star_rect,
                                ui.id().with(("sheet_pin", vi)),
                                Sense::click(),
                            );

                            if selected {
                                p.rect_filled(row, Rounding::same(9.0), rgb(0xFD, 0xF0, 0xF3));
                                p.rect_stroke(
                                    row,
                                    Rounding::same(9.0),
                                    Stroke::new(1.0_f32, rgb(0xF6, 0xCD, 0xD9)),
                                );
                                p.rect_filled(
                                    Rect::from_min_size(
                                        egui::pos2(row.left(), row.top() + 8.0),
                                        egui::vec2(3.0, row.height() - 16.0),
                                    ),
                                    Rounding::same(1.5),
                                    ACCENT,
                                );
                            } else if row_resp.hovered() {
                                p.rect_filled(row, Rounding::same(9.0), rgb(0xF7, 0xF9, 0xFB));
                            }

                            let icon_rect = Rect::from_min_size(
                                egui::pos2(row.left() + 8.0, row.center().y - 14.0),
                                egui::vec2(28.0, 28.0),
                            );
                            p.rect_filled(
                                icon_rect,
                                Rounding::same(8.0),
                                if selected {
                                    rgb(0xFB, 0xE0, 0xE7)
                                } else {
                                    rgb(0xF3, 0xF5, 0xF9)
                                },
                            );
                            if e.encrypted {
                                paint_icon(
                                    &p,
                                    Icon::Lock,
                                    icon_rect.center(),
                                    if selected {
                                        ACCENT_DEEP
                                    } else {
                                        rgb(0x6B, 0x76, 0x86)
                                    },
                                );
                            } else {
                                p.text(
                                    icon_rect.center(),
                                    Align2::CENTER_CENTER,
                                    "♪",
                                    FontId::new(15.0, prop.clone()),
                                    if selected {
                                        ACCENT_DEEP
                                    } else {
                                        rgb(0x6B, 0x76, 0x86)
                                    },
                                );
                            }

                            // Star (pin) toggle.
                            let star_color = if pinned {
                                rgb(0xE0, 0x9A, 0x2B)
                            } else if star_resp.hovered() {
                                rgb(0xB9, 0x8A, 0x3A)
                            } else {
                                rgb(0xAA, 0xB3, 0xC0)
                            };
                            p.text(
                                star_rect.center(),
                                Align2::CENTER_CENTER,
                                if pinned { "★" } else { "☆" },
                                FontId::new(15.0, prop.clone()),
                                star_color,
                            );

                            // Badge (fit % / read-only / parse failed).
                            let (badge, badge_bg, badge_border, badge_fg): (
                                &str,
                                Color32,
                                Color32,
                                Color32,
                            ) = if e.encrypted {
                                (
                                    "只读",
                                    rgb(0xFF, 0xF5, 0xE6),
                                    rgb(0xF4, 0xD9, 0xB0),
                                    rgb(0xA5, 0x66, 0x12),
                                )
                            } else if !e.parse_ok {
                                (
                                    "失败",
                                    rgb(0xFD, 0xEC, 0xEC),
                                    rgb(0xF5, 0xC6, 0xC6),
                                    rgb(0xB4, 0x3A, 0x3A),
                                )
                            } else if e.fit_full {
                                (
                                    e.fit_pct.as_str(),
                                    rgb(0xEC, 0xF8, 0xF1),
                                    rgb(0xBF, 0xE4, 0xD0),
                                    GREEN_DEEP,
                                )
                            } else {
                                (
                                    e.fit_pct.as_str(),
                                    rgb(0xFF, 0xF4, 0xE3),
                                    rgb(0xF3, 0xD9, 0xB0),
                                    rgb(0x9A, 0x63, 0x12),
                                )
                            };
                            let bg_g = p.layout_no_wrap(
                                badge.to_string(),
                                FontId::new(10.0, FontFamily::Proportional),
                                badge_fg,
                            );
                            let badge_w = (bg_g.size().x + 12.0).max(30.0);
                            let badge_rect = Rect::from_min_size(
                                egui::pos2(star_rect.left() - 2.0 - badge_w, row.center().y - 8.0),
                                egui::vec2(badge_w, 16.0),
                            );
                            p.rect_filled(badge_rect, Rounding::same(5.0), badge_bg);
                            p.rect_stroke(
                                badge_rect,
                                Rounding::same(5.0),
                                Stroke::new(1.0_f32, badge_border),
                            );
                            p.text(
                                badge_rect.center(),
                                Align2::CENTER_CENTER,
                                badge,
                                FontId::new(10.0, FontFamily::Proportional),
                                badge_fg,
                            );

                            // Title + meta line.
                            let text_left = icon_rect.right() + 8.0;
                            let text_w = (badge_rect.left() - 6.0 - text_left).max(40.0);
                            let title_g = truncate_galley(
                                &p,
                                &e.title,
                                FontId::new(12.5, FontFamily::Proportional),
                                if selected { ACCENT_DEEP } else { TEXT_DARK },
                                text_w,
                            );
                            p.galley(
                                egui::pos2(
                                    text_left,
                                    row.top() + 9.0 - (title_g.size().y - 17.0) / 2.0,
                                ),
                                title_g,
                                if selected { ACCENT_DEEP } else { TEXT_DARK },
                            );
                            let meta_line = if e.parse_ok {
                                let base = format!("{} · {} · {} 音符", e.key, e.bpm, e.notes);
                                match e.rel_path.rsplit_once('/') {
                                    Some((dir, _)) if !dir.is_empty() => {
                                        format!("{} · {}", dir, base)
                                    }
                                    _ => base,
                                }
                            } else {
                                e.error.clone().unwrap_or_else(|| "无法解析".to_string())
                            };
                            let meta_color = if e.parse_ok {
                                TEXT_MUTED
                            } else {
                                rgb(0xB4, 0x3A, 0x3A)
                            };
                            let meta_g = truncate_galley(
                                &p,
                                &meta_line,
                                FontId::new(10.5, prop.clone()),
                                meta_color,
                                text_w,
                            );
                            p.galley(
                                egui::pos2(
                                    text_left,
                                    row.top() + 28.0 - (meta_g.size().y - 14.0) / 2.0,
                                ),
                                meta_g,
                                meta_color,
                            );

                            if star_resp.clicked() {
                                pin_rel = Some(e.rel_path.clone());
                            } else if row_resp.clicked() {
                                select_rel = Some(e.rel_path.clone());
                            }
                        }
                    });
            });
        }

        // Footer: open folder / import file.
        let foot_y = h - STATUSBAR_H - 38.0;
        let fw = (SIDEBAR_W - 20.0 - 8.0) / 2.0;
        let folder_rect = rect(10.0, foot_y, fw, 30.0);
        let import_rect = rect(10.0 + fw + 8.0, foot_y, fw, 30.0);
        if draw_button(
            ui,
            egui::Id::new("lib_open_folder"),
            folder_rect,
            "打开文件夹",
            None,
            soft_style(),
            !blocked,
            11.5,
            8.0,
        )
        .clicked()
        {
            let root = self.library.root.clone();
            let _ = std::fs::create_dir_all(&root);
            let _ = std::process::Command::new("explorer").arg(&root).spawn();
        }
        if draw_button(
            ui,
            egui::Id::new("lib_import"),
            import_rect,
            "打开文件",
            None,
            soft_style(),
            !blocked,
            11.5,
            8.0,
        )
        .clicked()
        {
            self.btn_file_clicked(&ctx);
        }

        // Apply list actions before drawing the detail pane.
        if let Some(rel) = pin_rel {
            self.toggle_pin(&rel);
        }
        if let Some(rel) = select_rel {
            self.open_sheet(&rel, true);
        }

        // ==================================================================
        // Right workspace: overview card + sheet content card
        // ==================================================================
        let mx = SIDEBAR_W + 14.0;
        let my = TOPBAR_H + 10.0;
        let mw = w - SIDEBAR_W - 28.0;
        let mh = h - TOPBAR_H - STATUSBAR_H - 20.0;

        let cur: Option<SheetMeta> = self
            .current_rel
            .as_deref()
            .and_then(|r| self.library.entry(r))
            .cloned();
        let has_selection = cur.is_some();

        let ov_rect = rect(mx, my, mw, OVERVIEW_H);
        paint_card(&p, ov_rect, 12.0, CARD, Some((BORDER, 1.0)), true);

        // Title + relative path.
        let title_area_right = ov_rect.right() - 14.0 - 426.0 - 14.0;
        if let Some(e) = cur.as_ref() {
            let title_font = FontId::new(18.0, FontFamily::Proportional);
            let max_w = (title_area_right - (ov_rect.left() + 14.0)).max(60.0);
            let g = truncate_galley(&p, &e.title, title_font, TEXT_DARK, max_w);
            p.galley(
                egui::pos2(ov_rect.left() + 14.0, ov_rect.top() + 12.0),
                g,
                TEXT_DARK,
            );
            let path_txt = format!("乐谱 / {}", e.rel_path);
            let pg2 = truncate_galley(
                &p,
                &path_txt,
                FontId::new(11.0, prop.clone()),
                TEXT_MUTED,
                (mw - 28.0).max(120.0),
            );
            p.galley(
                egui::pos2(ov_rect.left() + 14.0, ov_rect.top() + 38.0),
                pg2,
                TEXT_MUTED,
            );
        } else {
            p.text(
                egui::pos2(ov_rect.left() + 14.0, ov_rect.top() + 16.0),
                Align2::LEFT_TOP,
                "未选择乐谱",
                FontId::new(18.0, FontFamily::Proportional),
                rgb(0x9A, 0xA4, 0xB2),
            );
            p.text(
                egui::pos2(ov_rect.left() + 14.0, ov_rect.top() + 40.0),
                Align2::LEFT_TOP,
                "从左侧列表选择一份乐谱，或把谱面文件拖进窗口导入",
                FontId::new(11.0, prop.clone()),
                TEXT_MUTED,
            );
        }

        // Action buttons (right aligned): [播放] [试听] [乐器] [加密发布].
        let btn_y = ov_rect.top() + 10.0;
        let btn_h = 32.0;
        let publish_rect = Rect::from_min_size(
            egui::pos2(ov_rect.right() - 14.0 - 88.0, btn_y),
            egui::vec2(88.0, btn_h),
        );
        let inst_rect = Rect::from_min_size(
            egui::pos2(publish_rect.left() - 6.0 - 156.0, btn_y - 1.0),
            egui::vec2(156.0, btn_h + 2.0),
        );
        let listen_rect = Rect::from_min_size(
            egui::pos2(inst_rect.left() - 6.0 - 76.0, btn_y),
            egui::vec2(76.0, btn_h),
        );
        let play_rect = Rect::from_min_size(
            egui::pos2(listen_rect.left() - 6.0 - 86.0, btn_y),
            egui::vec2(86.0, btn_h),
        );

        let mut play_clicked = false;
        let mut listen_clicked = false;
        let mut publish_clicked = false;
        if !blocked {
            let (play_label, play_icon, play_style) = if self.is_btn1_playing {
                ("停止", Icon::Stop, accent_outline_style())
            } else {
                ("播放", Icon::Play, primary_style())
            };
            if draw_button(
                ui,
                egui::Id::new("main_play"),
                play_rect,
                play_label,
                Some(play_icon),
                play_style,
                has_selection,
                13.0,
                9.0,
            )
            .clicked()
            {
                play_clicked = true;
            }
            let (listen_label, listen_icon) = if self.is_btn2_playing {
                ("停止", Icon::Stop)
            } else {
                ("试听", Icon::Sound)
            };
            if draw_button(
                ui,
                egui::Id::new("main_listen"),
                listen_rect,
                listen_label,
                Some(listen_icon),
                teal_outline_style(),
                has_selection && self.midi_device,
                13.0,
                9.0,
            )
            .clicked()
            {
                listen_clicked = true;
            }
            if draw_button(
                ui,
                egui::Id::new("main_publish"),
                publish_rect,
                "加密发布",
                Some(Icon::Lock),
                green_outline_style(),
                has_selection && self.sheet_mode == SheetMode::Normal,
                12.0,
                9.0,
            )
            .clicked()
            {
                publish_clicked = true;
            }
        } else {
            let _ = draw_button(
                ui,
                egui::Id::new("main_play"),
                play_rect,
                "播放",
                Some(Icon::Play),
                primary_style(),
                false,
                13.0,
                9.0,
            );
            let _ = draw_button(
                ui,
                egui::Id::new("main_listen"),
                listen_rect,
                "试听",
                Some(Icon::Sound),
                teal_outline_style(),
                false,
                13.0,
                9.0,
            );
            let _ = draw_button(
                ui,
                egui::Id::new("main_publish"),
                publish_rect,
                "加密发布",
                Some(Icon::Lock),
                green_outline_style(),
                false,
                12.0,
                9.0,
            );
        }

        // Instrument selector.
        let inst_raw = midi_data()
            .instruments
            .get(self.instrument as usize)
            .cloned()
            .unwrap_or_default();
        let inst_selected = instrument_label(self.instrument as usize, &inst_raw);
        let inst_enabled = !blocked && has_selection && !self.is_btn2_playing;
        let mut inst_changed = false;
        let inst_list = midi_data().instruments.clone();
        ui.scope_builder(egui::UiBuilder::new().max_rect(inst_rect), |ui| {
            ui.style_mut().spacing.combo_width = 156.0;
            ui.style_mut().spacing.interact_size.y = 32.0;
            ui.style_mut().override_font_id = Some(FontId::new(12.0, prop.clone()));
            ui.add_enabled_ui(inst_enabled, |ui| {
                egui::ComboBox::from_id_salt("main_instrument")
                    .width(154.0)
                    .height(260.0)
                    .selected_text(inst_selected)
                    .show_ui(ui, |ui| {
                        let count = inst_list.len();
                        let current = self.instrument as usize;
                        for i in 0..count {
                            let label = instrument_label(i, &inst_list[i]);
                            if ui.selectable_label(current == i, label).clicked() {
                                self.instrument = i as u8;
                                self.settings.instrument = i as i32;
                                inst_changed = true;
                            }
                        }
                    });
            });
        });
        if inst_changed {
            let mut ini = IniFile::load(&self.ini_path);
            ini.set("update", "inst", &self.instrument.to_string());
            let _ = ini.save(&self.ini_path);
            self.resolve();
        }

        // Six stat tiles.
        let tile_y = ov_rect.top() + 60.0;
        let tile_h = 46.0;
        let tile_gap = 8.0;
        let tile_w = (mw - 28.0 - tile_gap * 5.0) / 6.0;
        let (key_txt, bpm_txt, beats_txt, notes_txt, fit_txt, fit_col, status_txt, status_col) =
            if let Some(e) = cur.as_ref() {
                let fit_col = if !e.parse_ok {
                    rgb(0xB4, 0x3A, 0x3A)
                } else if e.fit_full {
                    GREEN_DEEP
                } else {
                    rgb(0x9A, 0x63, 0x12)
                };
                let (st_txt, st_col) = if self.sheet_mode == SheetMode::Cipher {
                    ("只读".to_string(), rgb(0x9A, 0x63, 0x12))
                } else if self.dirty {
                    ("未保存".to_string(), rgb(0xC2, 0x7A, 0x12))
                } else {
                    ("已保存".to_string(), GREEN_DEEP)
                };
                (
                    e.key.clone(),
                    e.bpm.clone(),
                    e.beats.clone(),
                    e.notes.clone(),
                    if e.parse_ok {
                        e.fit_pct.clone()
                    } else {
                        "—".to_string()
                    },
                    fit_col,
                    st_txt,
                    st_col,
                )
            } else {
                (
                    "—".to_string(),
                    "—".to_string(),
                    "—".to_string(),
                    "—".to_string(),
                    "—".to_string(),
                    TEXT_MUTED,
                    "—".to_string(),
                    TEXT_MUTED,
                )
            };
        let tiles: [(&str, &str, Color32); 6] = [
            ("调号", &key_txt, TEXT_DARK),
            ("速度", &bpm_txt, TEXT_DARK),
            ("拍数", &beats_txt, TEXT_DARK),
            ("音符", &notes_txt, TEXT_DARK),
            ("适配游戏", &fit_txt, fit_col),
            ("文件状态", &status_txt, status_col),
        ];
        let tile_accents = [
            ACCENT,
            TEAL,
            rgb(0x6C, 0x7B, 0xD9),
            rgb(0xD9, 0x9A, 0x3A),
            fit_col,
            rgb(0x94, 0xA0, 0xB0),
        ];
        for (i, (label, value, color)) in tiles.iter().enumerate() {
            let tr = Rect::from_min_size(
                egui::pos2(
                    ov_rect.left() + 14.0 + i as f32 * (tile_w + tile_gap),
                    tile_y,
                ),
                egui::vec2(tile_w, tile_h),
            );
            p.rect_filled(tr, Rounding::same(8.0), rgb(0xFA, 0xFB, 0xFD));
            p.rect_stroke(
                tr,
                Rounding::same(8.0),
                Stroke::new(1.0_f32, rgb(0xEA, 0xEE, 0xF3)),
            );
            p.rect_filled(
                Rect::from_min_size(
                    egui::pos2(tr.left() + 8.0, tr.top() + 9.0),
                    egui::vec2(3.0, 14.0),
                ),
                Rounding::same(1.5),
                tile_accents[i],
            );
            p.text(
                egui::pos2(tr.left() + 16.0, tr.top() + 6.0),
                Align2::LEFT_TOP,
                *label,
                FontId::new(10.5, prop.clone()),
                TEXT_MUTED,
            );
            let vg = truncate_galley(
                &p,
                value,
                FontId::new(13.5, FontFamily::Proportional),
                *color,
                tile_w - 24.0,
            );
            p.galley(egui::pos2(tr.left() + 16.0, tr.top() + 23.0), vg, *color);
        }

        // ---- sheet content card -----------------------------------------
        let ed_rect = rect(mx, my + OVERVIEW_H + 10.0, mw, mh - OVERVIEW_H - 10.0);
        paint_card(&p, ed_rect, 12.0, CARD, Some((BORDER, 1.0)), true);
        let head_y = ed_rect.top() + 12.0;
        p.text(
            egui::pos2(ed_rect.left() + 14.0, head_y + 5.0),
            Align2::LEFT_TOP,
            "谱面内容",
            FontId::new(12.5, FontFamily::Proportional),
            rgb(0x7C, 0x87, 0x98),
        );

        // Small status pill next to the header.
        if has_selection {
            let (tag, tag_bg, tag_border, tag_fg) = if self.sheet_mode == SheetMode::Cipher {
                (
                    "只读 · 加密",
                    rgb(0xFF, 0xF6, 0xDF),
                    rgb(0xF0, 0xD9, 0xA6),
                    rgb(0x92, 0x6B, 0x1E),
                )
            } else if self.dirty {
                (
                    "未保存",
                    rgb(0xFF, 0xF4, 0xE3),
                    rgb(0xF3, 0xD9, 0xB0),
                    rgb(0x9A, 0x63, 0x12),
                )
            } else {
                (
                    "与文件同步",
                    rgb(0xEC, 0xF8, 0xF1),
                    rgb(0xBF, 0xE4, 0xD0),
                    GREEN_DEEP,
                )
            };
            let tg = p.layout_no_wrap(
                tag.to_string(),
                FontId::new(10.0, FontFamily::Proportional),
                tag_fg,
            );
            let tag_rect = Rect::from_min_size(
                egui::pos2(ed_rect.left() + 14.0 + 58.0, head_y + 2.0),
                egui::vec2(tg.size().x + 14.0, 19.0),
            );
            p.rect_filled(tag_rect, Rounding::same(9.5), tag_bg);
            p.rect_stroke(
                tag_rect,
                Rounding::same(9.5),
                Stroke::new(1.0_f32, tag_border),
            );
            p.text(
                tag_rect.center(),
                Align2::CENTER_CENTER,
                tag,
                FontId::new(10.0, FontFamily::Proportional),
                tag_fg,
            );
        }

        // Header buttons: [编辑/完成] [保存] [打开文件]
        let mini_h = 26.0;
        let mut bx = ed_rect.right() - 14.0;
        let open_btn_rect =
            Rect::from_min_size(egui::pos2(bx - 66.0, head_y), egui::vec2(66.0, mini_h));
        bx -= 66.0 + 6.0;
        let save_btn_rect =
            Rect::from_min_size(egui::pos2(bx - 48.0, head_y), egui::vec2(48.0, mini_h));
        bx -= 48.0 + 6.0;
        let edit_btn_rect =
            Rect::from_min_size(egui::pos2(bx - 48.0, head_y), egui::vec2(48.0, mini_h));
        let mut edit_toggle = false;
        let mut save_clicked = false;
        let mut open_file_clicked = false;
        if draw_button(
            ui,
            egui::Id::new("sheet_open_file"),
            open_btn_rect,
            "打开文件",
            None,
            soft_style(),
            !blocked,
            11.0,
            7.0,
        )
        .clicked()
        {
            open_file_clicked = true;
        }
        if has_selection && self.sheet_mode == SheetMode::Normal {
            if draw_button(
                ui,
                egui::Id::new("sheet_save"),
                save_btn_rect,
                "保存",
                None,
                if self.dirty {
                    primary_style()
                } else {
                    soft_style()
                },
                !blocked && self.dirty,
                11.5,
                7.0,
            )
            .clicked()
            {
                save_clicked = true;
            }
            if draw_button(
                ui,
                egui::Id::new("sheet_edit_toggle"),
                edit_btn_rect,
                if self.editing { "完成" } else { "编辑" },
                None,
                if self.editing {
                    accent_outline_style()
                } else {
                    soft_style()
                },
                !blocked,
                11.5,
                7.0,
            )
            .clicked()
            {
                edit_toggle = true;
            }
        }

        // Content area (preview / editor).
        let content_rect = Rect::from_min_max(
            egui::pos2(ed_rect.left() + 14.0, head_y + 34.0),
            egui::pos2(ed_rect.right() - 14.0, ed_rect.bottom() - 10.0),
        );
        let cipher = self.sheet_mode == SheetMode::Cipher;
        let editable = !blocked && !cipher && self.editing;
        // Separate undo/cursor state per sheet so Ctrl+Z never drags text from
        // a previously opened sheet into this one.
        let editor_id =
            egui::Id::new(("sheet_editor", self.current_rel.clone().unwrap_or_default()));
        // Inset surface behind the score text so the editor/preview reads as
        // a real page instead of floating directly on the white card.
        let editor_rect = content_rect.shrink2(egui::vec2(12.0, 9.0));
        if has_selection {
            p.rect_filled(
                content_rect,
                Rounding::same(10.0),
                if editable {
                    Color32::WHITE
                } else {
                    rgb(0xF8, 0xFA, 0xFC)
                },
            );
            p.rect_stroke(
                content_rect,
                Rounding::same(10.0),
                Stroke::new(
                    1.0_f32,
                    if editable {
                        rgb(0xF2, 0xC8, 0xD6)
                    } else {
                        rgb(0xE8, 0xEC, 0xF2)
                    },
                ),
            );
        }
        let mut content_changed = false;
        if !has_selection {
            // Empty state box.
            p.rect_filled(content_rect, Rounding::same(10.0), rgb(0xF9, 0xFA, 0xFC));
            p.rect_stroke(
                content_rect,
                Rounding::same(10.0),
                Stroke::new(1.0_f32, rgb(0xE6, 0xEA, 0xF0)),
            );
            let cx = content_rect.center().x;
            let cy = content_rect.center().y;
            if let Some(id) = icon_id {
                p.image(
                    id,
                    Rect::from_center_size(egui::pos2(cx, cy - 84.0), egui::vec2(56.0, 56.0)),
                    Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            } else {
                p.text(
                    egui::pos2(cx, cy - 72.0),
                    Align2::CENTER_CENTER,
                    "♪",
                    FontId::new(32.0, prop.clone()),
                    rgb(0xC9, 0xD1, 0xDC),
                );
            }
            p.text(
                egui::pos2(cx, cy - 34.0),
                Align2::CENTER_CENTER,
                "乐谱文件夹里还没有谱面",
                FontId::new(15.0, FontFamily::Proportional),
                TEXT_BODY,
            );
            p.text(
                egui::pos2(cx, cy - 10.0),
                Align2::CENTER_CENTER,
                "把 .txt / .dms 谱面拖进窗口，或点击下方按钮导入",
                FontId::new(12.0, prop.clone()),
                TEXT_MUTED,
            );
            p.text(
                egui::pos2(cx, cy + 8.0),
                Align2::CENTER_CENTER,
                format!("乐谱会自动保存到：{}", self.library.root.display()),
                FontId::new(11.5, prop.clone()),
                rgb(0x9A, 0xA4, 0xB2),
            );
            let empty_btn =
                Rect::from_center_size(egui::pos2(cx, cy + 50.0), egui::vec2(150.0, 32.0));
            if draw_button(
                ui,
                egui::Id::new("empty_import"),
                empty_btn,
                "打开文件导入",
                None,
                accent_outline_style(),
                !blocked,
                12.0,
                9.0,
            )
            .clicked()
            {
                open_file_clicked = true;
            }
        } else {
            ui.scope_builder(egui::UiBuilder::new().max_rect(editor_rect), |ui| {
                ui.set_clip_rect(editor_rect);
                ui.style_mut().visuals.selection.bg_fill = Color32::from_rgb(0xE8, 0xF0, 0xFE);
                ui.style_mut().visuals.selection.stroke = Stroke::new(1.0_f32, TEXT_DARK);
                egui::ScrollArea::vertical()
                    .id_salt("sheet_editor_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let te = egui::TextEdit::multiline(&mut self.plain_content)
                            .id(editor_id)
                            .font(FontId::new(13.0, FontFamily::Monospace))
                            .text_color(if cipher {
                                rgb(0x5B, 0x66, 0x77)
                            } else {
                                TEXT_DARK
                            })
                            .hint_text(
                                egui::RichText::new("此谱面为空，点击「编辑」后可在此输入简谱…")
                                    .size(12.5)
                                    .color(rgb(0xA9, 0xB2, 0xBF)),
                            )
                            .frame(false)
                            .desired_width(f32::INFINITY)
                            .interactive(editable);
                        let resp = ui.add(te);
                        if resp.changed() {
                            content_changed = true;
                        }
                    });
            });
        }
        if content_changed {
            self.dirty = true;
            self.resolve();
        }
        if edit_toggle {
            if self.editing {
                self.editing = false;
            } else if has_selection && self.sheet_mode == SheetMode::Normal {
                self.editing = true;
            }
        }
        if save_clicked && self.save_current_sheet() {
            self.request_rescan(&ctx);
        }
        if open_file_clicked {
            self.btn_file_clicked(&ctx);
        }

        // ==================================================================
        // Bottom status bar (28 px)
        // ==================================================================
        let bar_rect = rect(0.0, h - STATUSBAR_H, w, STATUSBAR_H);
        let bar_rounding = Rounding {
            nw: 0.0,
            ne: 0.0,
            sw: WIN_RADIUS,
            se: WIN_RADIUS,
        };
        p.rect_filled(bar_rect, bar_rounding, rgb(0xFB, 0xFC, 0xFE));
        p.line_segment(
            [
                egui::pos2(bar_rect.left(), bar_rect.top()),
                egui::pos2(bar_rect.right(), bar_rect.top()),
            ],
            Stroke::new(1.0_f32, rgb(0xE3, 0xE7, 0xED)),
        );
        let bcy = bar_rect.center().y;
        let left_txt = if has_selection {
            if self.status_text.is_empty() {
                "—"
            } else {
                self.status_text.as_str()
            }
        } else {
            "尚未选择乐谱"
        };
        let lg = truncate_galley(
            &p,
            left_txt,
            FontId::new(11.0, prop.clone()),
            TEXT_MUTED,
            240.0,
        );
        p.galley(
            egui::pos2(sx + 16.0, bcy - lg.size().y / 2.0),
            lg,
            TEXT_MUTED,
        );

        let mid_raw = midi_data()
            .instruments
            .get(self.instrument as usize)
            .cloned()
            .unwrap_or_default();
        let mid_txt = format!(
            "{} · 乐器 {}",
            self.mode_description(),
            instrument_label(self.instrument as usize, &mid_raw)
        );
        let midg = truncate_galley(
            &p,
            &mid_txt,
            FontId::new(11.0, prop.clone()),
            rgb(0x6B, 0x76, 0x86),
            330.0,
        );
        p.galley(
            egui::pos2(sx + 280.0, bcy - midg.size().y / 2.0),
            midg,
            rgb(0x6B, 0x76, 0x86),
        );

        let (state_txt, state_color) = if self.is_btn1_playing {
            if self.player.is_paused() {
                ("已暂停", rgb(0xD9, 0x8A, 0x1F))
            } else {
                ("演奏中", ACCENT)
            }
        } else if self.is_btn2_playing {
            ("试听中", TEAL)
        } else {
            ("待机", rgb(0x9A, 0xA4, 0xB2))
        };
        let sg = p.layout_no_wrap(
            state_txt.to_string(),
            FontId::new(11.5, FontFamily::Proportional),
            state_color,
        );
        let state_x = bar_rect.right() - 16.0 - sg.size().x;
        p.galley(
            egui::pos2(state_x, bcy - sg.size().y / 2.0),
            sg,
            state_color,
        );
        p.circle_filled(egui::pos2(state_x - 9.0, bcy), 3.5, state_color);
        let keys_g = p.layout_no_wrap(
            "F8 停止   F9 开始   F10 暂停".to_string(),
            FontId::new(11.0, prop.clone()),
            TEXT_MUTED,
        );
        let kx = state_x - 9.0 - 10.0 - keys_g.size().x;
        p.galley(
            egui::pos2(kx, bcy - keys_g.size().y / 2.0),
            keys_g,
            TEXT_MUTED,
        );

        // Crisp 1px outline around the rounded window body.
        p.rect_stroke(
            screen,
            Rounding::same(WIN_RADIUS),
            Stroke::new(
                1.0_f32,
                Color32::from_rgba_unmultiplied(0x1F, 0x29, 0x37, 26),
            ),
        );

        // ---- deferred actions -------------------------------------------
        if pin_toggle {
            self.always_on_top = !self.always_on_top;
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(if self.always_on_top {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            }));
        }
        if publish_clicked {
            self.btn_publish_clicked(&ctx);
        } else if play_clicked {
            self.btn_play_clicked();
        } else if listen_clicked {
            self.btn_listen_clicked();
        }
        if settings_clicked {
            self.open_setup();
        }
        if win_min {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        if win_close {
            match close_action(self.tray.is_some(), self.settings.close_to_tray) {
                CloseAction::HideToTray => self.hide_to_tray(&ctx),
                CloseAction::Exit => {
                    self.quitting = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // Setup modal
    // ------------------------------------------------------------------

    fn ui_setup(&mut self, ctx: &egui::Context) {
        if !self.setup_open {
            return;
        }
        let icon_id = self.icon_tex.as_ref().map(|t| t.id());
        let form = &mut self.setup_form;
        let (save, cancel) = modal_card(ctx, "setup_modal", egui::vec2(580.0, 560.0), |ui| {
            let r = ui.max_rect();
            let p = ui.painter().clone();
            let prop = FontFamily::Proportional;
            let l = r.left();
            let rr = r.right();
            let cw = r.width();

            // ---- header -------------------------------------------------
            let icon_rect = Rect::from_min_size(egui::pos2(l, r.top()), egui::vec2(38.0, 38.0));
            if let Some(id) = icon_id {
                p.image(
                    id,
                    icon_rect,
                    Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            } else {
                p.rect_filled(icon_rect, Rounding::same(10.0), ACCENT);
                p.text(
                    icon_rect.center(),
                    Align2::CENTER_CENTER,
                    "♪",
                    FontId::new(20.0, prop.clone()),
                    Color32::WHITE,
                );
            }
            p.text(
                egui::pos2(l + 48.0, r.top() - 1.0),
                Align2::LEFT_TOP,
                "设置",
                FontId::new(20.0, FontFamily::Proportional),
                TEXT_DARK,
            );
            p.text(
                egui::pos2(l + 48.0, r.top() + 26.0),
                Align2::LEFT_TOP,
                "调整界面与运行偏好，保存后立即生效",
                FontId::new(11.5, prop.clone()),
                TEXT_MUTED,
            );
            let close_rect = Rect::from_center_size(
                egui::pos2(rr - 12.0, r.top() + 14.0),
                egui::vec2(26.0, 26.0),
            );
            let close_clicked = draw_window_button(ui, close_rect, "setup_close_x", true).clicked();

            let hdr_line = r.top() + 48.0;
            p.line_segment(
                [egui::pos2(l, hdr_line), egui::pos2(rr, hdr_line)],
                Stroke::new(1.0_f32, rgb(0xEC, 0xEF, 0xF4)),
            );

            let section_label = |y: f32, title: &str| {
                p.rect_filled(
                    Rect::from_min_size(egui::pos2(l, y + 2.0), egui::vec2(3.0, 12.0)),
                    Rounding::same(1.5),
                    ACCENT,
                );
                p.text(
                    egui::pos2(l + 10.0, y + 8.0),
                    Align2::LEFT_CENTER,
                    title,
                    FontId::new(12.0, FontFamily::Proportional),
                    rgb(0x6B, 0x76, 0x86),
                );
            };

            // =============================================================
            // 运行与更新
            // =============================================================
            let mut y = r.top() + 60.0;
            section_label(y, "运行与更新");
            y += 24.0;

            // ---- option rows: one shared card style for every option --------
            let row_h = SETTING_ROW_H;
            let row_gap = SETTING_ROW_GAP;
            let seg_w = 236.0;

            // 日志级别：分段选择器
            let row = Rect::from_min_size(egui::pos2(l, y), egui::vec2(cw, row_h));
            paint_setting_row(&p, row, ui.rect_contains_pointer(row), false);
            paint_setting_labels(&p, row, "日志级别", "数值越大日志越详细");
            let log = form.log_level.clamp(0, 3) as usize;
            let log_names = ["精简", "标准", "详细", "全部"];
            let seg = Rect::from_min_size(
                egui::pos2(row.right() - 14.0 - seg_w, row.center().y - 15.0),
                egui::vec2(seg_w, 30.0),
            );
            if let Some(i) = draw_segmented(ui, &p, "setup_log", seg, &log_names, Some(log)) {
                form.log_level = i as i32;
            }
            y += row_h + row_gap;

            // 关闭行为：二选一分段选择器
            let row = Rect::from_min_size(egui::pos2(l, y), egui::vec2(cw, row_h));
            paint_setting_row(&p, row, ui.rect_contains_pointer(row), false);
            paint_setting_labels(&p, row, "关闭主窗口时", "点击右上角关闭按钮后的处理方式");
            let close_names = ["最小化到托盘", "直接退出程序"];
            let seg = Rect::from_min_size(
                egui::pos2(row.right() - 14.0 - seg_w, row.center().y - 15.0),
                egui::vec2(seg_w, 30.0),
            );
            let close_sel = if form.close_to_tray { 0 } else { 1 };
            if let Some(i) = draw_segmented(
                ui,
                &p,
                "setup_close_mode",
                seg,
                &close_names,
                Some(close_sel),
            ) {
                form.close_to_tray = i == 0;
            }
            y += row_h + row_gap;

            // 开关选项：与上方选择项同一套行卡片样式
            let toggles: [(&str, &str, &mut bool); 4] = [
                (
                    "自动更新",
                    "每日从 GitHub Releases 检查新版本",
                    &mut form.auto_update,
                ),
                (
                    "全局模式",
                    "F9 启动后切到其他窗口仍继续演奏",
                    &mut form.global_mode,
                ),
                (
                    "非管理员模式",
                    "不请求管理员权限，此模式下无法演奏",
                    &mut form.non_admin,
                ),
                (
                    "启动音效",
                    "打开软件时播放一次提示音效",
                    &mut form.startup_music,
                ),
            ];
            for (i, (title, desc, val)) in toggles.into_iter().enumerate() {
                let row = Rect::from_min_size(egui::pos2(l, y), egui::vec2(cw, row_h));
                let resp = ui
                    .interact(
                        row,
                        egui::Id::new(("setup_toggle", i)),
                        egui::Sense::click(),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if resp.clicked() {
                    *val = !*val;
                }
                let on = *val;
                let hov = resp.hovered();
                paint_setting_row(&p, row, hov, on);
                paint_setting_labels(&p, row, title, desc);
                let sw = Rect::from_min_size(
                    egui::pos2(row.right() - 16.0 - 36.0, row.center().y - 10.0),
                    egui::vec2(36.0, 20.0),
                );
                draw_switch(&p, sw, on, true, hov);
                y += row_h + row_gap;
            }

            if form.non_admin {
                let note = Rect::from_min_size(egui::pos2(l, y), egui::vec2(cw, 28.0));
                p.rect_filled(note, Rounding::same(8.0), rgb(0xFF, 0xF4, 0xE3));
                p.rect_stroke(
                    note,
                    Rounding::same(8.0),
                    Stroke::new(1.0_f32, rgb(0xF3, 0xD9, 0xB0)),
                );
                p.text(
                    egui::pos2(note.left() + 12.0, note.center().y),
                    Align2::LEFT_CENTER,
                    "提示：非管理员模式需重启软件后生效，且无法自动演奏",
                    FontId::new(11.2, prop.clone()),
                    rgb(0x9A, 0x63, 0x12),
                );
            }

            // ---- footer -------------------------------------------------
            let footer_line = r.bottom() - 56.0;
            p.line_segment(
                [egui::pos2(l, footer_line), egui::pos2(rr, footer_line)],
                Stroke::new(1.0_f32, rgb(0xEE, 0xF1, 0xF5)),
            );
            let btn_top = r.bottom() - 42.0;
            let btn_h = 34.0;
            p.text(
                egui::pos2(l, btn_top + btn_h / 2.0),
                Align2::LEFT_CENTER,
                "修改保存后立即生效",
                FontId::new(11.0, prop.clone()),
                TEXT_MUTED,
            );
            let save_rect =
                Rect::from_min_size(egui::pos2(rr - 96.0, btn_top), egui::vec2(96.0, btn_h));
            let cancel_rect = Rect::from_min_size(
                egui::pos2(save_rect.left() - 10.0 - 78.0, btn_top),
                egui::vec2(78.0, btn_h),
            );
            let mut save = false;
            let mut cancel = false;
            if draw_button(
                ui,
                egui::Id::new("setup_save"),
                save_rect,
                "保存设置",
                None,
                primary_style(),
                true,
                13.0,
                9.0,
            )
            .clicked()
            {
                save = true;
            }
            if draw_button(
                ui,
                egui::Id::new("setup_cancel"),
                cancel_rect,
                "取消",
                None,
                secondary_style(),
                true,
                13.0,
                9.0,
            )
            .clicked()
            {
                cancel = true;
            }
            (save, cancel || close_clicked)
        });
        if save {
            self.save_setup(ctx);
        } else if cancel {
            self.setup_open = false;
        }
    }

    // ------------------------------------------------------------------
    // Message / update dialog
    // ------------------------------------------------------------------

    fn ui_dialog(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.dialog.clone() else {
            return;
        };
        let text_w = 332.0f32;
        let mut lines = 0usize;
        for l in dialog.text.lines() {
            if l.is_empty() {
                lines += 1;
                continue;
            }
            let est: f32 = l
                .chars()
                .map(|c| if c.is_ascii() { 7.8 } else { 14.6 })
                .sum();
            lines += ((est / text_w).ceil() as usize).max(1);
        }
        let card_h = 24.0 + 28.0 + 10.0 + lines as f32 * 22.5 + 18.0 + 36.0 + 22.0;
        let card_size = egui::vec2(380.0, card_h.max(168.0));
        let primary_label = match &dialog.action {
            Some(DialogAction::RestartUpdater) => "立即重启",
            _ if dialog.yes_no => "立即下载",
            _ => "确定",
        };
        let mut primary_clicked = false;
        let mut secondary_clicked = false;
        modal_card(ctx, "dialog_modal", card_size, |ui| {
            let r = ui.max_rect();
            let p = ui.painter().clone();
            let prop = FontFamily::Proportional;
            p.text(
                egui::pos2(r.left(), r.top() + 2.0),
                Align2::LEFT_TOP,
                &dialog.title,
                FontId::new(18.0, FontFamily::Proportional),
                TEXT_DARK,
            );
            let msg_rect = Rect::from_min_size(
                egui::pos2(r.left(), r.top() + 36.0),
                egui::vec2(r.width(), r.height() - 36.0 - 46.0),
            );
            ui.scope_builder(egui::UiBuilder::new().max_rect(msg_rect), |ui| {
                ui.style_mut().override_font_id = Some(FontId::new(14.5, prop.clone()));
                ui.style_mut().visuals.override_text_color = Some(TEXT_BODY);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(&dialog.text)
                            .size(14.5)
                            .color(TEXT_BODY),
                    )
                    .wrap(),
                );
            });

            let by = r.bottom() - 36.0;
            let pw = 96.0f32;
            let primary_rect =
                Rect::from_min_size(egui::pos2(r.right() - pw, by), egui::vec2(pw, 36.0));
            if dialog.yes_no {
                let sw = 76.0f32;
                let secondary_rect = Rect::from_min_size(
                    egui::pos2(r.right() - pw - 10.0 - sw, by),
                    egui::vec2(sw, 36.0),
                );
                if draw_button(
                    ui,
                    egui::Id::new("dialog_secondary"),
                    secondary_rect,
                    "暂不",
                    None,
                    secondary_style(),
                    true,
                    14.0,
                    8.0,
                )
                .clicked()
                {
                    secondary_clicked = true;
                }
            }
            if draw_button(
                ui,
                egui::Id::new("dialog_primary"),
                primary_rect,
                primary_label,
                None,
                primary_style(),
                true,
                14.0,
                8.0,
            )
            .clicked()
            {
                primary_clicked = true;
            }
        });
        if primary_clicked {
            self.dialog = None;
            if let Some(act) = dialog.action.clone() {
                match act {
                    DialogAction::DownloadUpdate { source } => {
                        update::download_in_background(
                            source,
                            self.ini_path.clone(),
                            self.update_tx.clone(),
                        );
                    }
                    DialogAction::RestartUpdater => {
                        // Restarting for an update must really exit, not hide.
                        self.quitting = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            }
        } else if secondary_clicked {
            self.dialog = None;
        }
    }
}

impl eframe::App for AssistantApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Remember our HWND once the window exists so tray events / the wake
        // thread can post WM_PAINT to us while hidden.
        if MAIN_HWND.load(Ordering::Relaxed) == 0 {
            if let Some(hwnd) = win::find_own_main_window() {
                MAIN_HWND.store(hwnd, Ordering::SeqCst);
            }
        }
        // Reconcile the hidden flag with real window visibility. If something
        // outside `show_window` surfaced the window (e.g. a second launch's
        // fallback path or the Windows shell), the tray item must switch back
        // to "隐藏到托盘" instead of offering "显示主窗口".
        if self.hidden_to_tray {
            let hwnd = MAIN_HWND.load(Ordering::SeqCst);
            if hwnd != 0 && unsafe { win::IsWindowVisible(hwnd) != 0 } {
                self.hidden_to_tray = false;
                HIDDEN_TO_TRAY.store(false, Ordering::SeqCst);
            }
        }
        // Alt+F4 / taskbar close: follow the saved close preference ("最小化到
        // 托盘" hides, "直接退出" quits). Tray "退出" and an updater restart set
        // `quitting` first and always bypass the preference.
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting {
            match close_action(self.tray.is_some(), self.settings.close_to_tray) {
                CloseAction::HideToTray => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                    self.hide_to_tray(ctx);
                }
                CloseAction::Exit => {
                    self.quitting = true;
                }
            }
        }
        self.poll_channels(ctx);
        self.handle_dropped_files(ctx);
        self.poll_library(ctx);

        // Refresh the folder when the window regains focus (the user may have
        // added or edited sheets in Explorer).
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        if focused && !self.was_focused {
            self.request_rescan(ctx);
        }
        self.was_focused = focused;

        // Ctrl+S saves the current editable sheet.
        if self.sheet_mode == SheetMode::Normal
            && self.current_path.is_some()
            && self.dirty
            && ctx.input(|i| i.key_pressed(egui::Key::S) && i.modifiers.command)
            && self.save_current_sheet()
        {
            self.request_rescan(ctx);
        }

        let origin = ctx.screen_rect().min;
        let blocked = self.dialog.is_some() || self.setup_open;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(Color32::TRANSPARENT)
                    .inner_margin(egui::Margin::same(WIN_SHADOW_PAD)),
            )
            .show(ctx, |ui| {
                // Soft drop shadow painted behind the rounded window body.
                // The surrounding margin is transparent (see `clear_color`),
                // so the shadow composites over the desktop.
                let body = ui.max_rect();
                let shadow = egui::epaint::Shadow {
                    offset: egui::vec2(0.0, WIN_SHADOW_OFFSET_Y),
                    blur: WIN_SHADOW_BLUR,
                    spread: 0.0,
                    color: Color32::from_black_alpha(80),
                };
                ui.painter()
                    .add(shadow.as_shape(body, Rounding::same(WIN_RADIUS)));
                self.ui_main(ui, origin, blocked);
            });

        self.ui_setup(ctx);
        self.ui_dialog(ctx);
        self.sync_tray();

        // While hidden, never ask eframe to repaint: winit uses
        // RedrawWindow(RDW_INTERNALPAINT) on Windows, which a hidden window
        // never turns into WM_PAINT, so eframe's timer would spin at 100% CPU
        // without ever calling update(). Tray events and the wake thread post
        // WM_PAINT explicitly instead.
        if !self.hidden_to_tray {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // Fully transparent framebuffer: the rounded body + shadow are painted
        // by egui, and the margin around them shows the desktop behind.
        [0.0, 0.0, 0.0, 0.0]
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.shutdown();
    }
}

// ---------------------------------------------------------------------------
// Painting helpers
// ---------------------------------------------------------------------------

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

/// Vertical top→bottom gradient clipped to a rounded rectangle. The first
/// and last `radius` pixels use solid bands with rounded corners (where the
/// gradient barely varies), and the middle is filled with fine strips.
fn paint_gradient_rounded(
    p: &egui::Painter,
    rect: Rect,
    radius: f32,
    top: Color32,
    bottom: Color32,
) {
    let r = radius
        .min(rect.width() / 2.0)
        .min(rect.height() / 2.0)
        .max(0.0);
    if r <= 0.0 {
        paint_gradient(p, rect, top, bottom);
        return;
    }
    let h = rect.height().max(1.0);
    // Top rounded band.
    let top_band = Rect::from_min_size(rect.min, egui::vec2(rect.width(), r));
    p.rect_filled(
        top_band,
        Rounding {
            nw: r,
            ne: r,
            sw: 0.0,
            se: 0.0,
        },
        top,
    );
    // Bottom rounded band.
    let bot_band = Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - r), rect.max);
    p.rect_filled(
        bot_band,
        Rounding {
            nw: 0.0,
            ne: 0.0,
            sw: r,
            se: r,
        },
        bottom,
    );
    // Middle strips (square edges).
    let mid_top = rect.top() + r;
    let mid_h = (h - 2.0 * r).max(0.0);
    let steps = 64;
    let step_h = mid_h / steps as f32;
    for i in 0..steps {
        let t = (r + (i as f32 + 0.5) * step_h) / h;
        let c = lerp_color(top, bottom, t.clamp(0.0, 1.0));
        let rr = Rect::from_min_size(
            egui::pos2(rect.left(), mid_top + i as f32 * step_h),
            egui::vec2(rect.width(), step_h + 0.6),
        );
        p.rect_filled(rr, 0.0, c);
    }
}

fn paint_gradient(p: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    let steps = 64;
    let h = rect.height() / steps as f32;
    for i in 0..steps {
        let t = i as f32 / (steps - 1) as f32;
        let c = lerp_color(top, bottom, t);
        let r = Rect::from_min_size(
            egui::pos2(rect.left(), rect.top() + i as f32 * h),
            egui::vec2(rect.width(), h + 0.6),
        );
        p.rect_filled(r, 0.0, c);
    }
}

fn paint_card(
    p: &egui::Painter,
    rect: Rect,
    rounding: f32,
    fill: Color32,
    border: Option<(Color32, f32)>,
    shadow: bool,
) {
    if shadow {
        for (dy, alpha) in [(1.5f32, 9u8), (3.5, 7), (6.5, 4)] {
            let r = Rect::from_min_max(
                egui::pos2(rect.left(), rect.top() + dy),
                egui::pos2(rect.right(), rect.bottom() + dy),
            );
            p.rect_filled(
                r,
                Rounding::same(rounding),
                Color32::from_black_alpha(alpha),
            );
        }
    }
    p.rect_filled(rect, Rounding::same(rounding), fill);
    if let Some((bc, bw)) = border {
        p.rect_stroke(rect, Rounding::same(rounding), Stroke::new(bw, bc));
    }
}

fn paint_icon(p: &egui::Painter, icon: Icon, c: Pos2, color: Color32) {
    let line = |pts: &[Pos2], w: f32| {
        p.add(egui::Shape::line(pts.to_vec(), Stroke::new(w, color)));
    };
    match icon {
        Icon::Play => {
            p.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(c.x - 4.5, c.y - 8.0),
                    egui::pos2(c.x - 4.5, c.y + 8.0),
                    egui::pos2(c.x + 8.5, c.y),
                ],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Stop => {
            p.rect_filled(
                Rect::from_center_size(c, egui::vec2(13.0, 13.0)),
                Rounding::same(3.0),
                color,
            );
        }
        Icon::Sound => {
            p.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(c.x - 10.0, c.y - 3.5),
                    egui::pos2(c.x - 5.5, c.y - 3.5),
                    egui::pos2(c.x - 0.5, c.y - 8.0),
                    egui::pos2(c.x - 0.5, c.y + 8.0),
                    egui::pos2(c.x - 5.5, c.y + 3.5),
                    egui::pos2(c.x - 10.0, c.y + 3.5),
                ],
                color,
                Stroke::NONE,
            ));
            for &radius in &[5.5f32, 9.5f32] {
                let mut pts = Vec::new();
                for i in 0..=10 {
                    let t = -0.9 + 1.8 * (i as f32 / 10.0);
                    pts.push(egui::pos2(
                        c.x + 0.5 + radius * t.cos(),
                        c.y + radius * t.sin(),
                    ));
                }
                line(&pts, 2.0);
            }
        }
        Icon::Exit => {
            let e = 8.0;
            let x = c.x;
            let y = c.y;
            line(
                &[
                    egui::pos2(x - 1.0, y - e),
                    egui::pos2(x - e, y - e),
                    egui::pos2(x - e, y + e),
                    egui::pos2(x - 1.0, y + e),
                ],
                2.0,
            );
            line(&[egui::pos2(x - 3.0, y), egui::pos2(x + e, y)], 2.0);
            line(
                &[
                    egui::pos2(x + 4.0, y - 4.5),
                    egui::pos2(x + e, y),
                    egui::pos2(x + 4.0, y + 4.5),
                ],
                2.0,
            );
        }
        Icon::Folder => {
            p.rect_filled(
                Rect::from_min_size(egui::pos2(c.x - 9.5, c.y - 8.0), egui::vec2(11.0, 6.0)),
                Rounding::same(2.0),
                color,
            );
            p.rect_filled(
                Rect::from_min_size(egui::pos2(c.x - 9.5, c.y - 5.0), egui::vec2(19.0, 13.0)),
                Rounding::same(3.0),
                color,
            );
        }
        Icon::Lock => {
            let x = c.x;
            let y = c.y;
            let mut pts = Vec::new();
            for i in 0..=12 {
                let a = std::f32::consts::PI * (i as f32 / 12.0);
                pts.push(egui::pos2(x + 5.2 * a.cos(), y - 1.0 - 5.2 * a.sin()));
            }
            line(&pts, 2.2);
            p.rect_filled(
                Rect::from_min_size(egui::pos2(x - 8.0, y - 1.5), egui::vec2(16.0, 11.5)),
                Rounding::same(2.5),
                color,
            );
        }
        Icon::Gear => {
            let x = c.x;
            let y = c.y;
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                let (s, co) = a.sin_cos();
                line(
                    &[
                        egui::pos2(x + 5.8 * co, y + 5.8 * s),
                        egui::pos2(x + 8.4 * co, y + 8.4 * s),
                    ],
                    2.4,
                );
            }
            p.circle_stroke(egui::pos2(x, y), 4.6, Stroke::new(2.2_f32, color));
            p.circle_filled(egui::pos2(x, y), 1.6, color);
        }
        Icon::Pin => {
            // Pushpin: round head, tapered collar and short needle.
            let x = c.x;
            let y = c.y - 0.5;
            p.circle_filled(egui::pos2(x, y - 3.6), 4.0, color);
            p.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(x - 3.6, y - 0.2),
                    egui::pos2(x + 3.6, y - 0.2),
                    egui::pos2(x + 0.8, y + 4.4),
                    egui::pos2(x - 0.8, y + 4.4),
                ],
                color,
                Stroke::NONE,
            ));
            p.line_segment(
                [egui::pos2(x, y + 4.2), egui::pos2(x, y + 8.2)],
                Stroke::new(1.9_f32, color),
            );
        }
    }
}

fn draw_button(
    ui: &egui::Ui,
    id: egui::Id,
    rect: Rect,
    label: &str,
    icon: Option<Icon>,
    style: BtnStyle,
    enabled: bool,
    font_size: f32,
    rounding: f32,
) -> egui::Response {
    let resp = ui.interact(
        rect,
        id,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hovered = enabled && resp.hovered();
    let pressed = enabled && resp.is_pointer_button_down_on();
    let (bg, fg, border) = if !enabled {
        if style.border.is_some() {
            (rgb(0xF5, 0xF6, 0xF8), rgb(0xA8, 0xB0, 0xBC), Some(BORDER))
        } else {
            (rgb(0xE3, 0xE7, 0xED), rgb(0xA8, 0xB0, 0xBC), None)
        }
    } else {
        let bg = if pressed {
            style.bg_press
        } else if hovered {
            style.bg_hover
        } else {
            style.bg
        };
        let border = if hovered {
            style.border_hover.or(style.border)
        } else {
            style.border
        };
        (bg, style.fg, border)
    };
    let p = ui.painter();
    let r = rect.translate(egui::vec2(0.0, if pressed { 1.0 } else { 0.0 }));
    if border.is_none() && enabled && !pressed {
        p.rect_filled(
            rect.translate(egui::vec2(0.0, 2.0)),
            Rounding::same(rounding),
            Color32::from_black_alpha(14),
        );
    }
    p.rect_filled(r, Rounding::same(rounding), bg);
    if let Some(bc) = border {
        p.rect_stroke(r, Rounding::same(rounding), Stroke::new(1.0_f32, bc));
    }
    let galley = ui.fonts(|f| {
        f.layout_no_wrap(
            label.to_owned(),
            FontId::new(font_size, FontFamily::Proportional),
            fg,
        )
    });
    let tw = galley.size().x;
    let th = galley.size().y;
    let (iw, gap) = (18.0f32, 8.0f32);
    let total = if icon.is_some() { iw + gap + tw } else { tw };
    let start_x = r.center().x - total / 2.0;
    if let Some(ic) = icon {
        paint_icon(p, ic, egui::pos2(start_x + iw / 2.0, r.center().y), fg);
    }
    let tx = if icon.is_some() {
        start_x + iw + gap
    } else {
        start_x
    };
    p.galley(egui::pos2(tx, r.center().y - th / 2.0), galley, fg);
    resp
}

/// Draws a small pill/window button, returns its click response.
fn draw_window_button(ui: &egui::Ui, rect: Rect, id: &str, close: bool) -> egui::Response {
    let resp = ui.interact(rect, egui::Id::new(id), Sense::click());
    let c = rect.center();
    let p = ui.painter();
    let hovered = resp.hovered();
    let bg = if close && hovered {
        rgb(0xE5, 0x48, 0x4D)
    } else if hovered {
        rgb(0xE2, 0xE6, 0xEC)
    } else {
        rgb(0xEC, 0xEF, 0xF3)
    };
    let fg = if close && hovered {
        Color32::WHITE
    } else {
        rgb(0x5B, 0x64, 0x72)
    };
    p.circle_filled(c, 12.5, bg);
    if close {
        let d = 4.2;
        p.line_segment(
            [egui::pos2(c.x - d, c.y - d), egui::pos2(c.x + d, c.y + d)],
            Stroke::new(1.7_f32, fg),
        );
        p.line_segment(
            [egui::pos2(c.x + d, c.y - d), egui::pos2(c.x - d, c.y + d)],
            Stroke::new(1.7_f32, fg),
        );
    } else {
        p.line_segment(
            [egui::pos2(c.x - 4.5, c.y), egui::pos2(c.x + 4.5, c.y)],
            Stroke::new(1.7_f32, fg),
        );
    }
    resp
}

/// Draws a rounded chip with text vertically centered, returns its width.
#[allow(dead_code)]
fn draw_chip(
    p: &egui::Painter,
    pos: Pos2,
    text: &str,
    fill: Color32,
    border: Color32,
    color: Color32,
) -> f32 {
    let font = FontId::new(12.0, FontFamily::Proportional);
    let galley = p.layout_no_wrap(text.to_owned(), font, color);
    let w = galley.size().x + 20.0;
    let h = galley.size().y + 10.0;
    let rect = Rect::from_min_size(pos, egui::vec2(w, h));
    p.rect_filled(rect, Rounding::same(h / 2.0), fill);
    p.rect_stroke(rect, Rounding::same(h / 2.0), Stroke::new(1.0_f32, border));
    let gs = galley.size();
    p.galley(
        egui::pos2(rect.center().x - gs.x / 2.0, rect.center().y - gs.y / 2.0),
        galley,
        color,
    );
    w
}

/// Full-window modal layer: dims the main UI, draws a centered rounded card
/// and runs `add` inside the card's padded content rect.
fn modal_card<R>(
    ctx: &egui::Context,
    id: &str,
    size: egui::Vec2,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let screen = ctx.screen_rect();
    // Dim only the rounded window body (leave the transparent shadow margin
    // untouched so it still composites over the desktop).
    let body = screen.shrink(WIN_SHADOW_PAD);
    let mut result: Option<R> = None;
    egui::Area::new(egui::Id::new(id))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let _ = ui.allocate_exact_size(screen.size(), Sense::click());
            let card = Rect::from_center_size(body.center(), size);
            {
                let p = ui.painter();
                p.rect_filled(
                    body,
                    Rounding::same(WIN_RADIUS),
                    Color32::from_rgba_unmultiplied(15, 23, 42, 110),
                );
                paint_card(
                    p,
                    card,
                    16.0,
                    Color32::WHITE,
                    Some((rgb(0xE6, 0xEA, 0xF0), 1.0)),
                    true,
                );
            }
            let inner = card.shrink(24.0);
            let resp = ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| add(ui));
            result = Some(resp.inner);
        });
    result.expect("modal_card closure must run")
}

fn b01(v: bool) -> &'static str {
    if v {
        "1"
    } else {
        "0"
    }
}

/// `"012.Vibraphone|颤音琴"` -> `"012 · 颤音琴"`
fn instrument_label(index: usize, raw: &str) -> String {
    let name = match raw.split_once('|') {
        Some((_, zh)) if !zh.trim().is_empty() => zh.trim(),
        _ => raw,
    };
    format!("{:03} · {}", index, name)
}

// ---------------------------------------------------------------------------
// Style, fonts, tray, sample sheet
// ---------------------------------------------------------------------------

fn setup_style(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    let mut v = egui::Visuals::light();
    v.panel_fill = BG;
    v.window_fill = Color32::WHITE;
    v.window_rounding = Rounding::same(14.0);
    v.menu_rounding = Rounding::same(10.0);
    v.extreme_bg_color = Color32::WHITE;
    v.override_text_color = Some(TEXT_BODY);
    v.selection.bg_fill = TEAL;
    v.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);

    v.widgets.inactive.bg_fill = Color32::WHITE;
    v.widgets.inactive.weak_bg_fill = Color32::WHITE;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, rgb(0xD5, 0xDB, 0xE4));
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_BODY);
    v.widgets.inactive.rounding = Rounding::same(8.0);
    v.widgets.inactive.expansion = 0.0;

    v.widgets.hovered.bg_fill = rgb(0xF4, 0xF6, 0xFA);
    v.widgets.hovered.weak_bg_fill = rgb(0xF4, 0xF6, 0xFA);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, rgb(0xB9, 0xC2, 0xCE));
    v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_DARK);
    v.widgets.hovered.rounding = Rounding::same(8.0);
    v.widgets.hovered.expansion = 0.0;

    v.widgets.active.bg_fill = rgb(0xEA, 0xEE, 0xF4);
    v.widgets.active.weak_bg_fill = rgb(0xEA, 0xEE, 0xF4);
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, rgb(0xB9, 0xC2, 0xCE));
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT_DARK);
    v.widgets.active.rounding = Rounding::same(8.0);
    v.widgets.active.expansion = 0.0;

    v.widgets.open = v.widgets.active;
    v.window_shadow = egui::epaint::Shadow {
        offset: egui::vec2(0.0, 6.0),
        blur: 24.0,
        spread: 0.0,
        color: Color32::from_black_alpha(40),
    };
    v.popup_shadow = egui::epaint::Shadow {
        offset: egui::vec2(0.0, 4.0),
        blur: 16.0,
        spread: 0.0,
        color: Color32::from_black_alpha(36),
    };
    style.visuals = v;
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    // eframe may re-apply the system theme on the first frame, so pin light
    // mode and write our style into both theme slots.
    ctx.set_theme(egui::ThemePreference::Light);
    ctx.all_styles_mut(|s| *s = style.clone());
}

const UI_FONT_ID: &str = "huakang_pop_w5";

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    // Single bundled UI face: 华康POP1体W5-简体 is used for every piece of
    // text (titles, buttons, lists, settings, editor). It is embedded into
    // the exe so rendering never depends on system-installed fonts.
    fonts.font_data.insert(
        UI_FONT_ID.to_string(),
        egui::FontData::from_static(include_bytes!("../assets/fonts/huakang_pop_w5.ttf")),
    );

    // System CJK font / default fonts remain as fallbacks for rare characters
    // or symbols that the bundled fonts do not cover.
    let mut fallback_ids: Vec<String> = Vec::new();
    for path in [
        "C:\\Windows\\Fonts\\msyh.ttc",
        "C:\\Windows\\Fonts\\simhei.ttf",
        "C:\\Windows\\Fonts\\simsun.ttc",
    ] {
        if let Ok(data) = std::fs::read(path) {
            fonts
                .font_data
                .insert("cjk_fallback".to_string(), egui::FontData::from_owned(data));
            fallback_ids.push("cjk_fallback".to_string());
            break;
        }
    }
    if let Ok(data) = std::fs::read("C:\\Windows\\Fonts\\consola.ttf") {
        fonts
            .font_data
            .insert("consolas".to_string(), egui::FontData::from_owned(data));
        fallback_ids.push("consolas".to_string());
    }

    let default_prop = fonts
        .families
        .get(&egui::FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let default_mono = fonts
        .families
        .get(&egui::FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();

    let dedup = |mut ids: Vec<String>| -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for id in ids.drain(..) {
            if !out.contains(&id) {
                out.push(id);
            }
        }
        out
    };

    // All UI text: 华康POP1体W5-简体 first, then CJK / emoji fallbacks for
    // glyphs or symbols that the bundled face does not cover.
    let mut prop_ids = vec![UI_FONT_ID.to_string()];
    prop_ids.extend(fallback_ids.clone());
    prop_ids.extend(default_prop);
    fonts
        .families
        .insert(egui::FontFamily::Proportional, dedup(prop_ids));

    // Monospace slots (score editor etc.) also use the bundled POP face so no
    // regular text falls back to a system font unless a glyph is missing.
    let mut mono_ids = vec![UI_FONT_ID.to_string()];
    mono_ids.extend(fallback_ids);
    mono_ids.extend(default_mono);
    fonts
        .families
        .insert(egui::FontFamily::Monospace, dedup(mono_ids));

    ctx.set_fonts(fonts);
}

fn load_icon_rgba() -> Option<(Vec<u8>, u32, u32)> {
    let img = image::load_from_memory(include_bytes!("../assets/icon.ico"))
        .ok()?
        .to_rgba8();
    let (w, h) = (img.width(), img.height());
    Some((img.into_raw(), w, h))
}

/// 512px transparent PNG used inside the UI (title bar brand mark, empty
/// state, settings header). Falls back to `None` if decoding fails.
fn load_icon_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory(include_bytes!("../assets/icon.png"))
        .ok()?
        .to_rgba8();
    let (w, h) = (img.width() as usize, img.height() as usize);
    let color = egui::ColorImage::from_rgba_unmultiplied([w, h], &img.into_raw());
    Some(ctx.load_texture("app_icon", color, egui::TextureOptions::LINEAR))
}

/// Height of a single option row in the settings modal.
const SETTING_ROW_H: f32 = 52.0;
/// Vertical gap between option rows in the settings modal.
const SETTING_ROW_GAP: f32 = 8.0;

/// One visual shell shared by every option in the settings modal: rounded card
/// row with the same fill, border, hover and accent-on states.
fn paint_setting_row(p: &egui::Painter, row: Rect, hovered: bool, on: bool) {
    p.rect_filled(
        row,
        Rounding::same(12.0),
        if hovered {
            rgb(0xF4, 0xF7, 0xFA)
        } else {
            rgb(0xFA, 0xFB, 0xFD)
        },
    );
    p.rect_stroke(
        row,
        Rounding::same(12.0),
        Stroke::new(
            1.0_f32,
            if hovered {
                rgb(0xD9, 0xE1, 0xEA)
            } else if on {
                rgb(0xEB, 0xD8, 0xDE)
            } else {
                rgb(0xE8, 0xEC, 0xF2)
            },
        ),
    );
}

/// Title + muted description at the left of a setting row (identical offsets
/// for selector rows and switch rows).
fn paint_setting_labels(p: &egui::Painter, row: Rect, title: &str, desc: &str) {
    p.text(
        egui::pos2(row.left() + 16.0, row.top() + 18.0),
        Align2::LEFT_CENTER,
        title,
        FontId::new(13.0, FontFamily::Proportional),
        TEXT_DARK,
    );
    p.text(
        egui::pos2(row.left() + 16.0, row.top() + 37.0),
        Align2::LEFT_CENTER,
        desc,
        FontId::new(10.8, FontFamily::Proportional),
        TEXT_MUTED,
    );
}

/// Segmented picker used by multi-choice rows. Returns the index clicked this
/// frame, if any.
fn draw_segmented(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    id_source: &str,
    rect: Rect,
    options: &[&str],
    selected: Option<usize>,
) -> Option<usize> {
    let n = options.len().max(1);
    p.rect_filled(rect, Rounding::same(9.0), rgb(0xEE, 0xF1, 0xF6));
    if ui.rect_contains_pointer(rect) {
        p.rect_stroke(
            rect,
            Rounding::same(9.0),
            Stroke::new(1.0_f32, rgb(0xE2, 0xE7, 0xEE)),
        );
    }
    let each = rect.width() / n as f32;
    let mut clicked = None;
    for i in 0..n {
        let sr = Rect::from_min_size(
            egui::pos2(rect.left() + i as f32 * each + 3.0, rect.top() + 3.0),
            egui::vec2(each - 6.0, rect.height() - 6.0),
        );
        let resp = ui
            .interact(sr, egui::Id::new((id_source, i)), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.clicked() {
            clicked = Some(i);
        }
        let is_sel = selected == Some(i);
        if is_sel {
            p.rect_filled(sr, Rounding::same(7.0), Color32::WHITE);
            p.rect_stroke(
                sr,
                Rounding::same(7.0),
                Stroke::new(1.0_f32, rgb(0xDF, 0xE4, 0xEC)),
            );
        } else if resp.hovered() {
            p.rect_filled(
                sr,
                Rounding::same(7.0),
                Color32::from_rgba_unmultiplied(255, 255, 255, 130),
            );
        }
        p.text(
            sr.center(),
            Align2::CENTER_CENTER,
            options[i],
            FontId::new(12.0, FontFamily::Proportional),
            if is_sel {
                ACCENT_DEEP
            } else {
                rgb(0x6B, 0x76, 0x86)
            },
        );
    }
    clicked
}

/// Pill-shaped toggle switch used by the settings modal.
fn draw_switch(p: &egui::Painter, rect: Rect, on: bool, enabled: bool, hovered: bool) {
    let track = if !enabled {
        rgb(0xE3, 0xE6, 0xEB)
    } else if on {
        ACCENT
    } else if hovered {
        rgb(0xC2, 0xCA, 0xD5)
    } else {
        rgb(0xCD, 0xD4, 0xDE)
    };
    p.rect_filled(rect, Rounding::same(rect.height() / 2.0), track);
    if enabled && hovered {
        p.rect_stroke(
            rect,
            Rounding::same(rect.height() / 2.0),
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(226, 92, 126, 90)),
        );
    }
    let r = (rect.height() - 6.0) / 2.0;
    let kx = if on {
        rect.right() - 3.0 - r
    } else {
        rect.left() + 3.0 + r
    };
    p.circle_filled(egui::pos2(kx, rect.center().y), r, Color32::WHITE);
}

pub fn load_window_icon() -> Option<egui::IconData> {
    let (rgba, width, height) = load_icon_rgba()?;
    Some(egui::IconData {
        rgba,
        width,
        height,
    })
}

/// Tray icon rendered from the new 512px artwork (`assets/icon.png`) at
/// 32×32 with Lanczos resampling, so the notification area shows the crisp new
/// app icon instead of a scaled-down ICO frame.
fn load_tray_rgba() -> Option<(Vec<u8>, u32, u32)> {
    let img = image::load_from_memory(include_bytes!("../assets/icon.png"))
        .ok()?
        .to_rgba8();
    let resized = image::imageops::resize(&img, 32, 32, image::imageops::FilterType::Lanczos3);
    let (w, h) = resized.dimensions();
    Some((resized.into_raw(), w, h))
}

fn build_tray() -> Option<TrayRuntime> {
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

fn open_history() {
    let dir = std::env::temp_dir().join("idv_assistant");
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("changes.md");
    if std::fs::write(&file, include_str!("../assets/changes.md")).is_ok() {
        let _ = std::process::Command::new("notepad.exe").arg(&file).spawn();
    }
}

/// Build the startup sample sheet (version log + video links + demo tune),
/// ported from `Gui.ahk`.
fn build_sample_sheet() -> String {
    let changes = include_str!("../assets/changes.md");
    let mut changelog = String::new();
    let mut flag = 0;
    for line in changes.lines() {
        if line.starts_with("## ") || line == "##" {
            flag += 1;
        } else if flag == 1 {
            if !changelog.is_empty() {
                changelog.push('\n');
            }
            changelog.push_str(line);
        }
        if flag > 1 {
            break;
        }
    }

    let template = r#"
Videos(EN)::
v0.99 Publish: https://youtu.be/11E3XElFfIg

相关视频(CN)::
0.99版本发布视频: https://www.bilibili.com/video/BV1Sr4y1Q7AZ/
0.4版本更新视频: https://www.bilibili.com/video/BV1tA411g7XM/
首发视频: https://www.bilibili.com/video/BV1564y1Q7Uq/
编谱教程01: https://www.bilibili.com/video/BV1pX4y1G76r/


Discord(EN): https://discord.gg/5PCebykNaC
官方社群(CN): https://kook.top/VXCE5O

更多谱面尽在官方社群哦

===============

1=C
bpm=96
-6#------- ~2------- ~4------- ~+5. ~+6. ~++2. +6/ +6---- 0
-6------- ~1------- ~3------- ~5------- ~+4. ~+5. ~++1. +5/ +5---- 0
"#;

    format!(
        "\nv{} update log:\n{}\n{}",
        meta::VERSION,
        changelog,
        template
    )
}

pub fn run() -> Result<(), eframe::Error> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            // Outer size includes the transparent shadow margin around the
            // rounded window body, so the layout area stays WIN_W × WIN_H.
            .with_inner_size([WIN_W + WIN_SHADOW_PAD * 2.0, WIN_H + WIN_SHADOW_PAD * 2.0])
            .with_min_inner_size([
                MIN_WIN_W + WIN_SHADOW_PAD * 2.0,
                MIN_WIN_H + WIN_SHADOW_PAD * 2.0,
            ])
            .with_decorations(false)
            // Transparent framebuffer + painted rounded body and shadow.
            .with_transparent(true)
            // Not always-on-top by default: the title-bar "置顶" button toggles it.
            .with_resizable(true)
            .with_title(meta::NAME_ZH)
            .with_icon(load_window_icon().unwrap_or_default()),
        ..Default::default()
    };
    eframe::run_native(
        meta::NAME_ZH,
        options,
        Box::new(|cc| Ok(Box::new(AssistantApp::new(cc)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_icon_uses_new_artwork_resized_to_32px() {
        let (rgba, w, h) = load_tray_rgba().expect("tray icon should decode from icon.png");
        assert_eq!((w, h), (32, 32));
        assert_eq!(rgba.len(), (w * h * 4) as usize);
        let opaque = rgba.chunks_exact(4).filter(|p| p[3] > 200).count();
        // The rounded-square badge covers most of the 32x32 canvas.
        assert!(opaque > 500, "opaque pixels: {opaque}");
    }

    #[test]
    fn close_action_hides_only_when_tray_exists_and_preference_is_tray() {
        assert_eq!(close_action(true, true), CloseAction::HideToTray);
        assert_eq!(close_action(true, false), CloseAction::Exit);
        // No tray icon: nowhere to hide, so closing must exit.
        assert_eq!(close_action(false, true), CloseAction::Exit);
        assert_eq!(close_action(false, false), CloseAction::Exit);
    }

    #[test]
    fn tray_window_item_label_tracks_visibility() {
        assert_eq!(tray_window_item_label(true), "显示主窗口");
        assert_eq!(tray_window_item_label(false), "隐藏到托盘");
    }
}
