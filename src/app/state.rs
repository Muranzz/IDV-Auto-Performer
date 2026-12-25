//! Application state structs and construction (`AssistantApp::new`).

use super::*;

/// Bundled sheets in unencrypted UTF-8 text `.dms` format. On first run they
/// are released into the `乐谱` folder so every sheet (including these) has a
/// single source of truth: the folder on disk. Legacy `.txt` files already on
/// disk are never overwritten or migrated. Source MIDIs, licenses and per-piece
/// conversion recipes live under `tools/midi_sources/` and `tools/builtin_recipes.py`.
pub const BUILTIN_SHEETS: [(&str, &str, &str); 7] = [
    (
        "致爱丽丝",
        "致爱丽丝.dms",
        include_str!("../../assets/builtin_sheets/fur_elise.dms"),
    ),
    (
        "G大调小步舞曲",
        "G大调小步舞曲.dms",
        include_str!("../../assets/builtin_sheets/minuet_g.dms"),
    ),
    (
        "欢乐颂",
        "欢乐颂.dms",
        include_str!("../../assets/builtin_sheets/ode_to_joy.dms"),
    ),
    (
        "C大调前奏曲（BWV 846）",
        "C大调前奏曲（BWV 846）.dms",
        include_str!("../../assets/builtin_sheets/prelude_c.dms"),
    ),
    (
        "月光奏鸣曲第一乐章（Op.27 No.2）",
        "月光奏鸣曲第一乐章（Op.27 No.2）.dms",
        include_str!("../../assets/builtin_sheets/moonlight_1.dms"),
    ),
    (
        "悲怆奏鸣曲第二乐章（Op.13）",
        "悲怆奏鸣曲第二乐章（Op.13）.dms",
        include_str!("../../assets/builtin_sheets/pathetique_2.dms"),
    ),
    (
        "圣母颂（巴赫／古诺）",
        "圣母颂（巴赫／古诺）.dms",
        include_str!("../../assets/builtin_sheets/ave_maria.dms"),
    ),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SheetMode {
    Normal,
    Cipher,
}

/// Editable copy of the persisted settings shown inside the setup modal.
/// Nothing is written back to `Settings` / `setting.ini` until the user saves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SetupForm {
    pub config: Settings,
    pub ui_theme: UiTheme,
    pub default_show_keys: bool,
    pub follow_text_mode: usize,
    pub stack_chords: bool,
}

impl SetupForm {
    pub(super) fn load(ini: &IniFile) -> Self {
        let mut config = Settings::from_ini(ini);
        config.mirror = update::normalize_mirror(config.mirror);
        config.log_level = config.log_level.clamp(0, 3);
        if !(0..=127).contains(&config.instrument) {
            config.instrument = 0;
        }
        Self {
            config,
            ui_theme: UiTheme::from_ini(ini.get("ui", "theme").unwrap_or("dark")),
            default_show_keys: ini.get_bool("ui", "showKeysDefault", true),
            follow_text_mode: crate::score_view::FollowTextMode::from_ini(
                ini.get("ui", "followTextMode").unwrap_or("staff"),
            )
            .index(),
            stack_chords: ini.get_bool("ui", "stackChords", false),
        }
    }
    pub(super) fn write(&self, ini: &mut IniFile) {
        self.config.write_options(ini);
        ini.set("ui", "theme", self.ui_theme.ini_str());
        ini.set("ui", "showKeysDefault", b01(self.default_show_keys));
        ini.set(
            "ui",
            "followTextMode",
            crate::score_view::FollowTextMode::from_index(self.follow_text_mode).ini_str(),
        );
        ini.set("ui", "stackChords", b01(self.stack_chords));
    }
    pub(super) fn reset_page(&mut self, page: usize) {
        let d = Self::load(&IniFile::default());
        let c = &mut self.config;
        let v = &mut c.view;
        let defaults = d.config;
        let view = defaults.view;
        match page {
            0 => {
                self.ui_theme = d.ui_theme;
                v.topmost = view.topmost;
                c.close_to_tray = defaults.close_to_tray;
            }
            1 => {
                self.default_show_keys = d.default_show_keys;
                self.follow_text_mode = d.follow_text_mode;
                self.stack_chords = d.stack_chords;
                v.auto_scroll = view.auto_scroll;
                v.click_seek = view.click_seek;
                v.follow_on_start = view.follow_on_start;
            }
            2 => c.cues = defaults.cues,
            3 => {
                c.global_mode = defaults.global_mode;
                c.non_admin = defaults.non_admin;
                c.instrument = defaults.instrument;
                c.startup_music = defaults.startup_music;
                v.speed_index = view.speed_index;
                v.loop_enabled = view.loop_enabled;
            }
            4 => {
                v.library_filter = view.library_filter;
                v.remember_last = view.remember_last;
                v.double_listen = view.double_listen;
                v.show_format = view.show_format;
                v.show_tip = view.show_tip;
            }
            5 => c.import = defaults.import,
            6 => {
                c.mirror = defaults.mirror;
                c.log_level = defaults.log_level;
                c.auto_update = defaults.auto_update;
                c.update_feed = defaults.update_feed;
                c.update_proxy = defaults.update_proxy;
            }
            _ => {}
        }
    }

