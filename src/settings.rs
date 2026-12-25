//! Minimal AutoHotkey-compatible INI reader/writer (`setting.ini`).
//!
//! The original app used `IniRead` / `IniWrite`, which are case-insensitive
//! for section and key names. We normalise names to lowercase but keep the
//! original section identifiers for writing.

use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Default)]
pub struct IniFile {
    /// section -> key -> value (names lower-cased)
    sections: BTreeMap<String, BTreeMap<String, String>>,
    /// preferred casing for sections that existed in the file
    section_order: Vec<String>,
}

impl IniFile {
    pub fn load(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::parse(&text),
            Err(_) => Self::default(),
        }
    }

    pub fn parse(text: &str) -> Self {
        let mut ini = IniFile::default();
        let mut current: Option<String> = None;
        for raw_line in text.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                let name = line[1..line.len() - 1].trim().to_string();
                let key = name.to_ascii_lowercase();
                if !ini.sections.contains_key(&key) && !ini.section_order.contains(&name) {
                    ini.section_order.push(name);
                }
                ini.sections.entry(key.clone()).or_default();
                current = Some(key);
                continue;
            }
            if let Some(sec) = &current {
                if let Some((k, v)) = line.split_once('=') {
                    ini.sections
                        .entry(sec.clone())
                        .or_default()
                        .insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
                }
            }
        }
        ini
    }

    pub fn get(&self, section: &str, key: &str) -> Option<&str> {
        self.sections
            .get(&section.to_ascii_lowercase())
            .and_then(|s| s.get(&key.to_ascii_lowercase()))
            .map(|s| s.as_str())
    }

    pub fn set(&mut self, section: &str, key: &str, value: &str) {
        let sec_key = section.to_ascii_lowercase();
        if !self.sections.contains_key(&sec_key) {
            self.section_order.push(section.to_string());
        }
        self.sections
            .entry(sec_key)
            .or_default()
            .insert(key.to_ascii_lowercase(), value.to_string());
    }

    pub fn get_bool(&self, section: &str, key: &str, default: bool) -> bool {
        match self.get(section, key) {
            Some(v) => {
                let v = v.trim();
                if v.is_empty() {
                    false
                } else {
                    v.parse::<f64>().map(|n| n != 0.0).unwrap_or(true)
                }
            }
            None => default,
        }
    }

    pub fn get_i32(&self, section: &str, key: &str, default: i32) -> i32 {
        self.get(section, key)
            .and_then(|v| v.trim().parse::<f64>().ok())
            .map(|n| n as i32)
            .unwrap_or(default)
    }

    pub fn get_string(&self, section: &str, key: &str, default: &str) -> String {
        self.get(section, key).unwrap_or(default).to_string()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        std::fs::write(path, self.to_string())
    }
}

/// Serialize the INI file back to text: sections are written in their
/// original order (and casing) where known, followed by any sections that
/// were inserted at runtime; keys use lower-case names and CRLF line endings.
impl std::fmt::Display for IniFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut out = String::new();
        let mut written = Vec::new();
        for disp in &self.section_order {
            let lower = disp.to_ascii_lowercase();
            if let Some(map) = self.sections.get(&lower) {
                if written.contains(&lower) {
                    continue;
                }
                written.push(lower.clone());
                out.push('[');
                out.push_str(disp);
                out.push_str("]\r\n");
                for (k, v) in map {
                    out.push_str(k);
                    out.push('=');
                    out.push_str(v);
                    out.push_str("\r\n");
                }
            }
        }
        // sections inserted without an order entry (shouldn't happen, but be safe)
        for (sec, map) in &self.sections {
            if !written.contains(sec) {
                out.push('[');
                out.push_str(sec);
                out.push_str("]\r\n");
                for (k, v) in map {
                    out.push_str(k);
                    out.push('=');
                    out.push_str(v);
                    out.push_str("\r\n");
                }
            }
        }
        f.write_str(&out)
    }
}

/// 预告提前量用实际时间表示。0 表示始终显示下一组。
pub const LEAD_TIMES: [i32; 4] = [0, 250, 500, 1000];
pub const ATTACK_TIMES: [i32; 4] = [100, 160, 250, 400];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CueOptions {
    pub predict: bool,
    pub position: usize,
    pub lead_ms: i32,
    pub split_held: bool,
    pub attack_ms: i32,
    pub ruler: bool,
}
impl Default for CueOptions {
    fn default() -> Self {
        Self {
            predict: false,
            position: 0,
            lead_ms: 0,
            split_held: false,
            attack_ms: 160,
            ruler: true,
        }
    }
}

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

impl IniFile {
    fn choice(&self, section: &str, name: &str, max: usize, default: usize) -> usize {
        self.get(section, name)
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|&i| i <= max)
            .unwrap_or(default)
    }
    fn preset(&self, section: &str, name: &str, values: &[i32], default: i32) -> i32 {
        let v = self.get_i32(section, name, default);
        if values.contains(&v) {
            v
        } else {
            default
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
    /// Optional semicolon-separated update feed base URLs. Each feed must
    /// serve `version.txt`, the update archive and its `.sha256` file.
    /// Empty means the default GitHub Releases source is used.
    pub update_feed: String,
    /// Optional semicolon-separated GitHub download proxy prefixes. Empty
    /// means the built-in list in `update::DEFAULT_GITHUB_PROXIES`.
    pub update_proxy: String,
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
            instrument: 11,
            log_level: 0,
            last_update: "0".to_string(),
            auto_update: true,
            update_feed: String::new(),
            update_proxy: String::new(),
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
            ("ui", "predictionPosition", c.position as i32),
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
        ini.set("update", "feed", self.update_feed.trim());
        ini.set("update", "proxy", self.update_proxy.trim());
    }

    pub fn from_ini(ini: &IniFile) -> Self {
        let bpm = ini.get_string("midiImport", "bpm", "");
        let cues = CueOptions::default();
        Settings {
            cues: CueOptions {
                predict: ini.get_bool("ui", "predictKeys", cues.predict),
                position: ini.choice("ui", "predictionPosition", 2, 0),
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
                    crate::practice::SPEED_PRESETS.len() - 1,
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
            instrument: ini.get_i32("update", "inst", 11),
            log_level: ini.get_i32("update", "log", 0),
            last_update: ini.get_string("update", "last", "0"),
            auto_update: ini.get_bool("update", "autoupdate", true),
            update_feed: ini.get_string("update", "feed", ""),
            update_proxy: ini.get_string("update", "proxy", ""),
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
