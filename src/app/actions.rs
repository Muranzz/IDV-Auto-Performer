//! Non-painting actions: library scanning, sheet load/save/export, playback
//! control, encrypted publishing, settings persistence, tray sync and channel polling.

use super::*;

impl AssistantApp {
    /// Spawn the recursive folder scan on a background thread. Parsing happens
    /// once per changed file; unchanged files come from `library_cache`.
    pub(super) fn start_scan(&mut self, ctx: &egui::Context) {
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
    pub(super) fn poll_library(&mut self, ctx: &egui::Context) {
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
                            self.open_sheet(&rel, had_pending || self.dirty);
                        }
                    }
                    None if !self.dirty => self.clear_current_sheet(),
                    None => {}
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

    pub(super) fn request_rescan(&mut self, ctx: &egui::Context) {
        if self.library.scanning {
            self.rescan_after_scan = true;
        } else {
            self.start_scan(ctx);
        }
    }

    /// Open a sheet from the library by its relative key. When `save_prev` is
    /// true and the current sheet has unsaved edits, those edits are written
    /// back first (so switching never loses changes).
    pub(super) fn open_sheet(&mut self, rel: &str, save_prev: bool) {
        if self.current_rel.as_deref() == Some(rel) && self.current_path.is_some() {
            return;
        }
        if save_prev && self.dirty && !self.save_current_sheet() {
            return;
        }
        let Some(entry) = self.library.entry(rel).cloned() else {
            return;
        };
        self.do_play_stop();
        self.midi.reset();
        self.is_btn2_playing = false;
        if !self.load_sheet_file(&entry.abs_path) {
            return;
        }
        self.current_rel = Some(entry.rel_path.clone());
        self.library.record_recent(&entry.rel_path);
        self.current_path = Some(entry.abs_path.clone());
        self.dirty = false;
        self.editing = false;
        self.practice.idle_cursor_ms = 0;
        self.cursor_selected = false;
        self.save_last_opened();
    }

    fn clear_current_sheet(&mut self) {
        self.do_play_stop();
        self.midi.reset();
        self.current_rel = None;
        self.current_path = None;
        self.plain_content.clear();
        self.sheet_content.clear();
        self.sheet_mode = SheetMode::Normal;
        self.source_kind = sheet_io::SheetSourceKind::PlainTxt;
        self.comment_header.clear();
        self.parsed = ParsedSheet::default();
        self.midi.timeline = self.parsed.timeline.clone();
        self.previews = Default::default();
        self.follow_grid = None;
        self.keys = Default::default();
        self.follow_last_mi = None;
        self.practice.idle_cursor_ms = 0;
        self.cursor_selected = false;
        self.status_text.clear();
        self.dirty = false;
        self.editing = false;
    }

    fn checked_delete_target(&self, rel: &str) -> Result<library::DeleteTarget, String> {
        if self.dirty && self.current_rel.as_deref() == Some(rel) {
            return Err("这份乐谱有未保存的编辑。请先保存，再移到回收站。".into());
        }
        let entry = self
            .library
            .entry(rel)
            .ok_or("乐谱已不在列表中，请刷新后重试。")?;
        library::DeleteTarget::checked(&self.library.root, entry)
    }

    pub(super) fn ask_recycle_sheet(&mut self, rel: &str) {
        match self.checked_delete_target(rel) {
            Ok(target) => {
                self.dialog = Some(Dialog {
                    title: "删除乐谱".into(),
                    text: format!(
                    "将以下文件移到系统回收站？\n\n{rel}\n\n可以从回收站还原文件，再刷新乐谱库。"
                ),
                    yes_no: true,
                    action: Some(DialogAction::RecycleSheet(target)),
                })
            }
            Err(e) => self.show_msg("无法删除", &e),
        }
    }