    pub(super) fn validate(&self, previous: &Settings) -> Result<(), (usize, &'static str)> {
        let cfg = &self.config;
        let bpm = cfg.import.bpm.trim();
        if !bpm.is_empty()
            && !bpm
                .parse::<f64>()
                .is_ok_and(|n| (31.0..=599.0).contains(&n))
        {
            return Err((5, "BPM 请填写 31 至 599，或留空使用原曲速度"));
        }
        for (value, old) in [
            (&cfg.update_feed, &previous.update_feed),
            (&cfg.update_proxy, &previous.update_proxy),
        ] {
            if value == old || value.trim().is_empty() {
                continue;
            }
            if value.contains(['\n', '\r'])
                || !value.split(';').any(|v| !v.trim().is_empty())
                || value
                    .split(';')
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                    .any(|v| {
                        v.strip_prefix("https://")
                            .or_else(|| v.strip_prefix("http://"))
                            .map_or(true, |s| {
                                s.starts_with('/')
                                    || s.is_empty()
                                    || s.contains(char::is_whitespace)
                            })
                    })
            {
                return Err((6, "请输入完整的 HTTP 或 HTTPS 地址，多个地址用英文分号隔开"));
            }
        }
        Ok(())
    }
}

/// What clicking the main window's close button should do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CloseAction {
    /// Keep the process and playback alive in the notification area.
    HideToTray,
    /// Terminate the process (tray "退出" always does this).
    Exit,
}

/// Resolve the close-button behaviour from the saved preference. When no tray
/// icon could be created there is nowhere to hide, so fall back to exiting.
pub(super) fn close_action(has_tray: bool, close_to_tray: bool) -> CloseAction {
    if has_tray && close_to_tray {
        CloseAction::HideToTray
    } else {
        CloseAction::Exit
    }
}

/// Tray window item is a single toggle reflecting the live window state, so
/// "显示主窗口" is never offered while the main window is already visible.
pub(super) fn tray_window_item_label(hidden_to_tray: bool) -> &'static str {
    if hidden_to_tray {
        "显示主窗口"
    } else {
        "隐藏到托盘"
    }
}

#[derive(Clone)]
pub(super) enum DialogAction {
    DownloadUpdate { source: UpdateSource },
    RestartUpdater,
    RecycleSheet(library::DeleteTarget),
}

#[derive(Clone)]
pub(super) struct Dialog {
    pub(super) title: String,
    pub(super) text: String,
    pub(super) yes_no: bool,
    pub(super) action: Option<DialogAction>,
}

