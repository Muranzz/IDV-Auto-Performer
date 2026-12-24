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

/// Application settings, mapped to `setting.ini` exactly like the AHK build.
#[derive(Debug, Clone)]
pub struct Settings {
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
    #[allow(dead_code)]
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
            non_admin: false,
            startup_music: true,
            instrument: 11,
            log_level: 0,
            last_update: "0".to_string(),
            auto_update: true,
            update_feed: String::new(),
            update_proxy: String::new(),
            mirror: 1,
            global_mode: false,
            close_to_tray: true,
        }
    }
}

impl Settings {
    pub fn from_ini(ini: &IniFile) -> Self {
        Settings {
            non_admin: ini.get_bool("update", "nonAdminMode", false),
            startup_music: ini.get_bool("update", "startupMusic", true),
            instrument: ini.get_i32("update", "inst", 11),
            log_level: ini.get_i32("update", "log", 0),
            last_update: ini.get_string("update", "last", "0"),
            auto_update: ini.get_bool("update", "autoupdate", true),
            update_feed: ini.get_string("update", "feed", ""),
            update_proxy: ini.get_string("update", "proxy", ""),
            mirror: ini.get_i32("update", "mirror", 1),
            global_mode: ini.get_bool("setup", "globalMode", false),
            close_to_tray: ini.get_bool("setup", "closeToTray", true),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
