use crate::domain::{document::song_info::SongInfo, score::ParsedSheet};
use std::path::Path;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SheetMode {
    Normal,
    Cipher,
}

pub(crate) struct DocumentSession {
    pub(crate) sheet_mode: SheetMode,
    /// Full document text shown in the editor / raw-text tab. For unencrypted
    /// text sheets (`PlainTxt` or `TextDms`) it is editable; for binary DoMiSo
    /// `Cipher` sheets it is a read-only reconstruction (`comment + divider + body`).
    pub(crate) plain_content: String,
    pub(crate) song_info: SongInfo,
    /// Canonical playable body derived from `plain_content` (post-`======`
    /// section when a divider exists). Both `parse_sheet` and the follow-score
    /// preview consume this exact string.
    pub(crate) sheet_content: String,
    /// Unencrypted source layout on disk, used to choose the save serializer.
    pub(crate) source_kind: crate::domain::document::format::SheetSourceKind,
    /// Metadata/comment lines above the `======` divider, preserved across saves.
    pub(crate) comment_header: String,
    pub(crate) parsed: ParsedSheet,
    pub(crate) status_text: String,
    /// Currently opened sheet (relative key inside the library + absolute path).
    pub(crate) current_rel: Option<String>,
    pub(crate) current_path: Option<PathBuf>,
    /// True when the editable text differs from the file on disk.
    pub(crate) dirty: bool,
    pub(crate) editing: bool,
}

use crate::{
    domain::{
        document::{format as sheet_io, song_info::Field},
        score::parse_sheet,
    },
    infra::{logging, storage::document as storage},
};
impl DocumentSession {
    pub(crate) fn new(sample: String) -> Self {
        let sample_body = sheet_io::playable_body(&sample);
        DocumentSession {
            sheet_mode: SheetMode::Normal,
            song_info: SongInfo::from_document(&sample),
            plain_content: sample,
            sheet_content: sample_body,
            source_kind: sheet_io::SheetSourceKind::PlainTxt,
            comment_header: String::new(),
            parsed: ParsedSheet::default(),
            status_text: String::new(),
            current_rel: None,
            current_path: None,
            dirty: false,
            editing: false,
        }
    }

    /// Read a `.txt` (plain jianpu) or `.dms` (unencrypted text or DoMiSo
    /// binary) sheet. Format and encryption are sniffed from file contents,
    /// never guessed from the extension alone.
    pub(crate) fn load(&mut self, path: &Path, rel: &str) -> Result<(), String> {
        let data = storage::read(path).map_err(|e| format!("无法读取文件：\n{e}"))?;
        let loaded =
            sheet_io::load_from_bytes(&data).map_err(|e| format!("无法打开乐谱文件：\n{e}"))?;
        if sheet_io::has_zero_tokens(&loaded.body) {
            logging::write(
                        &format!(
                            "提示：乐谱 {} 含 0 记号；按现有引擎规则 0 会发基准音而非纯休止（自动演奏行为未改动）",
                            path.display()
                        ),
                        1,
                    );
        }
        self.source_kind = loaded.kind;
        self.comment_header = loaded.comment;

        self.sheet_mode = if loaded.encrypted {
            SheetMode::Cipher
        } else {
            SheetMode::Normal
        };
        self.plain_content = loaded.full_text;
        self.current_rel = Some(rel.to_owned());
        self.current_path = Some(path.to_owned());
        self.dirty = false;
        self.editing = false;
        Ok(())
    }
    /// Write the editor buffer back to the current plain-text sheet (`.txt` or
    /// unencrypted text `.dms`). Binary `.dms` sheets stay read-only. Size is
    /// checked before touching disk so oversized content never truncates files.
    pub(crate) fn save(&mut self) -> Result<bool, String> {
        if self.sheet_mode != SheetMode::Normal {
            self.dirty = false;
            return Ok(false);
        }
        let Some(path) = self.current_path.clone() else {
            return Ok(false);
        };
        let serialized = sheet_io::serialize_edited_document(
            self.source_kind,
            &self.plain_content,
            &self.comment_header,
        );
        if serialized.len() >= sheet_io::MAX_SHEET_BYTES {
            return Err("乐谱内容超过 256 KB 乐谱库上限，请先精简后再保存（文件未改动）。".into());
        }
        storage::write(&path, serialized.as_bytes())
            .map_err(|e| format!("无法写入乐谱文件：\n{e}"))?;
        if let Ok(loaded) = sheet_io::load_from_bytes(serialized.as_bytes()) {
            self.source_kind = loaded.kind;
            self.comment_header = loaded.comment;
            self.plain_content = loaded.full_text;
        }
        self.dirty = false;
        logging::write(
            &format!("已保存乐谱：{}", self.current_rel.as_deref().unwrap_or("")),
            1,
        );
        Ok(true)
    }
    /// Parse the current sheet and rebuild the MIDI timeline. Both playback
    /// and the follow-score preview read the canonical body stored in
    /// `self.sheet_content`, never the pre-`======` comment header.
    pub(crate) fn resolve(
        &mut self,
        default_program: u8,
        override_program: &mut Option<u8>,
    ) -> bool {
        let info = SongInfo::from_document(&self.plain_content);
        if info.value(Field::Instrument) != self.song_info.value(Field::Instrument) {
            *override_program = None;
        }
        self.song_info = info;
        let inst = self
            .song_info
            .audition_program(*override_program, default_program);
        let body = sheet_io::playable_body(&self.plain_content);
        if body == self.sheet_content
            && self.parsed.timeline.map.get(&0).and_then(|v| v.first())
                == Some(&crate::domain::score::MidiEvent::Instrument(inst))
        {
            return false;
        }
        self.sheet_content = body;
        self.parsed = parse_sheet(&self.sheet_content, inst);
        self.status_text = self.parsed.status_text();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failed_load_keeps_document_and_selection() {
        let mut doc = DocumentSession::new("旧内容".into());
        doc.current_rel = Some("old.txt".into());
        doc.dirty = true;
        assert!(doc.load(Path::new(""), "new.dms").is_err());
        assert_eq!(doc.current_rel.as_deref(), Some("old.txt"));
        assert_eq!(doc.plain_content, "旧内容");
        assert!(doc.dirty);
    }

    #[test]
    fn oversized_save_keeps_original_bytes_and_dirty_flag() {
        let path = std::env::temp_dir().join(format!("idv-save-limit-{}.txt", std::process::id()));
        let mut file = std::fs::File::create_new(&path).unwrap();
        std::io::Write::write_all(&mut file, b"original").unwrap();
        drop(file);
        let mut doc = DocumentSession::new(String::new());
        doc.load(&path, "sample.txt").unwrap();
        doc.plain_content = "a".repeat(sheet_io::MAX_SHEET_BYTES);
        doc.dirty = true;
        assert!(doc.save().is_err());
        assert!(doc.dirty);
        assert_eq!(std::fs::read(&path).unwrap(), b"original");
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn refresh_reuses_identical_timeline_and_rebuilds_on_program_change() {
        let mut doc = DocumentSession::new(String::new());
        doc.plain_content = "1=C\nbpm=96\n1".into();
        let mut program = None;
        assert!(doc.resolve(0, &mut program));
        assert!(!doc.resolve(0, &mut program));
        program = Some(7);
        assert!(doc.resolve(0, &mut program));
        assert_eq!(doc.parsed.note_count, 1);
    }
}
