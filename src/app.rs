//! egui front-end: main window, setup modal, message dialogs, tray & hotkeys.
//!
//! The layout keeps the original 500x782 frameless always-on-top window, but
//! the visuals are a clean card-based design (soft gradient background, rounded
//! cards, filled / outlined buttons with vector icons) and all labels, buttons,
//! options, messages and dialogs are in Simplified Chinese.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

use eframe::egui;
use egui::{Align2, Color32, FontFamily, FontId, Pos2, Rect, Rounding, Sense, Stroke};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::encrypt;
use crate::genshin::{GenshinPlayer, StartError};
use crate::hotkeys::{self, Hotkey};
use crate::logging;
use crate::meta;
use crate::midi::NotePlayer;
use crate::settings::{IniFile, Settings};
use crate::sheet::{
    midi_data, parse_sheet_layout, BlackKeyMode, GameMode, KeyLayout, ParsedSheet,
};
use crate::update::{self, UpdateEvent};
use crate::win;

const WIN_W: f32 = 500.0;
const WIN_H: f32 = 782.0;

/// Sheet files bundled into the executable and selectable from the main
/// window's 「自带乐谱」 dropdown. All four are Public Domain pieces from the
/// Mutopia Project, converted by `tools/midi_to_jianpu.py` (see
/// `assets/builtin_sheets/README.md` for sources and provenance).
pub const BUILTIN_SHEETS: [(&str, &str); 4] = [
    ("致爱丽丝（主题节选）", include_str!("../assets/builtin_sheets/fur_elise_theme.txt")),
    ("G大调小步舞曲", include_str!("../assets/builtin_sheets/minuet_g.txt")),
    ("欢乐颂", include_str!("../assets/builtin_sheets/ode_to_joy.txt")),
    ("C大调前奏曲（BWV 846）", include_str!("../assets/builtin_sheets/prelude_c.txt")),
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
const TEAL_HOVER: Color32 = Color32::from_rgb(0x36, 0xB8, 0xB1);
const TEAL_DEEP: Color32 = Color32::from_rgb(0x1F, 0x86, 0x81);
const GREEN: Color32 = Color32::from_rgb(0x2F, 0x9E, 0x6E);
const GREEN_HOVER: Color32 = Color32::from_rgb(0x39, 0xAE, 0x7C);
const GREEN_DEEP: Color32 = Color32::from_rgb(0x25, 0x85, 0x5C);
const INDIGO: Color32 = Color32::from_rgb(0x4F, 0x5F, 0xCB);

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

fn bold_family() -> FontFamily {
    FontFamily::Name("bold".into())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SheetMode {
    Normal,
    Cipher,
}

#[derive(Clone)]
struct SetupForm {
    log_level: i32,
    auto_update: bool,
    global_mode: bool,
    non_admin: bool,
    startup_music: bool,
    black_key_mode: i32,
    game_mode: i32,
    idv_black_keys: bool,
}

#[derive(Clone)]
enum DialogAction {
    DownloadUpdate { base_url: String },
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
enum Icon {
    Play,
    Stop,
    Sound,
    Exit,
    Folder,
    Lock,
    Gear,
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

pub struct DomisoApp {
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
    genshin: GenshinPlayer,
    is_btn1_playing: bool,
    status_text: String,
    dialog: Option<Dialog>,
    setup_open: bool,
    setup_form: SetupForm,
    _tray: Option<TrayIcon>,
    menu_rx: &'static tray_icon::menu::MenuEventReceiver,
    tray_rx: &'static tray_icon::TrayIconEventReceiver,
    hotkey_rx: Receiver<Hotkey>,
    hotkey_stop: Arc<AtomicBool>,
    update_tx: Sender<UpdateEvent>,
    update_rx: Receiver<UpdateEvent>,
    editor_rect: Rect,
    /// Index into [`BUILTIN_SHEETS`] while the editor shows an unmodified
    /// built-in sheet, `None` otherwise.
    builtin_index: Option<usize>,
}

impl DomisoApp {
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

        let mut app = DomisoApp {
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
            genshin: GenshinPlayer::new(),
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
                black_key_mode: 0,
                game_mode: 0,
                idv_black_keys: false,
            },
            _tray: tray,
            menu_rx: MenuEvent::receiver(),
            tray_rx: TrayIconEvent::receiver(),
            hotkey_rx,
            hotkey_stop,
            update_tx,
            update_rx,
            editor_rect: Rect::from_min_size(Pos2::ZERO, egui::vec2(460.0, 470.0)),
            builtin_index: None,
        };
        app.setup_form = SetupForm {
            log_level: app.settings.log_level,
            auto_update: app.settings.auto_update,
            global_mode: app.settings.global_mode,
            non_admin: app.settings.non_admin,
            startup_music: app.settings.startup_music,
            black_key_mode: app.settings.black_key_mode,
            game_mode: app.settings.game_mode,
            idv_black_keys: app.settings.idv_black_keys,
        };
        app.resolve();

        // `if(midi_device && startup_music){ Notes.Start() }`
        if app.midi_device && app.settings.startup_music {
            app.midi.start();
            // Keep the Listen/Stop button and status bar in sync with the
            // playback that actually started.
            app.is_btn2_playing = app.midi.is_playing();
        }
        app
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
        let layout = KeyLayout::new(
            GameMode::from_code(self.settings.game_mode),
            self.settings.idv_black_keys,
            BlackKeyMode::from_code(self.settings.black_key_mode),
        );
        self.parsed = parse_sheet_layout(&parse_content, inst, layout);
        self.status_text = self.parsed.status_text();
        self.midi.reset();
        self.midi.timeline = self.parsed.timeline.clone();
    }

    fn load_sheet_file(&mut self, path: &Path) {
        self.builtin_index = None;
        let data = match std::fs::read(path) {
            Ok(d) => d,
            Err(e) => {
                self.show_msg("错误", &format!("无法读取文件：\n{e}"));
                return;
            }
        };
        // `FileGetSize, size, % FileArray[1], K` -> reject >= 256 KiB
        if data.len() >= 256 * 1024 {
            self.show_msg("错误", "文件过大（超过 256 KB），无法打开。");
            return;
        }
        if encrypt::is_dms_bytes(&data) {
            match encrypt::decrypt_dms(&data) {
                Some((plain, cipher)) => {
                    self.sheet_mode = SheetMode::Cipher;
                    self.plain_content = plain;
                    self.sheet_content = cipher;
                    self.resolve();
                }
                None => self.show_msg("错误", "无效的 .dms 加密文件。"),
            }
        } else {
            self.sheet_mode = SheetMode::Normal;
            self.plain_content = String::from_utf8_lossy(&data).into_owned();
            self.sheet_content = self.plain_content.clone();
            self.resolve();
        }
    }

    fn load_builtin_sheet(&mut self, index: usize) {
        let Some((name, content)) = BUILTIN_SHEETS.get(index) else {
            return;
        };
        self.builtin_index = Some(index);
        self.sheet_mode = SheetMode::Normal;
        self.plain_content = (*content).to_string();
        self.sheet_content = self.plain_content.clone();
        logging::write(&format!("已载入自带乐谱：{name}"), 1);
        self.resolve();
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
        let notes = self.parsed.sorted_genshin();
        if self.midi_device && self.is_btn2_playing {
            self.midi.reset();
            self.is_btn2_playing = false;
        }
        let game_mode = GameMode::from_code(self.settings.game_mode);
        match self
            .genshin
            .start(notes, self.settings.global_mode, game_mode)
        {
            Ok(()) => {
                if self.genshin.is_playing() {
                    self.is_btn1_playing = true;
                }
            }
            Err(StartError::NotRunning) => {
                let msg = match game_mode {
                    GameMode::Genshin => "未检测到《原神》正在运行！请先打开游戏。",
                    GameMode::IdentityV => "未检测到《第五人格》正在运行！请先打开游戏。",
                };
                self.show_msg("提示", msg)
            }
            Err(StartError::ActivateFailed) => {
                let msg = match game_mode {
                    GameMode::Genshin => {
                        "已找到《原神》窗口，但无法将其切换到前台。\n请先手动点击游戏窗口，再按 F9 或点击「播放」。"
                    }
                    GameMode::IdentityV => {
                        "已找到《第五人格》窗口，但无法将其切换到前台。\n请先手动点击游戏窗口，再按 F9 或点击「播放」。"
                    }
                };
                self.show_msg("提示", msg)
            }
            Err(StartError::SelfFocused) => {
                self.show_msg(
                    "提示",
                    "全局模式下请先切换到游戏窗口，再按 F9 开始演奏。",
                )
            }
        }
    }

    /// `genshin_stop`
    fn do_genshin_stop(&mut self) {
        self.is_btn1_playing = false;
        self.genshin.stop();
    }

    /// F10 hotkey and the "F10 暂停/继续" chip: freeze / resume playback.
    fn do_pause_toggle(&mut self) {
        if !self.is_btn1_playing || !self.genshin.is_playing() {
            return;
        }
        self.genshin.toggle_pause();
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

    fn btn_file_clicked(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("选择谱面文件")
            .add_filter("自动弹琴人偶谱面 (*.txt; *.dms)", &["txt", "dms"])
            .pick_file()
        {
            self.load_sheet_file(&path);
        }
    }

    /// `func_btn_publish:` — write `DoMiSoCipher_<timestamp>.dms` in the exe dir.
    fn btn_publish_clicked(&mut self) {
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
            "DoMiSoCipher_{:04}{:02}{:02}{:02}{:02}{:02}",
            t.year, t.month, t.day, t.hour, t.minute, t.second
        );
        // Avoid same-second overwrites: foo.dms -> foo_2.dms -> foo_3.dms.
        let mut path = encrypt::unique_publish_path(Path::new("."), &base);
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
                    path = encrypt::unique_publish_path(Path::new("."), &base);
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
            self.show_msg("发布成功", &format!("已加密发布为【{filename}】"));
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
            black_key_mode: self.settings.black_key_mode,
            game_mode: self.settings.game_mode,
            idv_black_keys: self.settings.idv_black_keys,
        };
        self.setup_open = true;
    }

    fn save_setup(&mut self) {
        let f = self.setup_form.clone();
        self.setup_open = false;
        let mut ini = IniFile::load(&self.ini_path);
        ini.set("update", "nonAdminMode", b01(f.non_admin));
        ini.set("update", "startupMusic", b01(f.startup_music));
        ini.set("setup", "globalMode", b01(f.global_mode));
        let game_mode = GameMode::from_code(f.game_mode);
        ini.set("setup", "gameMode", &game_mode.code().to_string());
        ini.set("setup", "idvBlackKeys", b01(f.idv_black_keys));
        let bk_mode = BlackKeyMode::from_code(f.black_key_mode);
        ini.set("setup", "blackKeyMode", &bk_mode.code().to_string());
        ini.set("update", "log", &f.log_level.to_string());
        ini.set("update", "autoupdate", b01(f.auto_update));
        let save_error = ini.save(&self.ini_path).err().map(|e| e.to_string());
        self.settings.non_admin = f.non_admin;
        self.settings.startup_music = f.startup_music;
        self.settings.global_mode = f.global_mode;
        self.settings.log_level = f.log_level;
        self.settings.auto_update = f.auto_update;
        self.settings.game_mode = game_mode.code();
        self.settings.idv_black_keys = f.idv_black_keys;
        self.settings.black_key_mode = bk_mode.code();
        logging::set_level(f.log_level);
        logging::write(
            &format!(
                "设置已保存：游戏模式={}，15 键黑键={}，黑键模式={}",
                game_mode.display_name(),
                if game_mode == GameMode::IdentityV && f.idv_black_keys {
                    "开启"
                } else {
                    "关闭"
                },
                bk_mode.code()
            ),
            1,
        );
        // re-parse so the status bar / playback pick up the new key layout
        self.resolve();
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

    fn shutdown(&mut self) {
        self.genshin.stop();
        self.midi.stop();
        let mut ini = IniFile::load(&self.ini_path);
        ini.set("update", "inst", &self.instrument.to_string());
        ini.set("update", "ver", meta::VERSION);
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

    fn poll_channels(&mut self, ctx: &egui::Context) {
        while let Ok(hk) = self.hotkey_rx.try_recv() {
            match hk {
                Hotkey::Stop => self.do_genshin_stop(),
                Hotkey::Play => self.do_hotkey_play(),
                Hotkey::PauseToggle => self.do_pause_toggle(),
            }
        }
        while let Ok(ev) = self.menu_rx.try_recv() {
            match ev.id.0.as_str() {
                "setup" => self.open_setup(),
                "github" => win::open_url(meta::GITHUB_PAGE),
                "donate" => win::open_url(meta::DONATE_PAGE),
                "history" => open_history(),
                "exit" => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                _ => {}
            }
        }
        while self.tray_rx.try_recv().is_ok() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        while let Ok(ev) = self.update_rx.try_recv() {
            match ev {
                UpdateEvent::Available { version, base_url } => {
                    self.dialog = Some(Dialog {
                        title: "发现新版本".to_string(),
                        text: format!(
                            "检测到新版本 {version}，是否立即下载？\n\n下载将在后台进行，完成后会提示重启安装。"
                        ),
                        yes_no: true,
                        action: Some(DialogAction::DownloadUpdate { base_url }),
                    });
                }
                UpdateEvent::UpToDate => {}
                UpdateEvent::Failed => {
                    logging::write("检查更新失败", 0);
                }
                UpdateEvent::DownloadReady => {
                    self.dialog = Some(Dialog {
                        title: "更新完成".to_string(),
                        text: "更新包已下载完成。\n点击「立即重启」后，软件将自动完成替换并重新启动。".to_string(),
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
        if self.is_btn1_playing && !self.genshin.is_playing() {
            self.is_btn1_playing = false;
        }
        if let Some(err) = logging::take_error() {
            self.show_msg(
                "日志写入失败",
                &format!(
                    "无法写入 domiso.log：{err}\n\n日志记录可能不完整，请检查程序目录的写入权限或磁盘空间。"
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
        let Some(pos) = ctx.pointer_latest_pos() else {
            return;
        };
        if !self.editor_rect.contains(pos) {
            return;
        }
        if dropped.len() > 1 {
            self.show_msg("提示", "一次只能拖入一个文件。");
            return;
        }
        self.load_sheet_file(&dropped[0]);
    }

    // ------------------------------------------------------------------
    // Main window
    // ------------------------------------------------------------------

    fn ui_main(&mut self, ui: &mut egui::Ui, origin: Pos2, blocked: bool) {
        let rect = |x: f32, y: f32, w: f32, h: f32| {
            Rect::from_min_size(origin + egui::vec2(x, y), egui::vec2(w, h))
        };

        // --- background: soft vertical gradient -------------------------
        paint_gradient(ui.painter(), rect(0.0, 0.0, WIN_W, WIN_H), BG_TOP, BG_BOTTOM);

        // --- header -----------------------------------------------------
        let p = ui.painter().clone();
        // accent bar next to the title
        p.rect_filled(rect(20.0, 27.0, 4.0, 24.0), Rounding::same(2.0), ACCENT);
        p.text(
            origin + egui::vec2(34.0, 39.0),
            Align2::LEFT_CENTER,
            meta::NAME_ZH,
            FontId::new(26.0, bold_family()),
            TEXT_DARK,
        );
        p.text(
            origin + egui::vec2(34.0, 66.0),
            Align2::LEFT_CENTER,
            format!(
                "原神 / 第五人格 · v{}",
                meta::VERSION
            ),
            FontId::new(12.0, FontFamily::Proportional),
            TEXT_MUTED,
        );

        // settings button (opens the setup modal)
        let gear_style = outlined(
            Color32::WHITE,
            rgb(0xF4, 0xF6, 0xFA),
            rgb(0xE8, 0xEC, 0xF2),
            TEXT_BODY,
            rgb(0xD5, 0xDB, 0xE4),
            rgb(0xB9, 0xC2, 0xCE),
        );
        if draw_button(
            ui,
            egui::Id::new("btn_settings"),
            rect(328.0, 28.0, 78.0, 28.0),
            "设置",
            Some(Icon::Gear),
            gear_style,
            !blocked,
            13.0,
            14.0,
        )
        .on_hover_text("打开设置（日志级别 / 黑键模式 / 全局模式等）")
        .clicked()
        {
            self.open_setup();
        }

        // window controls (minimize / close)
        if draw_window_button(ui, rect(415.0, 29.0, 26.0, 26.0), "btn_min", false).clicked() {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        if draw_window_button(ui, rect(451.0, 29.0, 26.0, 26.0), "btn_close", true).clicked() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }

        // drag anywhere on the header (except the buttons)
        let title_rect = rect(16.0, 18.0, 302.0, 56.0);
        let title_resp = ui.interact(title_rect, egui::Id::new("title_drag"), Sense::drag());
        if title_resp.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }

        // --- editor card ------------------------------------------------
        let edit_card = rect(20.0, 96.0, 460.0, 470.0);
        self.editor_rect = edit_card;
        let cipher = self.sheet_mode == SheetMode::Cipher;
        let editor_id = egui::Id::new("sheet_editor");
        let focused = ui.memory(|m| m.has_focus(editor_id));
        let border_color = if cipher {
            rgb(0xE6, 0xCE, 0x96)
        } else if focused {
            rgb(0xEE, 0x9A, 0xB0)
        } else {
            rgb(0xDD, 0xE2, 0xEA)
        };
        paint_card(
            &p,
            edit_card,
            12.0,
            CARD,
            Some((border_color, if focused && !cipher { 1.6 } else { 1.0 })),
            true,
        );
        // --- built-in sheet picker (bundled with the executable) ----------
        p.text(
            origin + egui::vec2(34.0, 117.0),
            Align2::LEFT_CENTER,
            "自带乐谱",
            FontId::new(12.5, FontFamily::Proportional),
            TEXT_MUTED,
        );
        let builtin_rect = rect(98.0, 103.0, 232.0, 28.0);
        let mut pick_builtin: Option<usize> = None;
        let builtin_selected = self.builtin_index;
        ui.scope_builder(egui::UiBuilder::new().max_rect(builtin_rect), |ui| {
            ui.style_mut().spacing.combo_width = 232.0;
            ui.style_mut().spacing.interact_size.y = 26.0;
            ui.style_mut().override_font_id = Some(FontId::new(12.5, FontFamily::Proportional));
            ui.add_enabled_ui(!blocked, |ui| {
                let selected = builtin_selected
                    .map(|i| BUILTIN_SHEETS[i].0)
                    .unwrap_or("选择自带乐谱…");
                egui::ComboBox::from_id_salt("builtin_sheet_select")
                    .width(230.0)
                    .selected_text(selected)
                    .show_ui(ui, |ui| {
                        for (i, (name, _)) in BUILTIN_SHEETS.iter().enumerate() {
                            if ui.selectable_label(builtin_selected == Some(i), *name).clicked() {
                                pick_builtin = Some(i);
                            }
                        }
                    });
            });
        });
        if let Some(i) = pick_builtin {
            self.load_builtin_sheet(i);
        }

        let inner = edit_card.shrink2(egui::vec2(14.0, 12.0));
        let editor_inner = Rect::from_min_max(
            egui::pos2(inner.left(), inner.top() + 30.0),
            inner.max,
        );
        let mut changed = false;
        ui.scope_builder(egui::UiBuilder::new().max_rect(editor_inner), |ui| {
            ui.set_clip_rect(editor_inner);
            ui.style_mut().visuals.selection.bg_fill = Color32::from_rgb(0xE8, 0xF0, 0xFE);
            ui.style_mut().visuals.selection.stroke = Stroke::new(1.0_f32, TEXT_DARK);
            egui::ScrollArea::vertical()
                .id_salt("editor_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let te = egui::TextEdit::multiline(&mut self.plain_content)
                        .id(editor_id)
                        .font(FontId::new(13.5, FontFamily::Monospace))
                        .text_color(if cipher { rgb(0x6B, 0x72, 0x80) } else { TEXT_DARK })
                        .hint_text(
                            egui::RichText::new("在此粘贴简谱，或把 .txt / .dms 谱面拖进窗口…")
                                .size(13.0)
                                .color(rgb(0xA9, 0xB2, 0xBF)),
                        )
                        .frame(false)
                        .desired_width(f32::INFINITY)
                        .interactive(!cipher);
                    let resp = ui.add(te);
                    if resp.changed() {
                        changed = true;
                    }
                });
        });
        if changed {
            self.builtin_index = None;
            self.resolve();
        }
        if cipher {
            let badge = "只读 · 加密谱面";
            let badge_w = p
                .layout_no_wrap(
                    badge.to_string(),
                    FontId::new(12.0, FontFamily::Proportional),
                    rgb(0x92, 0x6B, 0x1E),
                )
                .size()
                .x;
            draw_chip(
                &p,
                egui::pos2(edit_card.right() - 12.0 - badge_w - 20.0, edit_card.top() + 10.0),
                badge,
                rgb(0xFF, 0xF6, 0xDF),
                rgb(0xF0, 0xD9, 0xA6),
                rgb(0x92, 0x6B, 0x1E),
            );
        }

        // --- info row: hotkey chips + instrument combo ------------------
        let paused = self.genshin.is_paused();
        let mut x = 20.0f32;
        x += draw_chip(
            &p,
            origin + egui::vec2(x, 580.0),
            "F8 停止",
            Color32::WHITE,
            BORDER,
            TEXT_BODY,
        ) + 8.0;
        x += draw_chip(
            &p,
            origin + egui::vec2(x, 580.0),
            "F9 开始",
            Color32::WHITE,
            BORDER,
            TEXT_BODY,
        ) + 8.0;
        // F10 pause / resume chip — clickable while auto-play is running
        {
            let pause_label = if paused { "F10 继续" } else { "F10 暂停" };
            let chip_font = FontId::new(12.0, FontFamily::Proportional);
            let probe = p.layout_no_wrap(pause_label.to_string(), chip_font, TEXT_BODY);
            let chip_size = egui::vec2(probe.size().x + 20.0, probe.size().y + 10.0);
            let chip_rect = Rect::from_min_size(origin + egui::vec2(x, 580.0), chip_size);
            let can_click = self.is_btn1_playing && !blocked;
            let resp = ui.interact(
                chip_rect,
                egui::Id::new("chip_pause"),
                if can_click { Sense::click() } else { Sense::hover() },
            );
            let hovered = can_click && resp.hovered();
            let (fill, border, color) = if paused {
                (
                    rgb(0xFF, 0xF4, 0xE2),
                    rgb(0xE8, 0xA8, 0x4A),
                    rgb(0xA0, 0x5A, 0x05),
                )
            } else if can_click {
                if hovered {
                    (rgb(0xFF, 0xF1, 0xF4), ACCENT, ACCENT_DEEP)
                } else {
                    (Color32::WHITE, rgb(0xEE, 0xA7, 0xB8), ACCENT_DEEP)
                }
            } else {
                (Color32::WHITE, BORDER, rgb(0xA8, 0xB0, 0xBC))
            };
            draw_chip(&p, chip_rect.min, pause_label, fill, border, color);
            if resp.clicked() {
                self.do_pause_toggle();
            }
            let _ = resp.on_hover_text("暂停 / 继续自动演奏（热键 F10）");
        }

        p.text(
            origin + egui::vec2(266.0, 595.0),
            Align2::RIGHT_CENTER,
            "乐器",
            FontId::new(12.5, FontFamily::Proportional),
            TEXT_MUTED,
        );
        let combo_rect = rect(274.0, 579.0, 206.0, 32.0);
        let mut inst_changed = false;
        ui.scope_builder(egui::UiBuilder::new().max_rect(combo_rect), |ui| {
            ui.style_mut().spacing.combo_width = 206.0;
            ui.style_mut().spacing.interact_size.y = 30.0;
            ui.style_mut().spacing.button_padding = egui::vec2(10.0, 5.0);
            ui.style_mut().override_font_id =
                Some(FontId::new(13.0, FontFamily::Proportional));
            ui.add_enabled_ui(!self.is_btn2_playing && !blocked, |ui| {
                let selected = midi_data()
                    .instruments
                    .get(self.instrument as usize)
                    .map(|s| instrument_label(self.instrument as usize, s))
                    .unwrap_or_else(|| "未知乐器".to_string());
                egui::ComboBox::from_id_salt("instrument_select")
                    .width(204.0)
                    .selected_text(selected)
                    .show_ui(ui, |ui| {
                        egui::ScrollArea::vertical().max_height(340.0).show(ui, |ui| {
                            for (i, name) in midi_data().instruments.iter().enumerate() {
                                let label = instrument_label(i, name);
                                if ui
                                    .selectable_value(&mut self.instrument, i as u8, label)
                                    .changed()
                                {
                                    inst_changed = true;
                                }
                            }
                        });
                    });
            });
        });
        if inst_changed {
            self.resolve();
        }

        // --- action buttons --------------------------------------------
        let secondary = secondary_style();

        // Play / Stop
        let r_play = rect(20.0, 622.0, 146.0, 52.0);
        let (play_style, play_label, play_icon) = if self.is_btn1_playing {
            (
                outlined(
                    rgb(0xFC, 0xE7, 0xEC),
                    rgb(0xF9, 0xD5, 0xDE),
                    rgb(0xF4, 0xC3, 0xCF),
                    ACCENT_DEEP,
                    ACCENT,
                    ACCENT,
                ),
                "停止",
                Icon::Stop,
            )
        } else {
            (primary_style(), "播放", Icon::Play)
        };
        if draw_button(
            ui,
            egui::Id::new("btn_play"),
            r_play,
            play_label,
            Some(play_icon),
            play_style,
            !blocked,
            16.5,
            10.0,
        )
        .clicked()
        {
            self.btn_play_clicked();
        }

        // Listen / Stop
        let r_listen = rect(177.0, 622.0, 146.0, 52.0);
        let (listen_style, listen_label, listen_icon) = if self.is_btn2_playing {
            (
                outlined(
                    rgb(0xDD, 0xF3, 0xF1),
                    rgb(0xCB, 0xED, 0xE9),
                    rgb(0xB8, 0xE3, 0xDE),
                    TEAL_DEEP,
                    TEAL,
                    TEAL,
                ),
                "停止",
                Icon::Stop,
            )
        } else {
            (
                filled(TEAL, TEAL_HOVER, TEAL_DEEP, Color32::WHITE),
                "试听",
                Icon::Sound,
            )
        };
        if draw_button(
            ui,
            egui::Id::new("btn_listen"),
            r_listen,
            listen_label,
            Some(listen_icon),
            listen_style,
            !blocked && self.midi_device,
            16.5,
            10.0,
        )
        .clicked()
        {
            self.btn_listen_clicked();
        }

        // Exit
        let r_exit = rect(334.0, 622.0, 146.0, 52.0);
        if draw_button(
            ui,
            egui::Id::new("btn_exit"),
            r_exit,
            "退出",
            Some(Icon::Exit),
            secondary,
            !blocked,
            16.5,
            10.0,
        )
        .clicked()
        {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }

        // File
        let r_file = rect(20.0, 686.0, 146.0, 52.0);
        let file_style = outlined(
            Color32::WHITE,
            rgb(0xF1, 0xF3, 0xFE),
            rgb(0xE4, 0xE8, 0xFB),
            INDIGO,
            rgb(0xD5, 0xDB, 0xE4),
            rgb(0xB6, 0xBF, 0xEE),
        );
        if draw_button(
            ui,
            egui::Id::new("btn_file"),
            r_file,
            "打开文件",
            Some(Icon::Folder),
            file_style,
            !blocked,
            16.5,
            10.0,
        )
        .clicked()
        {
            self.btn_file_clicked();
        }

        // Encrypt / publish
        let r_pub = rect(177.0, 686.0, 303.0, 52.0);
        let pub_style = filled(GREEN, GREEN_HOVER, GREEN_DEEP, Color32::WHITE);
        if draw_button(
            ui,
            egui::Id::new("btn_pub"),
            r_pub,
            "加密发布",
            Some(Icon::Lock),
            pub_style,
            !blocked,
            16.5,
            10.0,
        )
        .clicked()
        {
            self.btn_publish_clicked();
        }

        // --- status bar -------------------------------------------------
        let r_status = rect(20.0, 750.0, 460.0, 24.0);
        p.rect_filled(r_status, Rounding::same(12.0), rgb(0xFA, 0xFB, 0xFD));
        p.rect_stroke(
            r_status,
            Rounding::same(12.0),
            Stroke::new(1.0_f32, rgb(0xE3, 0xE7, 0xED)),
        );
        p.text(
            egui::pos2(r_status.left() + 14.0, r_status.center().y),
            Align2::LEFT_CENTER,
            &self.status_text,
            FontId::new(12.5, FontFamily::Proportional),
            TEXT_BODY,
        );
        let (state_text, state_color) = if self.is_btn1_playing {
            if self.genshin.is_paused() {
                ("已暂停", rgb(0xD9, 0x8A, 0x1F))
            } else {
                ("演奏中", ACCENT)
            }
        } else if self.is_btn2_playing {
            ("试听中", TEAL)
        } else {
            ("待机", rgb(0x9A, 0xA4, 0xB2))
        };
        let state_galley = ui.fonts(|f| {
            f.layout_no_wrap(
                state_text.to_owned(),
                FontId::new(12.0, bold_family()),
                state_color,
            )
        });
        let sw = state_galley.size().x;
        let sx = r_status.right() - 14.0;
        p.galley(
            egui::pos2(sx - sw, r_status.center().y - state_galley.size().y / 2.0),
            state_galley,
            state_color,
        );
        p.circle_filled(
            egui::pos2(sx - sw - 9.0, r_status.center().y),
            3.5,
            state_color,
        );
    }

    // ------------------------------------------------------------------
    // Setup modal
    // ------------------------------------------------------------------

    fn ui_setup(&mut self, ctx: &egui::Context) {
        if !self.setup_open {
            return;
        }
        let form = &mut self.setup_form;
        let (save, cancel) = modal_card(ctx, "setup_modal", egui::vec2(420.0, 660.0), |ui| {
            let r = ui.max_rect();
            let p = ui.painter().clone();
            let prop = FontFamily::Proportional;

            let mut y = r.top();
            p.text(
                egui::pos2(r.left(), y),
                Align2::LEFT_TOP,
                "设置",
                FontId::new(21.0, bold_family()),
                TEXT_DARK,
            );
            y += 30.0;
            p.text(
                egui::pos2(r.left(), y),
                Align2::LEFT_TOP,
                "调整自动弹琴人偶的运行偏好",
                FontId::new(12.0, prop.clone()),
                TEXT_MUTED,
            );
            y += 22.0;
            p.line_segment(
                [egui::pos2(r.left(), y), egui::pos2(r.right(), y)],
                Stroke::new(1.0_f32, BORDER),
            );
            y += 14.0;

            // 游戏模式
            let gm_names = ["原神模式", "第五人格模式"];
            let gm_descs = ["原神键位，仅支持 21 个白键", "第五人格键位，可选开启黑键"];
            let gm = form.game_mode.clamp(0, 1) as usize;
            p.text(
                egui::pos2(r.left(), y + 5.0),
                Align2::LEFT_TOP,
                "游戏模式",
                FontId::new(14.5, prop.clone()),
                TEXT_DARK,
            );
            p.text(
                egui::pos2(r.left(), y + 26.0),
                Align2::LEFT_TOP,
                gm_descs[gm],
                FontId::new(11.5, prop.clone()),
                TEXT_MUTED,
            );
            let combo_rect = Rect::from_min_size(
                egui::pos2(r.right() - 146.0, y + 5.0),
                egui::vec2(146.0, 30.0),
            );
            ui.scope_builder(egui::UiBuilder::new().max_rect(combo_rect), |ui| {
                ui.style_mut().spacing.combo_width = 146.0;
                ui.style_mut().spacing.interact_size.y = 30.0;
                ui.style_mut().override_font_id = Some(FontId::new(13.0, prop.clone()));
                egui::ComboBox::from_id_salt("setup_game_mode")
                    .width(144.0)
                    .selected_text(gm_names[gm])
                    .show_ui(ui, |ui| {
                        for (i, name) in gm_names.iter().enumerate() {
                            ui.selectable_value(&mut form.game_mode, i as i32, *name);
                        }
                    });
            });
            y += 54.0;

            // 第五人格：开启 15 键黑键（仅第五人格模式可用）
            let is_idv = form.game_mode == 1;
            let mut idv_on = is_idv && form.idv_black_keys;
            let idv_desc = if !is_idv {
                "仅第五人格模式可用"
            } else if idv_on {
                "黑键直接映射，白键同步切换为第五人格布局"
            } else {
                "关闭时按下方黑键模式处理（忽略 / 升降）"
            };
            let row0 = Rect::from_min_size(egui::pos2(r.left(), y), egui::vec2(r.width(), 50.0));
            if toggle_row_ex(
                ui,
                egui::Id::new("tg_idv_black_keys"),
                row0,
                &mut idv_on,
                "开启 15 键黑键",
                idv_desc,
                is_idv,
            ) {
                form.idv_black_keys = idv_on;
            }
            y += 58.0;

            // 黑键模式
            let direct_black = is_idv && form.idv_black_keys;
            let bk_names = [
                "0 · 忽略黑键",
                "1 · 降低半音",
                "2 · 升高半音",
                "3 · 智能升降",
            ];
            let bk_descs = [
                "黑键不发声，与原版保持一致",
                "黑键用下方白键代替（如 C# → C）",
                "黑键用上方白键代替（如 C# → D）",
                "# 升号用上方白键，b 降号用下方白键",
            ];
            let bk = form.black_key_mode.clamp(0, 3) as usize;
            p.text(
                egui::pos2(r.left(), y + 5.0),
                Align2::LEFT_TOP,
                "黑键模式",
                FontId::new(14.5, prop.clone()),
                if direct_black { TEXT_MUTED } else { TEXT_DARK },
            );
            p.text(
                egui::pos2(r.left(), y + 26.0),
                Align2::LEFT_TOP,
                if direct_black {
                    "已开启 15 键黑键，黑键直接映射"
                } else {
                    bk_descs[bk]
                },
                FontId::new(11.5, prop.clone()),
                TEXT_MUTED,
            );
            let combo_rect = Rect::from_min_size(
                egui::pos2(r.right() - 146.0, y + 5.0),
                egui::vec2(146.0, 30.0),
            );
            ui.scope_builder(egui::UiBuilder::new().max_rect(combo_rect), |ui| {
                ui.style_mut().spacing.combo_width = 146.0;
                ui.style_mut().spacing.interact_size.y = 30.0;
                ui.style_mut().override_font_id = Some(FontId::new(13.0, prop.clone()));
                ui.add_enabled_ui(!direct_black, |ui| {
                    egui::ComboBox::from_id_salt("setup_black_key_mode")
                        .width(144.0)
                        .selected_text(bk_names[bk])
                        .show_ui(ui, |ui| {
                            for (i, name) in bk_names.iter().enumerate() {
                                ui.selectable_value(&mut form.black_key_mode, i as i32, *name);
                            }
                        });
                });
            });
            y += 54.0;

            // 日志级别
            p.text(
                egui::pos2(r.left(), y + 5.0),
                Align2::LEFT_TOP,
                "日志级别",
                FontId::new(14.5, prop.clone()),
                TEXT_DARK,
            );
            p.text(
                egui::pos2(r.left(), y + 26.0),
                Align2::LEFT_TOP,
                "数值越大，日志记录越详细",
                FontId::new(11.5, prop.clone()),
                TEXT_MUTED,
            );
            let combo_rect =
                Rect::from_min_size(egui::pos2(r.right() - 138.0, y + 5.0), egui::vec2(138.0, 30.0));
            let names = ["0 · 精简", "1 · 标准", "2 · 详细", "3 · 全部"];
            let lv = form.log_level.clamp(0, 3) as usize;
            ui.scope_builder(egui::UiBuilder::new().max_rect(combo_rect), |ui| {
                ui.style_mut().spacing.combo_width = 138.0;
                ui.style_mut().spacing.interact_size.y = 30.0;
                ui.style_mut().override_font_id = Some(FontId::new(13.0, prop.clone()));
                egui::ComboBox::from_id_salt("setup_log_level")
                    .width(136.0)
                    .selected_text(names[lv])
                    .show_ui(ui, |ui| {
                        for (i, name) in names.iter().enumerate() {
                            ui.selectable_value(&mut form.log_level, i as i32, *name);
                        }
                    });
            });
            y += 54.0;

            let row = |top: f32| Rect::from_min_size(egui::pos2(r.left(), top), egui::vec2(r.width(), 50.0));
            toggle_row(
                ui,
                egui::Id::new("tg_auto_update"),
                row(y),
                &mut form.auto_update,
                "自动更新",
                "每天检查一次更新（需先在 setting.ini 的 [update] feed 配置可用更新源）",
            );
            y += 58.0;
            toggle_row(
                ui,
                egui::Id::new("tg_global_mode"),
                row(y),
                &mut form.global_mode,
                "全局模式",
                "切到其他窗口仍继续发送按键（需用 F9 启动）",
            );
            y += 58.0;
            toggle_row(
                ui,
                egui::Id::new("tg_non_admin"),
                row(y),
                &mut form.non_admin,
                "非管理员模式",
                "不请求管理员权限启动（此模式下无法自动演奏）",
            );
            y += 58.0;
            toggle_row(
                ui,
                egui::Id::new("tg_startup_music"),
                row(y),
                &mut form.startup_music,
                "启动音乐",
                "打开软件时自动试听当前谱面",
            );
            y += 58.0;

            if form.non_admin {
                let note =
                    Rect::from_min_size(egui::pos2(r.left(), y + 2.0), egui::vec2(r.width(), 30.0));
                p.rect_filled(note, Rounding::same(8.0), rgb(0xFF, 0xF0, 0xF3));
                p.rect_stroke(
                    note,
                    Rounding::same(8.0),
                    Stroke::new(1.0_f32, rgb(0xFB, 0xD0, 0xDA)),
                );
                p.text(
                    egui::pos2(note.left() + 12.0, note.center().y),
                    Align2::LEFT_CENTER,
                    "修改此项后需关闭并重新打开软件才会生效",
                    FontId::new(11.5, prop.clone()),
                    ACCENT_DEEP,
                );
            }

            let by = r.bottom() - 36.0;
            let save_rect = Rect::from_min_size(egui::pos2(r.right() - 86.0, by), egui::vec2(86.0, 36.0));
            let cancel_rect = Rect::from_min_size(
                egui::pos2(r.right() - 86.0 - 10.0 - 78.0, by),
                egui::vec2(78.0, 36.0),
            );
            let mut save = false;
            let mut cancel = false;
            if draw_button(
                ui,
                egui::Id::new("setup_save"),
                save_rect,
                "保存",
                None,
                primary_style(),
                true,
                14.0,
                8.0,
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
                14.0,
                8.0,
            )
            .clicked()
            {
                cancel = true;
            }
            (save, cancel)
        });
        if save {
            self.save_setup();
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
                FontId::new(18.0, bold_family()),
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
                        egui::RichText::new(&dialog.text).size(14.5).color(TEXT_BODY),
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
                    DialogAction::DownloadUpdate { base_url } => {
                        update::download_in_background(
                            base_url,
                            self.ini_path.clone(),
                            self.update_tx.clone(),
                        );
                    }
                    DialogAction::RestartUpdater => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            }
        } else if secondary_clicked {
            self.dialog = None;
        }
    }
}

impl eframe::App for DomisoApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_channels(ctx);
        self.handle_dropped_files(ctx);

        let origin = ctx.screen_rect().min;
        let blocked = self.dialog.is_some() || self.setup_open;
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(BG))
            .show(ctx, |ui| {
                self.ui_main(ui, origin, blocked);
            });

        self.ui_setup(ctx);
        self.ui_dialog(ctx);

        ctx.request_repaint_after(Duration::from_millis(16));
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
            p.rect_filled(r, Rounding::same(rounding), Color32::from_black_alpha(alpha));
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
    let resp = ui.interact(rect, id, if enabled { Sense::click() } else { Sense::hover() });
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
        f.layout_no_wrap(label.to_owned(), FontId::new(font_size, bold_family()), fg)
    });
    let tw = galley.size().x;
    let th = galley.size().y;
    let (iw, gap) = (18.0f32, 8.0f32);
    let total = if icon.is_some() { iw + gap + tw } else { tw };
    let start_x = r.center().x - total / 2.0;
    if let Some(ic) = icon {
        paint_icon(p, ic, egui::pos2(start_x + iw / 2.0, r.center().y), fg);
    }
    let tx = if icon.is_some() { start_x + iw + gap } else { start_x };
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

fn toggle_row(
    ui: &mut egui::Ui,
    id: egui::Id,
    rect: Rect,
    checked: &mut bool,
    title: &str,
    desc: &str,
) -> bool {
    toggle_row_ex(ui, id, rect, checked, title, desc, true)
}

/// Toggle row with an `enabled` flag; a disabled row is dimmed and ignores clicks.
#[allow(clippy::too_many_arguments)]
fn toggle_row_ex(
    ui: &mut egui::Ui,
    id: egui::Id,
    rect: Rect,
    checked: &mut bool,
    title: &str,
    desc: &str,
    enabled: bool,
) -> bool {
    let resp = ui.interact(
        rect,
        id,
        if enabled { Sense::click() } else { Sense::hover() },
    );
    let hovered = enabled && resp.hovered();
    if enabled && resp.clicked() {
        *checked = !*checked;
    }
    let on = *checked;
    let p = ui.painter();
    let bg = if hovered {
        rgb(0xF1, 0xF4, 0xF8)
    } else {
        rgb(0xF6, 0xF8, 0xFB)
    };
    p.rect_filled(rect, Rounding::same(10.0), bg);
    if hovered {
        p.rect_stroke(
            rect,
            Rounding::same(10.0),
            Stroke::new(1.0_f32, rgb(0xE3, 0xE7, 0xEE)),
        );
    }
    p.text(
        egui::pos2(rect.left() + 14.0, rect.top() + 17.0),
        Align2::LEFT_CENTER,
        title,
        FontId::new(14.5, FontFamily::Proportional),
        if enabled { TEXT_DARK } else { TEXT_MUTED },
    );
    p.text(
        egui::pos2(rect.left() + 14.0, rect.top() + 36.0),
        Align2::LEFT_CENTER,
        desc,
        FontId::new(11.5, FontFamily::Proportional),
        TEXT_MUTED,
    );
    let sw = Rect::from_min_size(
        egui::pos2(rect.right() - 14.0 - 40.0, rect.center().y - 11.0),
        egui::vec2(40.0, 22.0),
    );
    let switch_on_color = if enabled {
        ACCENT
    } else {
        rgb(0xDD, 0xE1, 0xE8)
    };
    p.rect_filled(
        sw,
        Rounding::same(11.0),
        if on {
            switch_on_color
        } else {
            rgb(0xCD, 0xD4, 0xDE)
        },
    );
    let kx = if on { sw.right() - 11.0 } else { sw.left() + 11.0 };
    p.circle_filled(egui::pos2(kx, sw.center().y), 8.0, Color32::WHITE);
    enabled && resp.clicked()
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
    let mut result: Option<R> = None;
    egui::Area::new(egui::Id::new(id))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (full, _) = ui.allocate_exact_size(screen.size(), Sense::click());
            let card = Rect::from_center_size(full.center(), size);
            {
                let p = ui.painter();
                p.rect_filled(full, 0.0, Color32::from_rgba_unmultiplied(15, 23, 42, 110));
                paint_card(p, card, 16.0, Color32::WHITE, Some((rgb(0xE6, 0xEA, 0xF0), 1.0)), true);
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

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let cjk_candidates = [
        "C:\\Windows\\Fonts\\msyh.ttc",
        "C:\\Windows\\Fonts\\simhei.ttf",
        "C:\\Windows\\Fonts\\simsun.ttc",
    ];
    for path in cjk_candidates {
        if let Ok(data) = std::fs::read(path) {
            fonts
                .font_data
                .insert("cjk".to_string(), egui::FontData::from_owned(data));
            if let Some(fam) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                fam.push("cjk".to_string());
            }
            if let Some(fam) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
                fam.push("cjk".to_string());
            }
            break;
        }
    }
    if let Ok(data) = std::fs::read("C:\\Windows\\Fonts\\consola.ttf") {
        fonts
            .font_data
            .insert("consolas".to_string(), egui::FontData::from_owned(data));
        if let Some(fam) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
            fam.insert(0, "consolas".to_string());
        }
    }

    // "bold" family: Segoe UI Semibold / YaHei Bold fallback to the defaults.
    let default_prop = fonts
        .families
        .get(&egui::FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut bold_ids: Vec<String> = Vec::new();
    if let Ok(data) = std::fs::read("C:\\Windows\\Fonts\\seguisb.ttf") {
        fonts
            .font_data
            .insert("latin_semibold".to_string(), egui::FontData::from_owned(data));
        bold_ids.push("latin_semibold".to_string());
    }
    if let Ok(data) = std::fs::read("C:\\Windows\\Fonts\\msyhbd.ttc") {
        fonts
            .font_data
            .insert("cjk_bold".to_string(), egui::FontData::from_owned(data));
        bold_ids.push("cjk_bold".to_string());
    }
    bold_ids.extend(default_prop);
    fonts.families.insert(bold_family(), bold_ids);

    ctx.set_fonts(fonts);
}

fn load_icon_rgba() -> Option<(Vec<u8>, u32, u32)> {
    let img = image::load_from_memory(include_bytes!("../assets/icon.ico"))
        .ok()?
        .to_rgba8();
    let (w, h) = (img.width(), img.height());
    Some((img.into_raw(), w, h))
}

pub fn load_window_icon() -> Option<egui::IconData> {
    let (rgba, width, height) = load_icon_rgba()?;
    Some(egui::IconData {
        rgba,
        width,
        height,
    })
}

fn build_tray() -> Option<TrayIcon> {
    let (rgba, w, h) = load_icon_rgba()?;
    let icon = tray_icon::Icon::from_rgba(rgba, w, h).ok()?;

    let version_item = MenuItem::with_id(
        "version",
        format!("版本 v{}", meta::VERSION),
        false,
        None,
    );
    let setup_item = MenuItem::with_id("setup", "设置…", true, None);
    let github_item = MenuItem::with_id("github", "GitHub 主页", true, None);
    let donate_item = MenuItem::with_id("donate", "捐助作者", true, None);
    let history_item = MenuItem::with_id("history", "更新历史", true, None);
    let exit_item = MenuItem::with_id("exit", "退出", true, None);

    let menu = Menu::new();
    let _ = menu.append(&version_item);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&setup_item);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&github_item);
    let _ = menu.append(&donate_item);
    let _ = menu.append(&history_item);
    let _ = menu.append(&exit_item);

    TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip(meta::NAME_ZH)
        .with_icon(icon)
        .with_menu_on_left_click(false)
        .build()
        .ok()
}

fn open_history() {
    let dir = std::env::temp_dir().join("domiso");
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
            .with_inner_size([WIN_W, WIN_H])
            .with_decorations(false)
            .with_always_on_top()
            .with_resizable(false)
            .with_title(meta::NAME_ZH)
            .with_icon(load_window_icon().unwrap_or_default()),
        ..Default::default()
    };
    eframe::run_native(
        meta::NAME_ZH,
        options,
        Box::new(|cc| Ok(Box::new(DomisoApp::new(cc)))),
    )
}