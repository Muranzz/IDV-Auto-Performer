pub(crate) use crate::domain::playback::CueOptions;
use crate::infra::storage::ini::IniFile;
/// 预告提前量用实际时间表示。0 表示始终显示下一组。
pub const LEAD_TIMES: [i32; 4] = [0, 250, 500, 1000];
pub const ATTACK_TIMES: [i32; 4] = [100, 160, 250, 400];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportDefaults {
    pub all_tracks: bool,
    pub channel: usize,
    pub mode: usize,
    pub grid: usize,
    pub transpose: usize,
    pub key: usize,
    pub bpm: String,
    pub fold: bool,
    pub sustain: bool,
    pub triplets: bool,
}
impl Default for ImportDefaults {
    fn default() -> Self {
        Self {
            all_tracks: false,
            channel: 0,
            mode: 0,
            grid: 16,
            transpose: 0,
            key: 0,
            bpm: String::new(),
            fold: true,
            sustain: false,
            triplets: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewOptions {
    pub auto_scroll: bool,
    pub click_seek: bool,
    pub follow_on_start: bool,
    pub topmost: bool,
    pub remember_last: bool,
    pub library_filter: usize,
    pub double_listen: bool,
    pub show_format: bool,
    pub show_tip: bool,
    pub speed_index: usize,
    pub loop_enabled: bool,
}
impl Default for ViewOptions {
    fn default() -> Self {
        Self {
            auto_scroll: true,
            click_seek: true,
            follow_on_start: true,
            topmost: false,
            remember_last: true,
            library_filter: 0,
            double_listen: true,
            show_format: true,
            show_tip: true,
            speed_index: 2,
            loop_enabled: false,
        }
    }
}

/// Application settings, mapped to `setting.ini` exactly like the AHK build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub cues: CueOptions,
    pub view: ViewOptions,
    pub import: ImportDefaults,
    // [update]
    pub non_admin: bool,
    /// Startup sound effect: plays a single short MIDI chime on launch.
    /// The `[update] startupMusic` key is kept for existing config files.
    pub startup_music: bool,
    pub instrument: i32,
    pub log_level: i32,
    pub last_update: String,
    pub auto_update: bool,
    /// Update source / route selection (`[update] mirror`):
    /// `0` = auto fallback (GitHub direct then proxies), `1` = GitHub direct,
    /// `2` = Gitee mirror, `10..=14` = pinned built-in proxy mirrors.
    pub mirror: i32,
    // [setup]
    pub global_mode: bool,
    /// What the main window's close button (and Alt+F4) does:
    /// `true` = hide to the system tray (default), `false` = exit the app.
    pub close_to_tray: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            cues: Default::default(),
            view: Default::default(),
            import: Default::default(),
            non_admin: false,
            startup_music: true,
            instrument: 0,
            log_level: 0,
            last_update: "0".to_string(),
            auto_update: true,
            mirror: 0,
            global_mode: false,
            close_to_tray: true,
        }
    }
}

impl Settings {
    /// 只改用户偏好，保留更新检查日期、收藏、上次打开路径等运行记录。
    pub fn write_options(&self, ini: &mut IniFile) {
        let (v, c, m) = (&self.view, &self.cues, &self.import);
        for (section, key, value) in [
            ("setup", "globalMode", self.global_mode),
            ("setup", "closeToTray", self.close_to_tray),
            ("update", "nonAdminMode", self.non_admin),
            ("update", "startupMusic", self.startup_music),
            ("update", "autoupdate", self.auto_update),
            ("ui", "predictKeys", c.predict),
            ("ui", "distinguishHeld", c.split_held),
            ("ui", "keySummary", c.ruler),
            ("ui", "autoScroll", v.auto_scroll),
            ("ui", "clickSeek", v.click_seek),
            ("ui", "followOnStart", v.follow_on_start),
            ("ui", "topmost", v.topmost),
            ("library", "rememberLast", v.remember_last),
            ("library", "doubleListen", v.double_listen),
            ("library", "showFormat", v.show_format),
            ("library", "showTip", v.show_tip),
            ("practice", "loop", v.loop_enabled),
            ("midiImport", "allTracks", m.all_tracks),
            ("midiImport", "sustain", m.sustain),
            ("midiImport", "fold", m.fold),
            ("midiImport", "triplets", m.triplets),
        ] {
            ini.set(section, key, if value { "1" } else { "0" });
        }
        for (section, key, value) in [
            ("update", "log", self.log_level),
            ("update", "inst", self.instrument),
            ("update", "mirror", self.mirror),
            ("ui", "predictionLeadMs", c.lead_ms),
            ("ui", "attackMs", c.attack_ms),
            ("practice", "speedIndex", v.speed_index as i32),
            ("library", "defaultFilter", v.library_filter as i32),
            ("midiImport", "channel", m.channel as i32),
            ("midiImport", "mode", m.mode as i32),
            ("midiImport", "grid", m.grid as i32),
            ("midiImport", "transpose", m.transpose as i32),
            ("midiImport", "key", m.key as i32),
        ] {
            ini.set(section, key, &value.to_string());
        }
        ini.set("midiImport", "bpm", m.bpm.trim());
    }