impl Dialog {
    pub(super) fn info(title: &str, text: &str) -> Self {
        Dialog {
            title: title.to_string(),
            text: text.to_string(),
            yes_no: false,
            action: None,
        }
    }
}

/// Practice session controls: speed multiplier, loop toggle, section practice
/// range (in beats) and the idle/last-stopped cursor position on the timeline.
#[derive(Debug, Clone)]
pub(super) struct PracticeState {
    pub(super) speed: f32,
    pub(super) loop_enabled: bool,
    pub(super) section_enabled: bool,
    /// Start beat (text field; blank/unparseable = 0).
    pub(super) section_start_beat: String,
    /// End beat (text field; blank/unparseable/<=start = track end).
    pub(super) section_end_beat: String,
    /// Cursor position when idle or after stopping, in source ms.
    pub(super) idle_cursor_ms: i64,
}

impl Default for PracticeState {
    fn default() -> Self {
        Self {
            speed: 1.0,
            loop_enabled: false,
            section_enabled: false,
            section_start_beat: String::new(),
            section_end_beat: String::new(),
            idle_cursor_ms: 0,
        }
    }
}

impl PracticeState {
    /// Effective `[start_ms, end_ms)` practice range (full track when section
    /// practice is disabled). Uses `crate::practice::normalize_range` invariants.
    pub(super) fn range_ms(&self, total_ms: i64, score: &crate::sheet::Score) -> (i64, i64) {
        let total_ms = total_ms.max(1);
        if !self.section_enabled {
            return (0, total_ms);
        }
        let b0 = self
            .section_start_beat
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
            .max(0.0);
        let s_ms = score.beat_ms(b0);
        let e_opt = self
            .section_end_beat
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && *v > b0)
            .map(|b| score.beat_ms(b));
        practice::normalize_range(total_ms, s_ms, e_opt)
    }

    /// Loop window `(loop_start_ms, loop_end_ms)` for `set_loop`. Outside
    /// section practice the whole song loops from 0 to the end (`None`).
    pub(super) fn loop_bounds(
        &self,
        total_ms: i64,
        score: &crate::sheet::Score,
    ) -> (i64, Option<i64>) {
        if self.section_enabled {
            let (s, e) = self.range_ms(total_ms, score);
            (s, Some(e))
        } else {
            (0, None)
        }
    }

    /// Initial playback options when pressing Play / Listen. The initial
    /// position may be the idle cursor (resume from stop / manual seek) inside
    /// the practice range; `sync_practice_options` / `set_loop` then sets the
    /// loop window to the section start so loops wrap to section start.
    pub(super) fn play_options(&self, total_ms: i64, score: &crate::sheet::Score) -> PlayOptions {
        let (s, e) = self.range_ms(total_ms, score);
        let start_pos = self.idle_cursor_ms.clamp(s, e.saturating_sub(1).max(s));
        PlayOptions {
            speed: practice::normalize_speed(self.speed),
            loop_enabled: self.loop_enabled,
            start_ms: start_pos,
            end_ms: if self.section_enabled { Some(e) } else { None },
        }
    }
}

#[cfg(test)]
mod practice_state_tests {
    use super::*;

    #[test]
    fn section_range_converts_beats_and_handles_open_end() {
        let mut p = PracticeState {
            section_enabled: true,
            section_start_beat: "4".into(),
            section_end_beat: "12".into(),
            ..Default::default()
        };
        // bpm 100 -> 600 ms/beat: beats 4..12 => 2400..7200 ms.
        assert_eq!(
            p.range_ms(60_000, &parse_sheet("bpm=100", 0).score),
            (2400, 7200)
        );
        assert_eq!(
            p.loop_bounds(60_000, &parse_sheet("bpm=100", 0).score),
            (2400, Some(7200))
        );
        p.section_end_beat.clear();
        assert_eq!(
            p.range_ms(60_000, &parse_sheet("bpm=100", 0).score),
            (2400, 60_000)
        );
        // end <= start falls back to track end
        p.section_end_beat = "2".into();
        assert_eq!(
            p.range_ms(60_000, &parse_sheet("bpm=100", 0).score),
            (2400, 60_000)
        );
    }

