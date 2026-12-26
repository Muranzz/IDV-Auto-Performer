use crate::domain::playback::{self as practice, PlayOptions};
use crate::domain::score::ParsedSheet;
use midi::NotePlayer;
use player::IdvPlayer;
use player::StartError;

pub(crate) mod midi;
pub(crate) mod player;

pub(crate) struct PlaybackSession {
    pub(crate) audition_override: Option<u8>,
    pub(crate) instrument: u8,
    pub(crate) midi: NotePlayer,
    pub(crate) midi_device: bool,
    pub(crate) preview_active: bool,
    pub(crate) player: IdvPlayer,
    pub(crate) auto_active: bool,
    /// Practice controls (speed, loop, section range, seek cursor).
    pub(crate) practice: PracticeState,
    pub(crate) keys: practice::KeyIndex,
    /// Set after the one-shot startup chime has been considered, so it never
    /// replays when the library finishes refreshing.
    pub(crate) startup_music_started: bool,
    pub(crate) cursor_selected: bool,
}
/// Practice session controls: speed multiplier, loop toggle, section practice
/// range (in beats) and the idle/last-stopped cursor position on the timeline.
#[derive(Debug, Clone)]
pub(crate) struct PracticeState {
    pub(crate) speed: f32,
    pub(crate) loop_enabled: bool,
    pub(crate) section_enabled: bool,
    /// Start beat (text field; blank/unparseable = 0).
    pub(crate) section_start_beat: String,
    /// End beat (text field; blank/unparseable/<=start = track end).
    pub(crate) section_end_beat: String,
    /// Cursor position when idle or after stopping, in source ms.
    pub(crate) idle_cursor_ms: i64,
}

impl Default for PracticeState {
    fn default() -> Self {
        Self {
            speed: 1.0,
            loop_enabled: false,
            section_enabled: false,
            section_start_beat: String::new(),
            section_end_beat: String::new(),
            idle_cursor_ms: 0,
        }
    }
}

impl PracticeState {
    /// Effective `[start_ms, end_ms)` practice range (full track when section
    /// practice is disabled). Uses `crate::domain::playback::normalize_range` invariants.
    pub(crate) fn range_ms(
        &self,
        total_ms: i64,
        score: &crate::domain::score::Score,
    ) -> (i64, i64) {
        let total_ms = total_ms.max(1);
        if !self.section_enabled {
            return (0, total_ms);
        }
        let b0 = self
            .section_start_beat
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
            .max(0.0);
        let s_ms = score.beat_ms(b0);
        let e_opt = self
            .section_end_beat
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && *v > b0)
            .map(|b| score.beat_ms(b));
        practice::normalize_range(total_ms, s_ms, e_opt)
    }

    /// Loop window `(loop_start_ms, loop_end_ms)` for `set_loop`. Outside
    /// section practice the whole song loops from 0 to the end (`None`).
    pub(crate) fn loop_bounds(
        &self,
        total_ms: i64,
        score: &crate::domain::score::Score,
    ) -> (i64, Option<i64>) {
        if self.section_enabled {
            let (s, e) = self.range_ms(total_ms, score);
            (s, Some(e))
        } else {
            (0, None)
        }
    }

    /// Initial playback options when pressing Play / Listen. The initial
    /// position may be the idle cursor (resume from stop / manual seek) inside
    /// the practice range; `sync_practice_options` / `set_loop` then sets the
    /// loop window to the section start so loops wrap to section start.
    pub(crate) fn play_options(
        &self,
        total_ms: i64,
        score: &crate::domain::score::Score,
    ) -> PlayOptions {
        let (s, e) = self.range_ms(total_ms, score);
        let start_pos = self.idle_cursor_ms.clamp(s, e.saturating_sub(1).max(s));
        PlayOptions {
            speed: practice::normalize_speed(self.speed),
            loop_enabled: self.loop_enabled,
            start_ms: start_pos,
            end_ms: if self.section_enabled { Some(e) } else { None },
        }
    }
}

#[cfg(test)]
mod practice_state_tests {
    use super::*;
    use crate::domain::score::parse_sheet;

    #[test]
    fn section_range_converts_beats_and_handles_open_end() {
        let mut p = PracticeState {
            section_enabled: true,
            section_start_beat: "4".into(),
            section_end_beat: "12".into(),
            ..Default::default()
        };
        // bpm 100 -> 600 ms/beat: beats 4..12 => 2400..7200 ms.
        assert_eq!(
            p.range_ms(60_000, &parse_sheet("bpm=100", 0).score),
            (2400, 7200)
        );
        assert_eq!(
            p.loop_bounds(60_000, &parse_sheet("bpm=100", 0).score),
            (2400, Some(7200))
        );
        p.section_end_beat.clear();
        assert_eq!(
            p.range_ms(60_000, &parse_sheet("bpm=100", 0).score),
            (2400, 60_000)
        );
        // end <= start falls back to track end
        p.section_end_beat = "2".into();
        assert_eq!(
            p.range_ms(60_000, &parse_sheet("bpm=100", 0).score),
            (2400, 60_000)
        );
    }