    pub fn from_ini(ini: &IniFile) -> Self {
        let bpm = ini.get_string("midiImport", "bpm", "");
        let cues = CueOptions::default();
        Settings {
            cues: CueOptions {
                predict: ini.get_bool("ui", "predictKeys", cues.predict),
                lead_ms: ini.preset("ui", "predictionLeadMs", &LEAD_TIMES, 0),
                split_held: ini.get_bool("ui", "distinguishHeld", cues.split_held),
                attack_ms: ini.preset("ui", "attackMs", &ATTACK_TIMES, 160),
                ruler: ini.get_bool("ui", "keySummary", true),
            },
            view: ViewOptions {
                auto_scroll: ini.get_bool("ui", "autoScroll", true),
                click_seek: ini.get_bool("ui", "clickSeek", true),
                follow_on_start: ini.get_bool("ui", "followOnStart", true),
                topmost: ini.get_bool("ui", "topmost", false),
                remember_last: ini.get_bool("library", "rememberLast", true),
                library_filter: ini.choice("library", "defaultFilter", 2, 0),
                double_listen: ini.get_bool("library", "doubleListen", true),
                show_format: ini.get_bool("library", "showFormat", true),
                show_tip: ini.get_bool("library", "showTip", true),
                speed_index: ini.choice(
                    "practice",
                    "speedIndex",
                    crate::domain::playback::SPEED_PRESETS.len() - 1,
                    2,
                ),
                loop_enabled: ini.get_bool("practice", "loop", false),
            },
            import: ImportDefaults {
                all_tracks: ini.get_bool("midiImport", "allTracks", false),
                channel: ini.choice("midiImport", "channel", 17, 0),
                mode: ini.choice("midiImport", "mode", 2, 0),
                grid: ini.preset("midiImport", "grid", &[8, 16], 16) as usize,
                transpose: ini.choice("midiImport", "transpose", 4, 0),
                key: ini.choice("midiImport", "key", 12, 0),
                bpm: if bpm
                    .parse::<f64>()
                    .is_ok_and(|v| (31.0..=599.0).contains(&v))
                {
                    bpm
                } else {
                    String::new()
                },
                fold: ini.get_bool("midiImport", "fold", true),
                sustain: ini.get_bool("midiImport", "sustain", false),
                triplets: ini.get_bool("midiImport", "triplets", true),
            },
            non_admin: ini.get_bool("update", "nonAdminMode", false),
            startup_music: ini.get_bool("update", "startupMusic", true),
            instrument: ini.get_i32("update", "inst", 0),
            log_level: ini.get_i32("update", "log", 0),
            last_update: ini.get_string("update", "last", "0"),
            auto_update: ini.get_bool("update", "autoupdate", true),
            mirror: ini.get_i32("update", "mirror", 0),
            global_mode: ini.get_bool("setup", "globalMode", false),
            close_to_tray: ini.get_bool("setup", "closeToTray", true),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cues_are_opt_in_without_overriding_saved_preferences() {
        let defaults = Settings::from_ini(&IniFile::default()).cues;
        assert!(!defaults.predict && !defaults.split_held && defaults.ruler);
        for (predict, held) in [(true, false), (false, true), (true, true)] {
            let ini = IniFile::parse(&format!(
                "[ui]\npredictKeys={}\ndistinguishHeld={}",
                u8::from(predict),
                u8::from(held)
            ));
            let cues = Settings::from_ini(&ini).cues;
            assert_eq!((cues.predict, cues.split_held), (predict, held));
        }
    }

    #[test]
    fn update_mirror_defaults_to_auto_and_reads_ini() {
        assert_eq!(Settings::from_ini(&IniFile::parse("")).mirror, 0);
        assert_eq!(
            Settings::from_ini(&IniFile::parse("[update]\nmirror=12\n")).mirror,
            12
        );
    }

    #[test]
    fn close_to_tray_defaults_to_tray() {
        let s = Settings::from_ini(&IniFile::parse(""));
        assert!(s.close_to_tray);
    }

    #[test]
    fn close_to_tray_reads_explicit_exit_mode() {
        let s = Settings::from_ini(&IniFile::parse("[setup]\ncloseToTray=0\n"));
        assert!(!s.close_to_tray);
        let s = Settings::from_ini(&IniFile::parse("[setup]\ncloseToTray=1\n"));
        assert!(s.close_to_tray);
    }
}

mod dialogs;

use std::path::Path;
/// 基于最新文件做局部修改，保留其他窗口刚写入的记录。读取失败时避免覆盖原文件。
pub(crate) fn save_changes(path: &Path, edit: impl FnOnce(&mut IniFile)) -> Result<(), String> {
    let mut ini = match std::fs::read_to_string(path) {
        Ok(raw) => IniFile::parse(&raw),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => IniFile::default(),
        Err(e) => return Err(format!("无法读取 setting.ini，{e}")),
    };
    edit(&mut ini);
    ini.save(path)
        .map_err(|e| format!("无法保存 setting.ini，{e}"))
}

mod display;
pub(crate) use display::DisplayOptions;
