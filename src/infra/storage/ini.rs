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

impl IniFile {
    pub(crate) fn choice(&self, section: &str, name: &str, max: usize, default: usize) -> usize {
        self.get(section, name)
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|&i| i <= max)
            .unwrap_or(default)
    }
    pub(crate) fn preset(&self, section: &str, name: &str, values: &[i32], default: i32) -> i32 {
        let v = self.get_i32(section, name, default);
        if values.contains(&v) {
            v
        } else {
            default
        }
    }
}