    #[test]
    fn full_track_play_options_use_idle_cursor_and_loop_from_zero() {
        let mut p = PracticeState {
            loop_enabled: true,
            idle_cursor_ms: 5000,
            ..Default::default()
        };
        let opts = p.play_options(60_000, &parse_sheet("bpm=100", 0).score);
        assert_eq!(opts.start_ms, 5000);
        assert!(opts.loop_enabled);
        assert_eq!(opts.end_ms, None);
        assert_eq!(
            p.loop_bounds(60_000, &parse_sheet("bpm=100", 0).score),
            (0, None)
        );
        p.section_enabled = true;
        p.section_start_beat = "2".into();
        p.section_end_beat = "4".into();
        // Section is beats 2..4 (1200..2400 ms); idle cursor 5000 ms is past
        // the end and clamps to just before the section end boundary.
        let opts2 = p.play_options(60_000, &parse_sheet("bpm=100", 0).score);
        assert_eq!(opts2.start_ms, 2399);
        assert_eq!(opts2.end_ms, Some(2400));
    }
}

/// Top-level state of the single UI thread.
///
/// Everything here is owned by the egui thread; the background workers
/// (library scanner, update checker/downloader, tray thread, hotkey poller)
/// never touch these fields directly and instead report back through the
/// `*_rx` channels, which are drained once per frame in [`poll_channels`].
pub struct AssistantApp {
    pub(super) ini_path: PathBuf,
    pub(super) settings: Settings,
    pub(super) sheet_mode: SheetMode,
    /// Full document text shown in the editor / raw-text tab. For unencrypted
    /// text sheets (`PlainTxt` or `TextDms`) it is editable; for binary DoMiSo
    /// `Cipher` sheets it is a read-only reconstruction (`comment + divider + body`).
    pub(super) plain_content: String,
    /// Canonical playable body derived from `plain_content` (post-`======`
    /// section when a divider exists). Both `parse_sheet` and the follow-score
    /// preview consume this exact string.
    pub(super) sheet_content: String,
    /// Unencrypted source layout on disk, used to choose the save serializer.
    pub(super) source_kind: crate::sheet_io::SheetSourceKind,
    /// Metadata/comment lines above the `======` divider, preserved across saves.
    pub(super) comment_header: String,
    pub(super) parsed: ParsedSheet,
    pub(super) instrument: u8,
    pub(super) midi: NotePlayer,
    pub(super) midi_device: bool,
    pub(super) is_btn2_playing: bool,
    pub(super) player: IdvPlayer,
    pub(super) is_btn1_playing: bool,
    pub(super) status_text: String,
    pub(super) dialog: Option<Dialog>,
    pub(super) setup_open: bool,
    pub(super) setup_category: usize,
    pub(super) setup_form: SetupForm,
    pub(super) tray: Option<TrayRuntime>,
    pub(super) tray_evt_rx: Receiver<TrayMsg>,
    pub(super) hotkey_rx: Receiver<Hotkey>,
    pub(super) hotkey_stop: Arc<AtomicBool>,
    pub(super) update_tx: Sender<UpdateEvent>,
    pub(super) update_rx: Receiver<UpdateEvent>,
    /// Left-pane recursive sheet library (in-memory index + search state).
    pub(super) library: LibraryView,
    /// Metadata cache shared with the background scanner.
    pub(super) library_cache: HashMap<PathBuf, CachedMeta>,
    pub(super) library_rx: Option<Receiver<library::ScanOutput>>,
    pub(super) rescan_after_scan: bool,
    pub(super) pending_select: Option<String>,
    /// Currently opened sheet (relative key inside the library + absolute path).
    pub(super) current_rel: Option<String>,
    pub(super) current_path: Option<PathBuf>,
    /// True when the editable text differs from the file on disk.
    pub(super) dirty: bool,
    pub(super) editing: bool,
    /// Set after the one-shot startup chime has been considered, so it never
    /// replays when the library finishes refreshing.
    pub(super) startup_music_started: bool,
    pub(super) was_focused: bool,
    /// Decoded `assets/icon.png` shown in the title bar / empty state.
    pub(super) icon_tex: Option<egui::TextureHandle>,
    /// True while the main window is hidden in the system tray.
    pub(super) hidden_to_tray: bool,
    /// Window "always on top" (置顶) toggle. Off by default.
    pub(super) always_on_top: bool,
    /// Set when the user really wants to quit (tray "退出" or no tray).
    pub(super) quitting: bool,
    /// Practice controls (speed, loop, section range, seek cursor).
    pub(super) practice: PracticeState,
    /// Experimental MIDI import modal state.
    pub(super) midi_form: MidiImportForm,
    pub(super) dms_export: Option<dms_export::DmsExport>,
    /// Active UI palette theme (live-previewed in settings, persisted in ini).
    pub(super) ui_theme: UiTheme,
    /// Theme active when the settings modal was opened (cancel rollback target).
    pub(super) setup_initial_ui_theme: UiTheme,
    /// Whether the 36-key drawer below the practice transport is expanded now.
    pub(super) show_key_preview: bool,
    pub(super) setup_error: Option<String>,
    /// Score card tab: true = card-based jianpu preview, false = raw text view.
    pub(super) score_follow_view: bool,
    /// Display mode of the follow score grid (五线谱 / 按键映射 / 乐谱样式).
    pub(super) follow_text_mode: crate::score_view::FollowTextMode,
    /// Transient click-press flash on the 36-key drawer (midi, click instant).
    pub(super) key_click_flash: Option<(u8, std::time::Instant)>,
    /// Whether the `⋯` sheet-actions popup menu is open.
    pub(super) score_more_open: bool,
    /// 简谱和弦纵排。
    pub(super) stack_chords: bool,
    /// 当前跟谱模式下按实际可用宽度排版的卡片。
    pub(super) follow_grid: Option<follow_grid::FollowGrid>,
    pub(super) previews: [Option<(u32, Arc<crate::score_view::ScorePreview>)>; 3],
    pub(super) keys: practice::KeyIndex,
    pub(super) cursor_selected: bool,
    pub(super) follow_last_mi: Option<usize>,
    /// Whether the previous frame had live transport for score-follow.
    pub(super) follow_was_live: bool,
}