    #[test]
    fn full_track_play_options_use_idle_cursor_and_loop_from_zero() {
        let mut p = PracticeState {
            loop_enabled: true,
            idle_cursor_ms: 5000,
            ..Default::default()
        };
        let opts = p.play_options(60_000, &parse_sheet("bpm=100", 0).score);
        assert_eq!(opts.start_ms, 5000);
        assert!(opts.loop_enabled);
        assert_eq!(opts.end_ms, None);
        assert_eq!(
            p.loop_bounds(60_000, &parse_sheet("bpm=100", 0).score),
            (0, None)
        );
        p.section_enabled = true;
        p.section_start_beat = "2".into();
        p.section_end_beat = "4".into();
        // Section is beats 2..4 (1200..2400 ms); idle cursor 5000 ms is past
        // the end and clamps to just before the section end boundary.
        let opts2 = p.play_options(60_000, &parse_sheet("bpm=100", 0).score);
        assert_eq!(opts2.start_ms, 2399);
        assert_eq!(opts2.end_ms, Some(2400));
    }
}

impl PlaybackSession {
    pub(crate) fn new(instrument: u8, view: &super::preferences::ViewOptions) -> Self {
        let midi = NotePlayer::new();
        let midi_device = midi.has_device();
        PlaybackSession {
            audition_override: None,
            instrument,
            midi,
            midi_device,
            preview_active: false,
            player: IdvPlayer::new(),
            auto_active: false,
            practice: PracticeState {
                speed: practice::SPEED_PRESETS[view.speed_index],
                loop_enabled: view.loop_enabled,
                ..Default::default()
            },
            keys: Default::default(),
            startup_music_started: false,
            cursor_selected: false,
        }
    }

    pub(crate) fn start_auto(
        &mut self,
        parsed: &ParsedSheet,
        global_mode: bool,
    ) -> Result<(), StartError> {
        let notes = parsed.sorted_notes();
        if self.midi_device && self.preview_active {
            self.midi.reset();
            self.preview_active = false;
        }
        let total_ms = parsed.duration_ms;

        let opts = self.practice.play_options(total_ms, &parsed.score);
        self.practice.idle_cursor_ms = opts.start_ms;
        self.player
            .start_with_options(notes, global_mode, opts, total_ms)?;
        if self.player.is_playing() {
            self.auto_active = true;
            self.sync_practice_options(parsed);
        }
        Ok(())
    }
    pub(crate) fn start_preview(&mut self, parsed: &ParsedSheet) -> bool {
        let total_ms = parsed.duration_ms;

        let opts = self.practice.play_options(total_ms, &parsed.score);
        self.practice.idle_cursor_ms = opts.start_ms;
        let started = self.midi.start_with(opts);
        if started {
            self.preview_active = true;
            self.sync_practice_options(parsed);
        } else {
            self.preview_active = self.midi.is_playing();
        }
        self.preview_active
    }
    /// Stop playback and release every held key (remembering where it stopped
    /// so pressing Play again resumes from that cursor position).
    pub(crate) fn stop(&mut self) {
        if self.player.is_playing() {
            self.practice.idle_cursor_ms = self.player.position_ms().max(0);
        } else if self.midi.is_playing() {
            self.practice.idle_cursor_ms = self.midi.position_ms().max(0);
        }
        self.auto_active = false;
        self.player.stop();
        if self.midi.is_playing() || self.preview_active {
            self.midi.stop();
        }
        self.preview_active = false;
    }

    /// F10 hotkey and the pause/continue buttons: freeze / resume whichever
    /// transport is running (game auto-play first, otherwise MIDI preview).
    pub(crate) fn toggle_pause(&mut self) {
        if self.player.is_playing() {
            self.player.toggle_pause();
        } else if self.midi.is_playing() {
            self.midi.toggle_pause();
        }
    }

    /// After non-looping playback reaches its end, return the idle cursor to
    /// the practice section start (or song start) so the next Play starts fresh.
    pub(crate) fn reset_cursor_after_natural_finish(&mut self, parsed: &ParsedSheet) {
        if self.player.is_playing() || self.midi.is_playing() {
            return;
        }
        let total_ms = parsed.duration_ms.max(1);

        let (s, _) = self.practice.range_ms(total_ms, &parsed.score);
        self.practice.idle_cursor_ms = s;
        self.cursor_selected = false;
    }
    /// Push current speed / loop / section settings to running players without
    /// restarting playback or moving the playhead.
    pub(crate) fn sync_practice_options(&mut self, parsed: &ParsedSheet) {
        let total_ms = parsed.duration_ms;

        let speed = practice::normalize_speed(self.practice.speed);
        self.practice.speed = speed;
        let (loop_start, loop_end) = self.practice.loop_bounds(total_ms, &parsed.score);
        self.player.set_speed(speed);
        self.midi.set_speed(speed);
        self.player
            .set_loop(self.practice.loop_enabled, loop_start, loop_end);
        self.midi
            .set_loop(self.practice.loop_enabled, loop_start, loop_end);
    }

    /// Seek both live players (and the idle cursor) to a source-timeline ms.
    pub(crate) fn seek_playback_to(&mut self, ms: i64, parsed: &ParsedSheet) {
        let total_ms = parsed.duration_ms.max(0);
        let target = ms.clamp(0, total_ms);
        self.practice.idle_cursor_ms = target;
        self.cursor_selected = true;

        if self.player.is_playing() {
            self.player.seek_ms(target);
        }
        if self.midi.is_playing() {
            self.midi.seek_ms(target);
        }
    }
}
