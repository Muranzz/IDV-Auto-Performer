use super::{save_changes, IniFile, Path};
use crate::domain::notation::FollowTextMode;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct DisplayOptions {
    pub(crate) mode: FollowTextMode,
    pub(crate) stack_chords: bool,
    pub(crate) show_keys: bool,
}
impl DisplayOptions {
    pub(crate) fn load(ini: &IniFile) -> Self {
        Self {
            mode: FollowTextMode::from_ini(ini.get("ui", "followTextMode").unwrap_or("staff")),
            stack_chords: ini.get_bool("ui", "stackChords", true),
            show_keys: ini.get_bool("ui", "showKeysDefault", true),
        }
    }
    pub(crate) fn write(self, ini: &mut IniFile) {
        ini.set("ui", "followTextMode", self.mode.ini_str());
        ini.set("ui", "stackChords", b01(self.stack_chords));
        ini.set("ui", "showKeysDefault", b01(self.show_keys));
    }
    /// 同一帧的主界面操作只触发一次写入。设置页草稿不参与此处的比较。
    pub(crate) fn save_if_changed(self, previous: Self, path: &Path) -> Result<(), String> {
        if self == previous {
            return Ok(());
        }
        save_changes(path, |ini| {
            if self.mode != previous.mode {
                ini.set("ui", "followTextMode", self.mode.ini_str());
            }
            if self.stack_chords != previous.stack_chords {
                ini.set("ui", "stackChords", b01(self.stack_chords));
            }
            if self.show_keys != previous.show_keys {
                ini.set("ui", "showKeysDefault", b01(self.show_keys));
            }
        })
    }
}
fn b01(v: bool) -> &'static str {
    if v {
        "1"
    } else {
        "0"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn toggling_keys_preserves_concurrent_settings_and_directory_history() {
        let path = std::env::temp_dir().join(format!("idv-display-{}.ini", std::process::id()));
        let previous = DisplayOptions::load(&IniFile::default());
        previous.save_if_changed(previous, &path).unwrap();
        assert!(!path.exists());
        let mut file = std::fs::File::create_new(&path).unwrap();
        std::io::Write::write_all(&mut file, b"[ui]\nstackChords=0\n[dialogs]\nmidiDir=keep\n")
            .unwrap();
        drop(file);
        let current = DisplayOptions {
            show_keys: false,
            ..previous
        };
        current.save_if_changed(previous, &path).unwrap();
        let ini = IniFile::load(&path);
        assert!(!DisplayOptions::load(&ini).show_keys);
        assert!(!DisplayOptions::load(&ini).stack_chords);
        assert_eq!(ini.get("dialogs", "midiDir"), Some("keep"));
        std::fs::remove_file(path).unwrap();
    }
}