impl AssistantApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = &cc.egui_ctx;
        let ini_path = PathBuf::from("setting.ini");
        let ini_boot = IniFile::load(&ini_path);
        let setup_form = SetupForm::load(&ini_boot);
        let ui_theme = setup_form.ui_theme;
        let follow_text_mode =
            crate::score_view::FollowTextMode::from_index(setup_form.follow_text_mode);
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
        let midi = NotePlayer::new();
        let midi_device = midi.has_device();
        let (update_tx, update_rx) = mpsc::channel();
        update::check_in_background(settings.clone(), ini_path.clone(), update_tx.clone());

        let hotkey_stop = Arc::new(AtomicBool::new(false));
        let hotkey_rx = hotkeys::spawn(hotkey_stop.clone());

        let tray = build_tray();
        let sample = build_sample_sheet();
        let sample_body = sheet_io::playable_body(&sample);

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
        library.only_pinned = view.library_filter == 1;
        library.recent_first = view.library_filter == 2;

        let mut app = AssistantApp {
            ini_path,
            settings,
            sheet_mode: SheetMode::Normal,
            plain_content: sample,
            sheet_content: sample_body,
            source_kind: sheet_io::SheetSourceKind::PlainTxt,
            comment_header: String::new(),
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
            setup_category: 0,
            setup_form: setup_form.clone(),
            setup_error: None,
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
            pending_select: if !view.remember_last || last_rel.is_empty() {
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
            always_on_top: view.topmost,
            quitting: false,
            practice: PracticeState {
                speed: SPEED_PRESETS[view.speed_index],
                loop_enabled: view.loop_enabled,
                ..Default::default()
            },
            midi_form: MidiImportForm::default(),
            dms_export: None,
            ui_theme,
            setup_initial_ui_theme: ui_theme,
            show_key_preview: setup_form.default_show_keys,
            score_follow_view: view.follow_on_start,
            follow_text_mode,
            key_click_flash: None,
            score_more_open: false,
            stack_chords: setup_form.stack_chords,
            follow_grid: None,
            previews: Default::default(),
            keys: Default::default(),
            cursor_selected: false,
            follow_last_mi: None,
            follow_was_live: false,
        };
        app.start_scan(ctx);
        app
    }
}