    pub(super) fn recycle_library_sheet(
        &mut self,
        target: library::DeleteTarget,
        ctx: &egui::Context,
    ) {
        let rel = &target.rel;
        let result = self.checked_delete_target(rel).and_then(|now| {
            if now != target {
                return Err("乐谱已发生变化，请刷新后重新确认。".into());
            }
            win::recycle_sheet(&target.path)
        });
        if let Err(e) = result {
            self.show_msg("未移到回收站", &e);
            return;
        }
        // 丢弃删除前已经开始的扫描，防止旧结果重新选中已移除的谱。
        self.library_rx = None;
        self.library.scanning = false;
        self.rescan_after_scan = false;
        self.library_cache.remove(&target.path);
        if self.pending_select.as_deref() == Some(rel.as_str()) {
            self.pending_select = None;
        }
        let neighbor = self.library.forget(rel);
        self.save_pinned();
        if self.current_rel.as_deref() == Some(rel.as_str()) {
            self.clear_current_sheet();
            if let Some(next) = neighbor {
                self.open_sheet(&next, false);
            }
            self.save_last_opened();
        }
        self.request_rescan(ctx);
    }

    pub(super) fn save_last_opened(&mut self) {
        let mut ini = IniFile::load(&self.ini_path);
        ini.set("library", "last", self.current_rel.as_deref().unwrap_or(""));
        let _ = ini.save(&self.ini_path);
    }

    pub(super) fn save_pinned(&mut self) {
        let mut ini = IniFile::load(&self.ini_path);
        ini.set("library", "pinned", &self.library.pinned_ini_value());
        let _ = ini.save(&self.ini_path);
    }

