use super::{midi, Arc, PathBuf, KEY_NAMES};
use crate::domain::midi_import::{
    ConvertMode, ConvertOptions, ConvertResult, ParsedMidiFile, TrackSelect,
};
pub(in crate::app) struct MidiImportForm {
    pub(in crate::app) open: bool,
    pub(in crate::app) source_path: Option<PathBuf>,
    pub(super) title: String,
    pub(super) author: String,
    pub(in crate::app) parsed: Option<Arc<ParsedMidiFile>>,
    pub(in crate::app) error: Option<String>,
    /// 0 智能选轨，1 全轨，2+i 手动选择。
    pub(in crate::app) track_choice: usize,
    /// 0 = auto key, 1..=12 = `KEY_NAMES[i-1]`.
    pub(in crate::app) key_choice: usize,
    /// BPM override text (empty = use MIDI tempo).
    pub(in crate::app) bpm_text: String,
    /// 0 = auto octave shift, 1..=4 = -24, -12, +12, +24 semitones.
    pub(in crate::app) transpose_choice: usize,
    /// 0 简化和弦，1 单旋律，2 多声部。
    pub(in crate::app) mode_idx: usize,
    pub(in crate::app) fold: bool,
    pub(super) sustain: bool,
    pub(super) triplets: bool,
    pub(super) channel: usize,
    /// 每拍量化为 16 或 8 格。
    pub(in crate::app) grid_idx: usize,
    pub(in crate::app) preview: Option<Result<ConvertResult, String>>,
    pub(in crate::app) preview_dirty: bool,
}

impl Default for MidiImportForm {
    fn default() -> Self {
        Self {
            open: false,
            source_path: None,
            title: String::new(),
            author: String::new(),
            parsed: None,
            error: None,
            track_choice: 0,
            key_choice: 0,
            bpm_text: String::new(),
            transpose_choice: 0,
            mode_idx: 0,
            fold: true,
            sustain: false,
            triplets: true,
            channel: 0,
            grid_idx: 0,
            preview: None,
            preview_dirty: true,
        }
    }
}

impl MidiImportForm {
    pub(super) fn with_defaults(d: &crate::services::preferences::ImportDefaults) -> Self {
        Self {
            open: true,
            track_choice: usize::from(d.all_tracks),
            key_choice: d.key,
            bpm_text: d.bpm.clone(),
            transpose_choice: d.transpose,
            mode_idx: d.mode,
            fold: d.fold,
            sustain: d.sustain,
            triplets: d.triplets,
            channel: d.channel,
            grid_idx: usize::from(d.grid == 8),
            ..Default::default()
        }
    }

    pub(super) fn full_performance(&mut self, file: &ParsedMidiFile) {
        // 格式 2 的各轨是独立序列。保留单独选中的轨道。
        if file.format != 2 {
            self.track_choice = 1;
        } else if self.track_choice == 1 {
            self.track_choice = 0;
        }
        self.mode_idx = 2;
        let melodic = match self
            .track_choice
            .checked_sub(2)
            .and_then(|i| file.track_infos.get(i))
        {
            Some(track) => file.tracks[track.index].iter().any(|n| n.channel != 9),
            None => file.tracks.iter().flatten().any(|n| n.channel != 9),
        };
        self.channel = if melodic { 1 } else { 0 };
        self.sustain = true;
        self.triplets = true;
        self.fold = true;
        self.grid_idx = 0;
        self.transpose_choice = 0;
        self.key_choice = 0;
        self.bpm_text.clear();
    }

    pub(super) fn build_options(&self, file: &ParsedMidiFile) -> ConvertOptions {
        let track_select = match self.track_choice {
            1 => TrackSelect::All,
            0 => TrackSelect::Smart,
            _ => file
                .track_infos
                .get(self.track_choice - 2)
                .map(|t| TrackSelect::Track(t.index))
                .unwrap_or(TrackSelect::FirstMelody),
        };
        let mode = if self.mode_idx == 2 {
            ConvertMode::Polyphonic
        } else if self.mode_idx == 1 {
            ConvertMode::Melody
        } else {
            ConvertMode::Block
        };
        let key = if self.key_choice == 0 {
            None
        } else {
            KEY_NAMES.get(self.key_choice - 1).map(|s| (*s).to_string())
        };
        let bpm = self
            .bpm_text
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && *v > 30.0 && *v < 600.0);
        let transpose = match self.transpose_choice {
            1 => Some(-24),
            2 => Some(-12),
            3 => Some(12),
            4 => Some(24),
            _ => None,
        };
        let title = self
            .source_path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().replace(['\r', '\n'], " "))
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "MIDI 导入".to_string());
        ConvertOptions {
            track_select,
            mode,
            key,
            bpm,
            transpose,
            fold: self.fold,
            sustain: self.sustain,
            triplets: self.triplets,
            skip_drums: self.channel == 1,
            channel: self.channel.checked_sub(2).map(|c| c as u8),
            grid: if self.grid_idx == 1 { 8 } else { 16 },
            title,
        }
    }

    pub(in crate::app) fn refresh_preview(&mut self) {
        self.preview_dirty = false;
        let Some(file) = self.parsed.as_ref().cloned() else {
            self.preview = None;
            return;
        };
        if !self.bpm_text.trim().is_empty()
            && !self
                .bpm_text
                .trim()
                .parse::<f64>()
                .is_ok_and(|b| (31.0..=599.0).contains(&b))
        {
            self.preview = Some(Err("BPM 请填 31 到 599 之间的数字，留空保留速度变化".into()));
            return;
        }
        let opts = self.build_options(&file);
        let result = midi::preview(&file, &opts);
        self.preview = Some(result);
    }
}
