//! Auto-player for in-game instruments: port of the upstream timer loop in
//! AutoHotkey, targeting Identity V (`dwrg.exe`) with the complete 36-key
//! layout plus pause / resume (F10), practice speed, seek, loop and a
//! selectable segment range.
//!
//! Timeline (after the 500 ms warm-up used by the original):
//! * held notes are released ahead of their nominal end (when the target
//!   window is foreground);
//! * a note of the same key that starts within the next prepare window
//!   releases any still-held key first (`prepare` pass);
//! * due notes are pressed; notes shorter than `80 ms` are sent as a tap,
//!   longer notes stay held (`key down`) until released;
//! * pitches outside the Identity V 36-key range are skipped;
//! * in non-global mode playback stops when the game window disappears; in
//!   global mode it stops when all notes are done (or the segment ends,
//!   unless loop mode wraps it);
//! * pausing freezes the virtual timeline and releases every held key;
//!   resuming re-presses the notes that were still held and continues from
//!   where it stopped.
//!
//! All comparison positions below are source-timeline milliseconds; the
//! virtual position is advanced by `elapsed real time * speed`, so changing
//! the speed at runtime never jumps the position.

use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::logging;
use crate::practice::{
    normalize_range, normalize_speed, total_duration_ms, ClockEvent, TimelineClock,
};
use crate::sheet::{PlayNote, IDV_BLACK_KEYS, IDV_WHITE_KEYS};
use crate::win;

/// Target game executable with its Chinese display name.
pub const TARGET_GAME: (&str, &str) = ("dwrg.exe", "第五人格");