#[cfg(test)]
mod setup_tests {
    use super::*;

    #[test]
    fn preferences_round_trip_without_changing_library_or_update_history() {
        let mut ini=IniFile::parse("[library]\npinned=keep.dms\nlast=first.dms\nseeded=1\n[update]\nlast=20261220\n[extra]\ncustom=42");
        let mut form = SetupForm::load(&ini);
        form.ui_theme = UiTheme::WarmPaper;
        form.stack_chords = true;
        form.follow_text_mode = 2;
        form.default_show_keys = false;
        let c = &mut form.config;
        c.global_mode = true;
        c.non_admin = true;
        c.close_to_tray = false;
        c.auto_update = false;
        c.startup_music = false;
        c.mirror = 12;
        c.instrument = 35;
        c.log_level = 3;
        c.update_feed = "https://example.com/;https://example.org".into();
        c.update_proxy = "https://proxy.example.org/".into();
        c.cues = crate::settings::CueOptions {
            predict: true,
            position: 2,
            lead_ms: 500,
            split_held: true,
            attack_ms: 250,
            ruler: false,
        };
        c.view = crate::settings::ViewOptions {
            auto_scroll: false,
            click_seek: false,
            follow_on_start: false,
            topmost: true,
            remember_last: false,
            library_filter: 2,
            double_listen: false,
            show_format: false,
            show_tip: false,
            speed_index: 5,
            loop_enabled: true,
        };
        c.import = crate::settings::ImportDefaults {
            all_tracks: true,
            channel: 13,
            mode: 2,
            grid: 8,
            transpose: 4,
            key: 9,
            bpm: "93.5".into(),
            fold: false,
            sustain: true,
            triplets: false,
        };
        let original = form.clone();
        form.write(&mut ini);
        let loaded = IniFile::parse(&ini.to_string());
        assert_eq!(SetupForm::load(&loaded), form);
        for (section, key, value) in [
            ("library", "last", "first.dms"),
            ("library", "pinned", "keep.dms"),
            ("library", "seeded", "1"),
            ("update", "last", "20261220"),
            ("extra", "custom", "42"),
        ] {
            assert_eq!(loaded.get(section, key), Some(value));
        }
        form.reset_page(2);
        let mut expected = original.clone();
        expected.config.cues = Default::default();
        assert_eq!(form, expected);
        for page in 0..7 {
            form.reset_page(page);
        }
        let mut defaults = SetupForm::load(&IniFile::default());
        defaults.config.last_update = "20261220".to_owned();
        assert_eq!(form, defaults);
    }

