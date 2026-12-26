use crate::app::dialogs::midi::is_midi_path;
use crate::app::file_dialogs::Picker;
use crate::app::state::AssistantApp;
use eframe::egui;
use std::path::PathBuf;

impl AssistantApp {
    /// Copy external files into the library folder and select the last one.
    pub(in crate::app) fn import_paths(&mut self, paths: &[PathBuf], ctx: &egui::Context) {
        let (selected, errors) =
            crate::services::transfer::import_sheets(&self.catalog.library.root, paths);
        for e in errors {
            self.show_msg("导入失败", &e);
        }
        if let Some(rel) = selected {
            self.catalog.pending_select = Some(rel);
            self.request_rescan(ctx);
        }
    }

    // ------------------------------------------------------------------
    pub(in crate::app) fn btn_file_clicked(&mut self, ctx: &egui::Context) {
        match Picker::Sheet.pick(&self.preferences.ini_path) {
            Ok(paths) => self.import_paths(&paths, ctx),
            Err(e) => self.show_msg("选择乐谱失败", &e.to_string()),
        }
    }

    pub(in crate::app) fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if dropped.is_empty()
            || self.shell.song_form.is_some()
            || self.shell.dms_export.is_some()
            || self.preferences.setup_open
            || self.shell.dialog.is_some()
        {
            return;
        }
        // `.mid` / `.midi` files open the experimental conversion modal instead
        // of being copied verbatim into the sheet library.
        let (midi_files, other_files): (Vec<_>, Vec<_>) =
            dropped.into_iter().partition(|p| is_midi_path(p));
        if self.shell.midi_form.open {
            if let Some(path) = midi_files.into_iter().next() {
                self.load_midi_into_form(path);
            } else {
                self.show_msg("请选择 MIDI 文件", "仅支持 .mid 或 .midi 文件。");
            }
            return;
        }
        if !other_files.is_empty() {
            self.import_paths(&other_files, ctx);
        }
        if let Some(first) = midi_files.first().cloned() {
            self.open_midi_import_dialog(Some(first));
        }
    }

    /// Unified picker for `.txt` / `.dms` sheets and `.mid` / `.midi` files.
    pub(in crate::app) fn import_any_file(&mut self, ctx: &egui::Context) {
        let paths = match Picker::Sheets.pick(&self.preferences.ini_path) {
            Ok(paths) => paths,
            Err(e) => {
                self.show_msg("选择文件失败", &e.to_string());
                return;
            }
        };
        let mut sheets = Vec::new();
        let mut first_midi: Option<PathBuf> = None;
        for p in paths {
            if is_midi_path(&p) {
                if first_midi.is_none() {
                    first_midi = Some(p);
                }
            } else {
                sheets.push(p);
            }
        }
        if !sheets.is_empty() {
            self.import_paths(&sheets, ctx);
        }
        if let Some(mp) = first_midi {
            self.open_midi_import_dialog(Some(mp));
        }
    }
}