/// Find the running Identity V game window.
pub fn find_game_window() -> Option<win::HWND> {
    let (exe, name) = TARGET_GAME;
    if let Some(hwnd) = win::find_window_by_exe(&[exe]) {
        logging::write(&format!("已找到游戏窗口：{name}（{exe}）"), 1);
        return Some(hwnd);
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartError {
    /// No Identity V game window was found.
    NotRunning,
    /// The game window was found, but Windows refused to bring it to the
    /// foreground within the timeout (foreground lock / minimized / another
    /// elevated window).
    ActivateFailed,
    /// Global mode: the currently active window is this app itself.
    SelfFocused,
}

/// Virtual-key code for a mapped key character. Letters and digits map to
/// their ASCII uppercase value; Identity V's punctuation keys map to the
/// standard Windows `VK_OEM_*` codes.
pub fn key_vk(key: char) -> u8 {
    match key {
        ',' => 0xBC, // VK_OEM_COMMA
        '.' => 0xBE, // VK_OEM_PERIOD
        '/' => 0xBF, // VK_OEM_2
        ';' => 0xBA, // VK_OEM_1
        '[' => 0xDB, // VK_OEM_4
        ']' => 0xDD, // VK_OEM_6
        '-' => 0xBD, // VK_OEM_MINUS
        c => c.to_ascii_uppercase() as u8,
    }
}

fn send_key(key: char, down: bool) {
    win::send_key_vk(key_vk(key), down);
}

/// Release every key in the Identity V 36-key layout.
fn release_all_keys() {
    for map in [&IDV_WHITE_KEYS[..], &IDV_BLACK_KEYS[..]] {
        for &(_, key) in map {
            send_key(key, false);
        }
    }
}

/// Practice playback options (source-timeline milliseconds).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayOptions {
    /// Speed multiplier (`1.0` = normal speed).
    pub speed: f32,
    /// Restart at `start_ms` when the segment end is reached.
    pub loop_enabled: bool,
    /// Segment start / seek position in source milliseconds.
    pub start_ms: i64,
    /// Segment end in source milliseconds; `None` = end of piece.
    pub end_ms: Option<i64>,
}

impl Default for PlayOptions {
    fn default() -> Self {
        Self {
            speed: 1.0,
            loop_enabled: false,
            start_ms: 0,
            end_ms: None,
        }
    }
}

impl PlayOptions {
    /// Clamp the range to `0..=total_ms`, enforce a minimum segment length
    /// and normalize the speed.
    pub fn normalized(&self, total_ms: i64) -> Self {
        let (start, end) = normalize_range(total_ms, self.start_ms, self.end_ms);
        Self {
            speed: normalize_speed(self.speed),
            loop_enabled: self.loop_enabled,
            start_ms: start,
            end_ms: Some(end),
        }
    }
}

pub struct IdvPlayer {
    playing: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    /// Requested pause state (toggled by F10 / the pause chip).
    pause: Arc<AtomicBool>,
    /// Whether the player loop is actually paused (for the UI).
    paused: Arc<AtomicBool>,
    /// Current source-timeline position in milliseconds (real-time reported).
    position_ms: Arc<AtomicI64>,
    /// Total source duration of the notes handed to the last `start`.
    total_ms: Arc<AtomicI64>,
    /// Speed multiplier stored as `f32` bits.
    speed_bits: Arc<AtomicU32>,
    updates: Arc<crate::practice::PlaybackUpdates>,
    thread: Option<JoinHandle<()>>,
}

impl IdvPlayer {
    pub fn new() -> Self {
        IdvPlayer {
            playing: Arc::new(AtomicBool::new(false)),
            stop: Arc::new(AtomicBool::new(false)),
            pause: Arc::new(AtomicBool::new(false)),
            paused: Arc::new(AtomicBool::new(false)),
            position_ms: Arc::new(AtomicI64::new(0)),
            total_ms: Arc::new(AtomicI64::new(0)),
            speed_bits: Arc::new(AtomicU32::new(1.0f32.to_bits())),
            updates: Default::default(),
            thread: None,
        }
    }

    pub fn is_playing(&self) -> bool {
        self.playing.load(Ordering::SeqCst)
    }

    /// True while playback is frozen by F10.
    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::SeqCst)
    }

    /// Flip pause / resume. Returns the new desired state, or `false` when
    /// nothing is playing.
    pub fn toggle_pause(&self) -> bool {
        if !self.is_playing() {
            return false;
        }
        let next = !self.pause.load(Ordering::SeqCst);
        self.pause.store(next, Ordering::SeqCst);
        next
    }

    /// Start playback with the default options (whole piece, normal speed).
    #[allow(dead_code)] // legacy API retained for compatibility
    pub fn start(&mut self, notes: Vec<PlayNote>, global_mode: bool) -> Result<(), StartError> {
        self.start_with_options(notes, global_mode, PlayOptions::default(), 0)
    }

    /// Start playback with explicit practice options (speed, loop, segment).
    pub fn start_with_options(
        &mut self,
        notes: Vec<PlayNote>,
        global_mode: bool,
        options: PlayOptions,
        duration_ms: i64,
    ) -> Result<(), StartError> {
        if self.is_playing() {
            return Ok(());
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }

        let target: win::HWND;
        if global_mode {
            let fg = win::foreground_window();
            if fg == 0 || win::foreground_is_self() {
                return Err(StartError::SelfFocused);
            }
            target = fg;
        } else {
            let hwnd = find_game_window().ok_or(StartError::NotRunning)?;
            win::activate_window(hwnd);
            // WinWaitActive, ahk_id %game_hwnd%,, 0
            let deadline = Instant::now() + Duration::from_secs(5);
            while win::foreground_window() != hwnd {
                if !win::window_exists(hwnd) {
                    return Err(StartError::NotRunning);
                }
                if Instant::now() >= deadline {
                    return Err(StartError::ActivateFailed);
                }
                win::sleep_ms(10);
            }
            target = hwnd;
        }

        let total = total_duration_ms(&notes).max(duration_ms);
        let opts = options.normalized(total);

        self.stop.store(false, Ordering::SeqCst);
        self.pause.store(false, Ordering::SeqCst);
        self.paused.store(false, Ordering::SeqCst);
        self.total_ms.store(total, Ordering::SeqCst);
        self.position_ms.store(opts.start_ms, Ordering::SeqCst);
        self.speed_bits
            .store(normalize_speed(opts.speed).to_bits(), Ordering::SeqCst);
        self.updates = Default::default();
        self.updates
            .set_loop(opts.loop_enabled, opts.start_ms, opts.end_ms);
        self.playing.store(true, Ordering::SeqCst);

        let stop = self.stop.clone();
        let playing = self.playing.clone();
        let pause = self.pause.clone();
        let paused = self.paused.clone();
        let position_ms = self.position_ms.clone();
        let total_ms = self.total_ms.clone();
        let speed_bits = self.speed_bits.clone();
        let updates = self.updates.clone();
        // `startTime := nowTime//(freq/1000) + 500`
        let start_time = Instant::now() + Duration::from_millis(500);
        self.thread = Some(std::thread::spawn(move || {
            player_loop(
                notes,
                target,
                global_mode,
                stop,
                playing,
                pause,
                paused,
                position_ms,
                total_ms,
                speed_bits,
                updates,
                start_time,
            );
        }));
        Ok(())
    }

    /// Current source-timeline position in milliseconds.
    pub fn position_ms(&self) -> i64 {
        self.position_ms.load(Ordering::SeqCst)
    }

    /// Total source duration of the notes handed to the last `start`.
    pub fn total_ms(&self) -> i64 {
        self.total_ms.load(Ordering::SeqCst)
    }

    /// Request a seek to a source-timeline position (clamped to `0..=total`).
    /// Ignored while idle; consumed by the player loop on its next tick.
    pub fn seek_ms(&self, ms: i64) {
        if !self.is_playing() {
            return;
        }
        self.updates.seek(ms);
    }

    /// Change the playback speed at runtime without restarting playback.
    pub fn set_speed(&self, speed: f32) {
        self.speed_bits
            .store(normalize_speed(speed).to_bits(), Ordering::SeqCst);
    }

    /// Change the loop flag and segment range at runtime.
    pub fn set_loop(&self, enabled: bool, start_ms: i64, end_ms: Option<i64>) {
        self.updates.set_loop(enabled, start_ms, end_ms);
    }

    /// Stop the loop and release every mapped key.
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.pause.store(false, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        self.playing.store(false, Ordering::SeqCst);
        self.paused.store(false, Ordering::SeqCst);
    }
}

