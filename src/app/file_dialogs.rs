use crate::app::shell::tray::MAIN_HWND;
use crate::infra::{storage::ini::IniFile, windows as win};
use std::{
    path::{Path, PathBuf},
    sync::atomic::Ordering,
};
pub(super) use win::picker::Picker;
use windows::core::Result;
impl Picker {
    pub(in crate::app) fn pick(self, ini_path: &Path) -> Result<Vec<PathBuf>> {
        let dir = self.start_dir(&IniFile::load(ini_path), win::downloads_dir);
        let paths = self.select(dir.as_deref(), MAIN_HWND.load(Ordering::Relaxed))?;
        if let Some(first) = paths.first() {
            self.remember(ini_path, first);
        }
        Ok(paths)
    }
}
