//! 目录记忆按导入乐谱、导入 MIDI、导出分别保存。
use crate::infra::{logging, storage::ini::IniFile, windows::picker::Picker};
use std::path::{Path, PathBuf};

impl Picker {
    fn key(self) -> &'static str {
        match self {
            Self::Sheet | Self::Sheets => "sheetDir",
            Self::Midi => "midiDir",
            Self::Export => "exportDir",
        }
    }

    pub(crate) fn start_dir(
        self,
        ini: &IniFile,
        downloads: impl FnOnce() -> Option<PathBuf>,
    ) -> Option<PathBuf> {
        ini.get("dialogs", self.key())
            .map(PathBuf::from)
            .filter(|dir| dir.is_absolute() && dir.is_dir())
            .or_else(|| downloads().filter(|dir| dir.is_dir()))
    }

    pub(crate) fn remember(self, ini_path: &Path, selected: &Path) {
        let dir = match self {
            Self::Sheet | Self::Sheets | Self::Midi => selected.parent(),
            Self::Export => Some(selected),
        };
        let Some(dir) = dir.filter(|p| p.is_absolute()).and_then(Path::to_str) else {
            return;
        };
        // 对话框可能打开很久，确认后重读，保留同期保存的其他项目。
        let mut ini = match std::fs::read_to_string(ini_path) {
            Ok(raw) => IniFile::parse(&raw),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => IniFile::default(),
            Err(e) => {
                logging::write(&format!("无法读取文件选择器记录：{e}"), 1);
                return;
            }
        };
        if ini.get("dialogs", self.key()) != Some(dir) {
            ini.set("dialogs", self.key(), dir);
            if let Err(e) = ini.save(ini_path) {
                logging::write(&format!("无法保存文件选择器记录：{e}"), 1);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn remembers_confirmed_directories_separately_and_falls_back_after_removal() {
        let root = std::env::temp_dir().join(format!("idv-dialogs-{}", std::process::id()));
        let ini_path = root.join("setting.ini");
        let sheets = root.join("乐谱 草稿");
        let midi = root.join("MIDI=2");
        let export = root.join("导出");
        for dir in [&sheets, &midi, &export] {
            std::fs::create_dir_all(dir).unwrap();
        }
        std::fs::write(&ini_path, "[library]\nlast=keep.dms\n").unwrap();
        let downloads = || Some(root.clone());
        for picker in [Picker::Sheets, Picker::Midi, Picker::Export] {
            assert_eq!(
                picker.start_dir(&IniFile::load(&ini_path), downloads),
                Some(root.clone())
            );
        }
        Picker::Sheets.remember(&ini_path, &sheets.join("示例.dms"));
        Picker::Midi.remember(&ini_path, &midi.join("song.mid"));
        Picker::Export.remember(&ini_path, &export);
        let ini = IniFile::load(&ini_path);
        assert_eq!(
            Picker::Sheet.start_dir(&ini, downloads),
            Some(sheets.clone())
        );
        assert_eq!(ini.get("library", "last"), Some("keep.dms"));
        for (picker, dir) in [
            (Picker::Sheets, &sheets),
            (Picker::Midi, &midi),
            (Picker::Export, &export),
        ] {
            assert_eq!(
                picker.start_dir(&ini, || panic!("不应查询下载目录")),
                Some(dir.clone())
            );
            std::fs::remove_dir(dir).unwrap();
            assert_eq!(picker.start_dir(&ini, downloads), Some(root.clone()));
            assert_eq!(picker.start_dir(&ini, || None), None);
        }
        std::fs::remove_file(ini_path).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
}