impl Default for IdvPlayer {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for IdvPlayer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn release_note(pressed: &mut Vec<PlayNote>, elem: &PlayNote) {
    let before = pressed.len();
    pressed.retain(|p| p.note != elem.note);
    if pressed.len() != before {
        if let Some(key) = elem.note {
            send_key(key, false);
        }
    }
}

fn play_note(pressed: &mut Vec<PlayNote>, elem: &PlayNote) {
    let Some(key) = elem.note else {
        return;
    };
    if elem.time >= 80 {
        send_key(key, true);
        pressed.push(*elem);
    } else {
        // AHK `Send, {z}` = key down + key up
        send_key(key, true);
        send_key(key, false);
    }
}

fn held_before(prior: &[PlayNote], pos: i64, lead: i64) -> Vec<PlayNote> {
    let mut seen = std::collections::BTreeSet::new();
    prior
        .iter()
        .rev()
        .filter(|n| {
            n.note.is_some()
                && seen.insert(n.note)
                && n.time >= 80
                && n.delay < pos
                && n.delay + n.time > pos + lead
        })
        .copied()
        .collect()
}

#[test]
fn seek_into_tied_note_holds_only_remaining_keys() {
    let p = crate::sheet::parse_sheet("bpm=120\n( 1 3 ) & 1 2", 0);
    let i = first_index_at(&p.notes, 550);
    let held = held_before(&p.notes[..i], 550, 80);
    assert_eq!(held, vec![p.notes[0]]);
}

/// Index of the first note whose `delay >= target` (notes are in source
/// order, as handed to `start`).
fn first_index_at(notes: &[PlayNote], target: i64) -> usize {
    notes.partition_point(|n| n.delay < target)
}

#[allow(clippy::too_many_arguments)]
fn player_loop(
    notes: Vec<PlayNote>,
    target: win::HWND,
    global_mode: bool,
    stop: Arc<AtomicBool>,
    playing: Arc<AtomicBool>,
    pause: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    position_ms: Arc<AtomicI64>,
    total_ms: Arc<AtomicI64>,
    speed_bits: Arc<AtomicU32>,
    updates: Arc<crate::practice::PlaybackUpdates>,
    start_time: Instant,
) {
    let total = total_ms.load(Ordering::SeqCst);
    let mut clock = TimelineClock::new(
        0,
        total.max(1),
        f32::from_bits(speed_bits.load(Ordering::SeqCst)),
        false,
    );
    clock.seek_to(position_ms.load(Ordering::SeqCst));
    let mut restore = clock.pos_ms() > 0;
    let mut pressed: Vec<PlayNote> = Vec::new();
    let mut pressed_p = first_index_at(&notes, clock.pos_ms());
    let mut paused_since: Option<Instant> = None;
    let mut last_wall = Instant::now();
    let mut warmed_up = false;

    while !stop.load(Ordering::SeqCst) {
        // Both modes need the original target window to still exist; a closed
        // game must end playback (including while paused) instead of leaving
        // the UI stuck on "已暂停".
        let target_gone = !win::window_exists(target);
        let lost_foreground = !global_mode && win::foreground_window() != target;
        if target_gone || lost_foreground {
            logging::write(
                if target_gone {
                    "目标游戏窗口已关闭，自动停止演奏"
                } else {
                    "目标游戏窗口失去前台焦点，自动停止演奏"
                },
                0,
            );
            break;
        }

        // --- pending seek -------------------------------------------
        // Handled before the pause branch so fast-forward / rewind also
        // repositions immediately while playback is paused.
        if updates.apply(&mut clock, total) {
            release_all_keys();
            pressed.clear();
            restore = true;
            last_wall = Instant::now();
            pressed_p = first_index_at(&notes, clock.pos_ms());
            position_ms.store(clock.pos_ms(), Ordering::SeqCst);
        }

        // --- F10 pause / resume -------------------------------------
        if pause.load(Ordering::SeqCst) {
            if paused_since.is_none() {
                // entering pause: release every held key, keep `pressed` so the
                // notes can be resumed for their remaining duration
                release_all_keys();
                paused_since = Some(Instant::now());
                clock.set_paused(true);
                paused.store(true, Ordering::SeqCst);
                logging::write("已暂停自动演奏", 0);
            }
            win::sleep_ms(5);
            continue;
        } else if paused_since.take().is_some() {
            paused.store(false, Ordering::SeqCst);
            clock.set_paused(false);
            last_wall = Instant::now();
            logging::write("继续自动演奏", 0);
            // re-press notes that were held when playback was paused.
            // Global mode continues even after the window loses foreground;
            // non-global mode has already been checked above.
            for e in &pressed {
                if let Some(key) = e.note {
                    send_key(key, true);
                }
            }
        }

        // --- live speed / loop configuration ------------------------
        clock.set_speed(f32::from_bits(speed_bits.load(Ordering::SeqCst)));

        // --- 500 ms warm-up: the virtual timeline stays at the start -
        let now = Instant::now();
        if !warmed_up {
            if now < start_time {
                win::sleep_ms(1);
                continue;
            }
            warmed_up = true;
            last_wall = now;
        }

        // Advance the virtual timeline by elapsed real time * speed.
        let dt = now.duration_since(last_wall);
        last_wall = now;
        match clock.advance_elapsed(dt) {
            ClockEvent::Wrapped => {
                release_all_keys();
                pressed.clear();
                pressed_p = first_index_at(&notes, clock.pos_ms());
                restore = true;
            }
            ClockEvent::Finished => break,
            ClockEvent::Continue => {}
        }

        let pos = clock.pos_ms();
        let speed = clock.speed();
        // Release about 80 ms (real time) before the note ends; prepare the
        // same-key swap about 40 ms (real time) ahead.
        let release_lead = (80.0 * speed) as i64;
        let prepare_lead = (40.0 * speed) as i64;

        if restore {
            for note in held_before(&notes[..pressed_p], pos, release_lead) {
                play_note(&mut pressed, &note);
            }
            restore = false;
        }

        // release held notes near their end
        let due: Vec<PlayNote> = pressed
            .iter()
            .filter(|e| pos >= e.delay + e.time - release_lead)
            .copied()
            .collect();
        for e in &due {
            release_note(&mut pressed, e);
        }

        // prepare: release same-key held notes ahead of the next note
        let mut prepare = pressed_p;
        while prepare < notes.len() && pos + prepare_lead >= notes[prepare].delay {
            release_note(&mut pressed, &notes[prepare]);
            prepare += 1;
        }

        // press due notes. Unmapped notes are skipped in the same pass (no
        // `break`), so a run of skipped notes cannot delay later short notes.
        while pressed_p < notes.len() && pos >= notes[pressed_p].delay {
            let elem = notes[pressed_p];
            pressed_p += 1;
            if elem.note.is_some() {
                play_note(&mut pressed, &elem);
            }
        }

        position_ms.store(pos, Ordering::SeqCst);
        win::sleep_ms(1);
    }

    // release every mapped key
    release_all_keys();
    pressed.clear();
    paused.store(false, Ordering::SeqCst);
    playing.store(false, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_codes_match_letters() {
        assert_eq!(key_vk('z'), b'Z');
        assert_eq!(key_vk('a'), b'A');
    }

    #[test]
    fn key_codes_cover_identityv_punctuation_and_digits() {
        assert_eq!(key_vk(','), 0xBC);
        assert_eq!(key_vk('.'), 0xBE);
        assert_eq!(key_vk('/'), 0xBF);
        assert_eq!(key_vk(';'), 0xBA);
        assert_eq!(key_vk('['), 0xDB);
        assert_eq!(key_vk(']'), 0xDD);
        assert_eq!(key_vk('-'), 0xBD);
        assert_eq!(key_vk('i'), b'I');
        assert_eq!(key_vk('2'), b'2');
        assert_eq!(key_vk('9'), b'9');
        assert_eq!(key_vk('0'), b'0');
    }

    #[test]
    fn target_game_is_identity_v_only() {
        assert_eq!(TARGET_GAME, ("dwrg.exe", "第五人格"));
    }

    #[test]
    fn pause_toggle_is_ignored_when_idle() {
        let player = IdvPlayer::new();
        assert!(!player.toggle_pause());
        assert!(!player.is_paused());
        assert!(!player.is_playing());
    }

    #[test]
    fn release_removes_all_same_key() {
        let a = PlayNote {
            delay: 0,
            time: 100,
            note: Some('a'),
        };
        let b = PlayNote {
            delay: 0,
            time: 100,
            note: Some('s'),
        };
        let mut pressed = vec![a, b, a];
        release_note(&mut pressed, &a);
        assert_eq!(pressed, vec![b]);
    }

    #[test]
    fn play_options_defaults_are_normal_speed_whole_piece() {
        let opts = PlayOptions::default();
        assert_eq!(opts.speed, 1.0);
        assert!(!opts.loop_enabled);
        assert_eq!(opts.start_ms, 0);
        assert_eq!(opts.end_ms, None);
    }

    #[test]
    fn play_options_normalize_clamps_range_and_speed() {
        use crate::practice::MAX_SPEED;
        let total = 1000;
        let opts = PlayOptions {
            speed: 9.0,
            loop_enabled: true,
            start_ms: 1200,
            end_ms: Some(-50),
        }
        .normalized(total);
        assert_eq!(opts.speed, MAX_SPEED);
        assert!(opts.loop_enabled);
        assert_eq!(opts.start_ms, 0);
        assert_eq!(opts.end_ms, Some(1000));

        let short = PlayOptions {
            speed: -1.0,
            loop_enabled: false,
            start_ms: 80,
            end_ms: Some(100),
        }
        .normalized(100);
        assert_eq!(short.speed, 1.0);
        assert_eq!(short.start_ms, 50);
        assert_eq!(short.end_ms, Some(100));
    }

    #[test]
    fn first_index_at_finds_first_delay_not_below_target() {
        let notes = [
            PlayNote {
                delay: 0,
                time: 100,
                note: Some('z'),
            },
            PlayNote {
                delay: 750,
                time: 100,
                note: Some('x'),
            },
            PlayNote {
                delay: 750,
                time: 100,
                note: Some('c'),
            },
        ];
        assert_eq!(first_index_at(&notes, 0), 0);
        assert_eq!(first_index_at(&notes, 750), 1);
        assert_eq!(first_index_at(&notes, 900), 3);
    }
}
