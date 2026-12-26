use crate::app::state::AssistantApp;
use crate::services::playback::player::StartError;

impl AssistantApp {
    pub(in crate::app) fn btn_play_clicked(&mut self) {
        if self.preferences.settings.global_mode {
            self.show_msg("提示", "全局模式下请使用热键（F9）开始演奏。");
            return;
        }
        self.do_hotkey_play();
    }

    /// `func_hotkey_play:` (F9 and the Play button in non-global mode)
    pub(in crate::app) fn do_hotkey_play(&mut self) {
        if self.preferences.settings.non_admin {
            self.show_msg(
                "提示",
                "非管理员模式下无法自动演奏，请以管理员身份重新启动软件。",
            );
            return;
        }
        if self.playback.auto_active || self.document.current_path.is_none() {
            return;
        }
        self.document.editing = false;
        self.resolve();
        match self.playback.start_auto(&self.document.parsed, self.preferences.settings.global_mode) {
            Ok(())=>{},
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

    pub(in crate::app) fn btn_listen_clicked(&mut self) {
        if !self.playback.midi_device {
            self.show_msg("提示", "未找到可用的 MIDI 输出设备，无法试听。");
            return;
        }
        if self.playback.player.is_playing() || self.document.current_path.is_none() {
            return;
        }
        if !self.playback.preview_active {
            self.document.editing = false;
            self.resolve();
            if !self.playback.start_preview(&self.document.parsed) {
                self.show_msg("提示", "当前谱面没有可试听的音符，或无法启动 MIDI 输出。");
            }
        } else {
            self.playback.midi.reset();
            self.playback.preview_active = false;
        }
    }

    pub(in crate::app) fn seek_playback_to(&mut self, ms: i64) {
        self.playback.seek_playback_to(ms, &self.document.parsed);
        self.follow.follow_last_row = None;
    }
}
