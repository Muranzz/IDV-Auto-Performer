use crate::app::settings::SetupForm;
use crate::app::state::AssistantApp;
use crate::domain::playback::SPEED_PRESETS;
use crate::infra::logging;
use eframe::egui;

impl AssistantApp {
    pub(in crate::app) fn open_setup(&mut self) {
        if self.preferences.setup_open
            || self.shell.song_form.is_some()
            || self.shell.midi_form.open
            || self.shell.dms_export.is_some()
            || self.shell.dialog.is_some()
        {
            return;
        }
        self.preferences.setup_initial_ui_theme = self.preferences.ui_theme;
        self.preferences.setup_form = SetupForm {
            config: self.preferences.settings.clone(),
            ui_theme: self.preferences.ui_theme,
            default_show_keys: self.follow.show_key_preview,
            follow_text_mode: self.follow.follow_text_mode.index(),
            stack_chords: self.follow.stack_chords,
        };
        self.preferences.setup_error = None;
        self.preferences.setup_open = true;
    }

    pub(in crate::app) fn save_setup(&mut self, ctx: &egui::Context) {
        let mut f = self.preferences.setup_form.clone();
        if let Err((category, message)) = f.validate() {
            self.preferences.setup_category = category;
            self.preferences.setup_error = Some(message.into());
            return;
        }
        f.config.import.bpm = f.config.import.bpm.trim().to_owned();
        // 重新读取最新文件，保留在设置页打开期间写入的收藏和更新记录。
        if let Err(e) =
            crate::services::preferences::save_changes(&self.preferences.ini_path, |ini| {
                f.write(ini)
            })
        {
            self.preferences.setup_error = Some(e);
            return;
        }
        self.preferences.setup_open = false;
        self.preferences.setup_error = None;
        self.preferences.ui_theme = f.ui_theme;
        self.follow.show_key_preview = f.default_show_keys;
        self.follow.stack_chords = f.stack_chords;
        self.follow.follow_text_mode =
            crate::domain::notation::FollowTextMode::from_index(f.follow_text_mode);
        self.follow.follow_last_row = None;
        let old = &self.preferences.settings.view;
        let view = &f.config.view;
        if old.follow_on_start != view.follow_on_start && !self.document.editing {
            self.follow.score_follow_view = view.follow_on_start;
        }
        if old.topmost != view.topmost {
            self.shell.always_on_top = view.topmost;
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(if view.topmost {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            }));
        }
        if old.library_filter != view.library_filter {
            self.catalog.library.only_pinned = view.library_filter == 1;
            self.catalog.library.recent_first = view.library_filter == 2;
            self.catalog.library.rebuild_visible();
        }
        if old.speed_index != view.speed_index {
            self.playback.practice.speed = SPEED_PRESETS[view.speed_index];
        }
        if old.loop_enabled != view.loop_enabled {
            self.playback.practice.loop_enabled = view.loop_enabled;
        }
        if old.speed_index != view.speed_index || old.loop_enabled != view.loop_enabled {
            self.playback.sync_practice_options(&self.document.parsed);
        }
        if self.playback.instrument != f.config.instrument as u8 {
            self.playback.audition_override = None;
        }
        self.playback.instrument = f.config.instrument as u8;
        self.preferences.settings = f.config;
        logging::set_level(self.preferences.settings.log_level);
        logging::write("已保存设置", 1);
        // 下一次试听或演奏开始时 resolve() 会应用新音色，保存设置不打断当前试听。
        ctx.request_repaint();
    }
}
