use crate::app::shell::tray::menu::TrayMenu;
use crate::app::state::AssistantApp;
use crate::meta;
use eframe::egui;

impl AssistantApp {
    /// Keep the tray tooltip and playback menu items in sync with app state.
    pub(in crate::app) fn tray_view_model(&self) -> (&'static str, bool, bool, bool, String) {
        let auto_playing = self.playback.player.is_playing();
        let paused = auto_playing && self.playback.player.is_paused();
        let listening = self.playback.midi.is_playing();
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
            .document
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
        let sheet =
            if !self.document.song_info.title().is_empty() && self.document.current_rel.is_some() {
                self.document.song_info.title()
            } else {
                sheet
            };
        let mut sheet_short: String = sheet.chars().take(36).collect();
        if sheet.chars().count() > 36 {
            sheet_short.push('…');
        }
        (status, auto_playing, paused, listening, sheet_short)
    }

    pub(in crate::app) fn sync_tray(&mut self, ctx: &egui::Context) {
        let (status, auto_playing, paused, listening, sheet) = self.tray_view_model();
        let hidden = self.shell.hidden_to_tray;
        let tooltip = format!(
            "{} v{} · {}\n{}",
            meta::NAME_ZH,
            meta::VERSION,
            status,
            sheet
        );
        let Some(tray) = self.shell.tray.as_mut() else {
            return;
        };
        if let Some(popup) = &mut tray.popup {
            let menu = TrayMenu {
                status,
                sheet,
                hidden,
                auto_playing,
                paused,
                listening,
                has_sheet: self.document.current_rel.is_some(),
                midi_available: self.playback.midi_device,
                theme: self.preferences.ui_theme,
            };
            popup.show(ctx, menu, self.shell.icon_tex.as_ref().map(|tex| tex.id()));
        }
        if tray.last_tooltip != tooltip {
            let _ = tray.icon.set_tooltip(Some(tooltip.as_str()));
            tray.last_tooltip = tooltip;
        }
    }
}