    pub(super) fn toggle_pin(&mut self, rel: &str) {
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

    /// Write the editor buffer back to the current plain-text sheet (`.txt` or
    /// unencrypted text `.dms`). Binary `.dms` sheets stay read-only. Size is
    /// checked before touching disk so oversized content never truncates files.
    pub(super) fn save_current_sheet(&mut self) -> bool {
        if self.sheet_mode != SheetMode::Normal {
            self.dirty = false;
            return true;
        }
        let Some(path) = self.current_path.clone() else {
            return true;
        };
        let serialized = sheet_io::serialize_edited_document(
            self.source_kind,
            &self.plain_content,
            &self.comment_header,
        );
        if serialized.len() >= sheet_io::MAX_SHEET_BYTES {
            self.show_msg(
                "保存失败",
                "乐谱内容超过 256 KB 乐谱库上限，请先精简后再保存（文件未改动）。",
            );
            return false;
        }
        match std::fs::write(&path, serialized.as_bytes()) {
            Ok(()) => {
                if let Ok(loaded) = sheet_io::load_from_bytes(serialized.as_bytes()) {
                    self.source_kind = loaded.kind;
                    self.comment_header = loaded.comment;
                    self.plain_content = loaded.full_text;
                }
                self.resolve();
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
    pub(super) fn import_paths(&mut self, paths: &[PathBuf], ctx: &egui::Context) {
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

    /// Parse the current sheet and rebuild the MIDI timeline. Both playback
    /// and the follow-score preview read the canonical body stored in
    /// `self.sheet_content`, never the pre-`======` comment header.
    pub(super) fn resolve(&mut self) {
        let inst = self.instrument.min(127);
        let body = sheet_io::playable_body(&self.plain_content);
        if body == self.sheet_content
            && self.parsed.timeline.map.get(&0).and_then(|v| v.first())
                == Some(&crate::sheet::MidiEvent::Instrument(inst))
        {
            self.midi.reset();
            self.midi.timeline = self.parsed.timeline.clone();
            return;
        }
        self.sheet_content = body;
        self.parsed = parse_sheet(&self.sheet_content, inst);
        self.previews = Default::default();
        self.keys = practice::KeyIndex::new(&self.parsed.notes);
        self.follow_last_mi = None;
        self.status_text = self.parsed.status_text();
        self.midi.reset();
        self.midi.timeline = self.parsed.timeline.clone();
    }

    /// Read a `.txt` (plain jianpu) or `.dms` (unencrypted text or DoMiSo
    /// binary) sheet. Format and encryption are sniffed from file contents,
    /// never guessed from the extension alone.
    pub(super) fn load_sheet_file(&mut self, path: &Path) -> bool {
        let data = match std::fs::read(path) {
            Ok(d) => d,
            Err(e) => {
                self.show_msg("错误", &format!("无法读取文件：\n{e}"));
                return false;
            }
        };
        match sheet_io::load_from_bytes(&data) {
            Ok(loaded) => {
                if sheet_io::has_zero_tokens(&loaded.body) {
                    logging::write(
                        &format!(
                            "提示：乐谱 {} 含 0 记号；按现有引擎规则 0 会发基准音而非纯休止（自动演奏行为未改动）",
                            path.display()
                        ),
                        1,
                    );
                }
                self.source_kind = loaded.kind;
                self.comment_header = loaded.comment;
                self.sheet_mode = if loaded.encrypted {
                    SheetMode::Cipher
                } else {
                    SheetMode::Normal
                };
                self.plain_content = loaded.full_text;
                self.resolve();
                true
            }
            Err(e) => {
                self.show_msg("错误", &format!("无法打开乐谱文件：\n{e}"));
                false
            }
        }
    }

    pub(super) fn btn_play_clicked(&mut self) {
        if self.settings.global_mode {
            self.show_msg("提示", "全局模式下请使用热键（F9）开始演奏。");
            return;
        }
        self.do_hotkey_play();
    }

    /// `func_hotkey_play:` (F9 and the Play button in non-global mode)
    pub(super) fn do_hotkey_play(&mut self) {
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
        let total_ms = self.parsed.duration_ms;

        let opts = self.practice.play_options(total_ms, &self.parsed.score);
        self.practice.idle_cursor_ms = opts.start_ms;
        match self
            .player
            .start_with_options(notes, self.settings.global_mode, opts, total_ms)
        {
            Ok(()) => {
                if self.player.is_playing() {
                    self.is_btn1_playing = true;
                    self.sync_practice_options();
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

    /// Stop playback and release every held key (remembering where it stopped
    /// so pressing Play again resumes from that cursor position).
    pub(super) fn do_play_stop(&mut self) {
        if self.player.is_playing() {
            self.practice.idle_cursor_ms = self.player.position_ms().max(0);
        } else if self.midi.is_playing() {
            self.practice.idle_cursor_ms = self.midi.position_ms().max(0);
        }
        self.is_btn1_playing = false;
        self.player.stop();
        if self.midi.is_playing() || self.is_btn2_playing {
            self.midi.stop();
        }
        self.is_btn2_playing = false;
    }

    /// F10 hotkey and the pause/continue buttons: freeze / resume whichever
    /// transport is running (game auto-play first, otherwise MIDI preview).
    pub(super) fn do_pause_toggle(&mut self) {
        if self.player.is_playing() {
            self.player.toggle_pause();
        } else if self.midi.is_playing() {
            self.midi.toggle_pause();
        }
    }

    pub(super) fn btn_listen_clicked(&mut self) {
        if !self.midi_device {
            self.show_msg("提示", "未找到可用的 MIDI 输出设备，无法试听。");
            return;
        }
        if !self.is_btn2_playing {
            self.resolve();
            let total_ms = self.parsed.duration_ms;

            let opts = self.practice.play_options(total_ms, &self.parsed.score);
            self.practice.idle_cursor_ms = opts.start_ms;
            let started = self.midi.start_with(opts);
            if started {
                self.is_btn2_playing = true;
                self.sync_practice_options();
            } else {
                self.is_btn2_playing = self.midi.is_playing();
                if !self.is_btn2_playing {
                    self.show_msg("提示", "当前谱面没有可试听的音符，或无法启动 MIDI 输出。");
                }
            }
        } else {
            self.midi.reset();
            self.is_btn2_playing = false;
        }
    }

    pub(super) fn btn_file_clicked(&mut self, ctx: &egui::Context) {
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

    pub(super) fn open_setup(&mut self) {
        if self.setup_open {
            return;
        }
        self.setup_initial_ui_theme = self.ui_theme;
        self.setup_form = SetupForm {
            config: self.settings.clone(),
            ui_theme: self.ui_theme,
            default_show_keys: self.show_key_preview,
            follow_text_mode: self.follow_text_mode.index(),
            stack_chords: self.stack_chords,
        };
        self.setup_error = None;
        self.setup_open = true;
    }

    pub(super) fn save_setup(&mut self, ctx: &egui::Context) {
        let mut f = self.setup_form.clone();
        if let Err((category, message)) = f.validate(&self.settings) {
            self.setup_category = category;
            self.setup_error = Some(message.into());
            return;
        }
        f.config.import.bpm = f.config.import.bpm.trim().to_owned();
        f.config.update_feed = f.config.update_feed.trim().to_owned();
        f.config.update_proxy = f.config.update_proxy.trim().to_owned();
        // 重新读取最新文件，保留在设置页打开期间写入的收藏和更新记录。
        let mut ini = match std::fs::read_to_string(&self.ini_path) {
            Ok(raw) => IniFile::parse(&raw),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => IniFile::default(),
            Err(e) => {
                self.setup_error = Some(format!("无法读取 setting.ini，{e}"));
                return;
            }
        };
        f.write(&mut ini);
        if let Err(e) = ini.save(&self.ini_path) {
            self.setup_error = Some(format!("无法保存 setting.ini，{e}"));
            return;
        }
        self.setup_open = false;
        self.setup_error = None;
        self.ui_theme = f.ui_theme;
        self.show_key_preview = f.default_show_keys;
        self.stack_chords = f.stack_chords;
        self.follow_text_mode = crate::score_view::FollowTextMode::from_index(f.follow_text_mode);
        self.follow_last_mi = None;
        let old = &self.settings.view;
        let view = &f.config.view;
        if old.follow_on_start != view.follow_on_start && !self.editing {
            self.score_follow_view = view.follow_on_start;
        }
        if old.topmost != view.topmost {
            self.always_on_top = view.topmost;
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(if view.topmost {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            }));
        }
        if old.library_filter != view.library_filter {
            self.library.only_pinned = view.library_filter == 1;
            self.library.recent_first = view.library_filter == 2;
            self.library.rebuild_visible();
        }
        if old.speed_index != view.speed_index {
            self.practice.speed = SPEED_PRESETS[view.speed_index];
        }
        if old.loop_enabled != view.loop_enabled {
            self.practice.loop_enabled = view.loop_enabled;
        }
        if old.speed_index != view.speed_index || old.loop_enabled != view.loop_enabled {
            self.sync_practice_options();
        }
        self.instrument = f.config.instrument as u8;
        self.settings = f.config;
        logging::set_level(self.settings.log_level);
        logging::write("已保存设置", 1);
        // 下一次试听或演奏开始时 resolve() 会应用新音色，保存设置不打断当前试听。
        ctx.request_repaint();
    }

    pub(super) fn show_msg(&mut self, title: &str, text: &str) {
        self.dialog = Some(Dialog::info(title, text));
    }

    /// Restore and focus the main window (tray click / menu "显示主窗口").
    /// When the window is already visible this only brings it to the front —
    /// it never re-shows/re-creates the window, so a tray click can't produce
    /// a second main window.
    pub(super) fn show_window(&mut self, ctx: &egui::Context) {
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
    pub(super) fn hide_to_tray(&mut self, ctx: &egui::Context) {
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
    pub(super) fn tray_view_model(&self) -> (&'static str, bool, bool, bool, String) {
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

    pub(super) fn sync_tray(&mut self) {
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

    pub(super) fn shutdown(&mut self) {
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
    pub(super) fn poll_channels(&mut self, ctx: &egui::Context) {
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
            self.reset_cursor_after_natural_finish();
        }
        if self.is_btn1_playing && !self.player.is_playing() {
            self.is_btn1_playing = false;
            self.reset_cursor_after_natural_finish();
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

    pub(super) fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if dropped.is_empty()
            || self.dms_export.is_some()
            || self.setup_open
            || self.dialog.is_some()
        {
            return;
        }
        // `.mid` / `.midi` files open the experimental conversion modal instead
        // of being copied verbatim into the sheet library.
        let (midi_files, other_files): (Vec<_>, Vec<_>) =
            dropped.into_iter().partition(|p| super::is_midi_path(p));
        if self.midi_form.open {
            if let Some(path) = midi_files.into_iter().next() {
                self.load_midi_into_form(path);
            } else {
                self.show_msg("请选择 MIDI 文件", "仅支持 .mid 或 .midi 文件。");
            }
            return;
        }
        if !other_files.is_empty() {
            self.import_paths(&other_files, ctx);
        }
        if let Some(first) = midi_files.first().cloned() {
            self.open_midi_import_dialog(Some(first));
        }
    }

    /// After non-looping playback reaches its end, return the idle cursor to
    /// the practice section start (or song start) so the next Play starts fresh.
    fn reset_cursor_after_natural_finish(&mut self) {
        if self.player.is_playing() || self.midi.is_playing() {
            return;
        }
        let total_ms = self.parsed.duration_ms.max(1);

        let (s, _) = self.practice.range_ms(total_ms, &self.parsed.score);
        self.practice.idle_cursor_ms = s;
        self.cursor_selected = false;
    }
}