    #[test]
    fn old_files_and_invalid_indices_use_safe_defaults() {
        let old = SetupForm::load(&IniFile::parse(
            "[ui]\ntheme=light\nfollowTextMode=key\nshowKeysDefault=0\n[update]\ninst=44",
        ));
        assert_eq!(old.ui_theme, UiTheme::WarmPaper);
        assert_eq!(old.follow_text_mode, 1);
        assert!(!old.default_show_keys);
        assert_eq!(old.config.instrument, 44);
        assert_eq!(old.config.cues, Default::default());
        let bad=SetupForm::load(&IniFile::parse("[ui]\nattackMs=0\npredictionPosition=3\npredictionLeadMs=-1\n[library]\ndefaultFilter=6\n[practice]\nspeedIndex=100\n[midiImport]\nchannel=-1\nkey=13\nmode=8\nbpm=NaN\ntranspose=5\ngrid=3\n[update]\nmirror=-2"));
        assert_eq!(bad, SetupForm::load(&IniFile::default()));
    }

    #[test]
    fn validation_reports_the_right_page_and_keeps_legacy_addresses() {
        let mut f = SetupForm::load(&IniFile::parse("[update]\nproxy=old-proxy"));
        let old = f.config.clone();
        assert_eq!(f.validate(&old), Ok(()));
        for bpm in ["30", "600", "NaN", "∞", "abc"] {
            f.config.import.bpm = bpm.into();
            assert_eq!(f.validate(&old).unwrap_err().0, 5);
        }
        f.config.import.bpm = " 120.5 ".into();
        for url in [
            "https://",
            "file://example.com",
            "https://a;bad",
            "https://a\nx=1",
            "https:///x",
        ] {
            f.config.update_feed = url.into();
            assert_eq!(f.validate(&old).unwrap_err().0, 6);
        }
        f.config.update_feed = "https://example.com; http://localhost:8020/".into();
        assert_eq!(f.validate(&old), Ok(()));
    }
}

#[cfg(test)]
mod builtin_dms_tests {
    use super::*;

    #[test]
    fn builtin_dms_seeds_are_plain_text_dms_and_match_legacy_txt_timeline() {
        let legacy: [&str; 7] = [
            include_str!("../../assets/builtin_sheets/fur_elise.txt"),
            include_str!("../../assets/builtin_sheets/minuet_g.txt"),
            include_str!("../../assets/builtin_sheets/ode_to_joy.txt"),
            include_str!("../../assets/builtin_sheets/prelude_c.txt"),
            include_str!("../../assets/builtin_sheets/moonlight_1.txt"),
            include_str!("../../assets/builtin_sheets/pathetique_2.txt"),
            include_str!("../../assets/builtin_sheets/ave_maria.txt"),
        ];
        for (i, (title, file_name, content)) in BUILTIN_SHEETS.iter().enumerate() {
            assert!(
                file_name.ends_with(".dms"),
                "{file_name} should default to .dms"
            );
            let bytes = content.as_bytes();
            assert!(!encrypt::is_dms_bytes(bytes));
            assert!(encrypt::has_publish_mark(content));
            let loaded = sheet_io::load_from_bytes(bytes)
                .unwrap_or_else(|e| panic!("{title} failed to load as text dms: {e}"));
            assert!(!loaded.encrypted);
            assert_eq!(loaded.kind, sheet_io::SheetSourceKind::TextDms);

            let from_dms = parse_sheet(&loaded.body, 0);
            let from_txt = parse_sheet(&sheet_io::playable_body(legacy[i]), 0);
            assert_eq!(
                from_dms.note_count, from_txt.note_count,
                "{title} note count changed"
            );
            assert_eq!(
                from_dms.fit_count, from_txt.fit_count,
                "{title} fit count changed"
            );
            assert_eq!(from_dms.total_beats, from_txt.total_beats);
            assert_eq!(
                from_dms.notes, from_txt.notes,
                "{title} PlayNote timeline changed"
            );
            assert_eq!(
                from_dms.timeline.map, from_txt.timeline.map,
                "{title} MIDI timeline changed"
            );
        }
    }
}
