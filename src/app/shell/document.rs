use crate::app::state::AssistantApp;
use crate::domain::playback as practice;
use crate::services::document::DocumentSession;
use std::path::Path;

impl AssistantApp {
    /// Open a sheet from the library by its relative key. When `save_prev` is
    /// true and the current sheet has unsaved edits, those edits are written
    /// back first (so switching never loses changes).
    pub(in crate::app) fn open_sheet(&mut self, rel: &str, save_prev: bool) {
        if self.document.current_rel.as_deref() == Some(rel) && self.document.current_path.is_some()
        {
            return;
        }
        if save_prev && self.document.dirty && !self.save_current_sheet() {
            return;
        }
        let Some(entry) = self.catalog.library.entry(rel).cloned() else {
            return;
        };
        self.switch_sheet(&entry.abs_path, &entry.rel_path);
    }

    pub(in crate::app) fn clear_current_sheet(&mut self) {
        self.playback.stop();
        self.playback.midi.reset();
        self.document = DocumentSession::new(String::new());
        self.playback.audition_override = None;
        self.playback.midi.timeline = self.document.parsed.timeline.clone();
        self.follow.previews = Default::default();
        self.follow.follow_grid = None;
        self.playback.keys = Default::default();
        self.follow.follow_last_row = None;
        self.playback.practice.idle_cursor_ms = 0;
        self.playback.cursor_selected = false;
    }

    pub(in crate::app) fn save_current_sheet(&mut self) -> bool {
        match self.document.save() {
            Ok(written) => {
                if written && !self.playback.midi.is_playing() {
                    self.resolve();
                }
                true
            }
            Err(e) => {
                self.show_msg("保存失败", &e);
                false
            }
        }
    }
    pub(in crate::app) fn audition_program(&self) -> u8 {
        self.document
            .song_info
            .audition_program(self.playback.audition_override, self.playback.instrument)
    }

    pub(in crate::app) fn resolve(&mut self) {
        if self.document.resolve(
            self.playback.instrument,
            &mut self.playback.audition_override,
        ) {
            self.follow.previews = Default::default();
            self.follow.follow_grid = None;
            self.playback.keys = practice::KeyIndex::new(&self.document.parsed.notes);
            self.follow.follow_last_row = None;
        }
        self.playback.midi.reset();
        self.playback.midi.timeline = self.document.parsed.timeline.clone();
    }

    pub(in crate::app) fn switch_sheet(&mut self, path: &Path, rel: &str) -> bool {
        self.playback.stop();
        if let Err(e) = self.document.load(path, rel) {
            self.show_msg("错误", &e);
            return false;
        }
        self.playback.audition_override = None;
        self.resolve();
        self.catalog.library.record_recent(rel);
        self.playback.practice.idle_cursor_ms = 0;
        self.playback.cursor_selected = false;
        self.follow.follow_last_row = None;
        self.save_last_opened();
        true
    }
}
