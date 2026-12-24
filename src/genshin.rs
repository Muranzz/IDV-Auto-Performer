//! Auto-player for in-game instruments: port of the `genshin_main` timer loop
//! in `DoMiSo.ahk`, extended to support multiple target games (Genshin Impact
//! and Identity V) plus pause / resume (F10).
//!
//! Timeline (after the 500 ms warm-up used by the original):
//! * held notes are released `80 ms` before their nominal end (when the target
//!   window is foreground);
//! * a note of the same key that starts within the next `40 ms` releases any
//!   still-held key first (`prepare` pass);
//! * due notes are pressed; notes shorter than `80 ms` are sent as a tap,
//!   longer notes stay held (`key down`) until released;
//! * pitches that are not in [[`GENSHIN_MAP`]] are skipped;
//! * in non-global mode playback stops when the game window disappears; in
//!   global mode it stops when all notes are done;
//! * pausing freezes the timeline and releases every held key; resuming
//!   re-presses the notes that were still held and continues from where it
//!   stopped.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::logging;
use crate::sheet::{
    GameMode, GenshinNote, GENSHIN_MAP, IDV_BLACK_KEYS, IDV_WHITE_KEYS_BLACK_ENABLED,
};
use crate::win;

/// Supported game executables with their Chinese display names.
pub const TARGET_GAME_EXES: [(&str, &str); 3] = [
    ("GenshinImpact.exe", "原神"),
    ("YuanShen.exe", "原神"),
    ("dwrg.exe", "第五人格"),
];

/// Executables belonging to the selected game mode.
pub fn target_exes(game_mode: GameMode) -> &'static [(&'static str, &'static str)] {
    match game_mode {
        GameMode::Genshin => &TARGET_GAME_EXES[0..2],
        GameMode::IdentityV => &TARGET_GAME_EXES[2..3],
    }
}

/// Find the first running game window for the selected game mode.
pub fn find_game_window(game_mode: GameMode) -> Option<win::HWND> {
    for (exe, name) in target_exes(game_mode) {
        if let Some(hwnd) = win::find_window_by_exe(&[exe]) {
            logging::write(&format!("已找到游戏窗口：{name}（{exe}）"), 1);
            return Some(hwnd);
        }
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartError {
    /// No supported game window was found.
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

/// Release every key that can appear in any supported layout.
fn release_all_keys() {
    for map in [
        &GENSHIN_MAP[..],
        &IDV_WHITE_KEYS_BLACK_ENABLED[..],
        &IDV_BLACK_KEYS[..],
    ] {
        for &(_, key) in map {
            send_key(key, false);
        }
    }
}

pub struct GenshinPlayer {
    playing: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    /// Requested pause state (toggled by F10 / the pause chip).
    pause: Arc<AtomicBool>,
    /// Whether the player loop is actually paused (for the UI).
    paused: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl GenshinPlayer {
    pub fn new() -> Self {
        GenshinPlayer {
            playing: Arc::new(AtomicBool::new(false)),
            stop: Arc::new(AtomicBool::new(false)),
            pause: Arc::new(AtomicBool::new(false)),
            paused: Arc::new(AtomicBool::new(false)),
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

    /// `genshin_play` + `genshin_window_exist/active`.
    pub fn start(
        &mut self,
        notes: Vec<GenshinNote>,
        global_mode: bool,
        game_mode: GameMode,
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
            let hwnd = find_game_window(game_mode).ok_or(StartError::NotRunning)?;
            win::activate_window(hwnd);
            // WinWaitActive, ahk_id %genshin_hwnd%,, 0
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

        self.stop.store(false, Ordering::SeqCst);
        self.pause.store(false, Ordering::SeqCst);
        self.paused.store(false, Ordering::SeqCst);
        self.playing.store(true, Ordering::SeqCst);
        let stop = self.stop.clone();
        let playing = self.playing.clone();
        let pause = self.pause.clone();
        let paused = self.paused.clone();
        // `startTime := nowTime//(freq/1000) + 500`
        let start_time = Instant::now() + Duration::from_millis(500);
        self.thread = Some(std::thread::spawn(move || {
            player_loop(
                notes, target, global_mode, stop, playing, pause, paused, start_time,
            );
        }));
        Ok(())
    }

    /// `genshin_stop`: stop the loop and release every mapped key.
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

impl Default for GenshinPlayer {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for GenshinPlayer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn release_note(pressed: &mut Vec<GenshinNote>, elem: &GenshinNote) {
    let before = pressed.len();
    pressed.retain(|p| p.note != elem.note);
    if pressed.len() != before {
        if let Some(key) = elem.note {
            send_key(key, false);
        }
    }
}

fn play_note(pressed: &mut Vec<GenshinNote>, elem: &GenshinNote) {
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

#[allow(clippy::too_many_arguments)]
fn player_loop(
    notes: Vec<GenshinNote>,
    target: win::HWND,
    global_mode: bool,
    stop: Arc<AtomicBool>,
    playing: Arc<AtomicBool>,
    pause: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    start_time: Instant,
) {
    let mut pressed_p: usize = 0;
    let mut pressed: Vec<GenshinNote> = Vec::new();
    // Total time spent paused, added to the start time so the timeline freezes.
    let mut paused_total = Duration::ZERO;
    let mut paused_since: Option<Instant> = None;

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

        // --- F10 pause / resume -------------------------------------
        if pause.load(Ordering::SeqCst) {
            if paused_since.is_none() {
                // entering pause: release every held key, keep `pressed` so the
                // notes can be resumed for their remaining duration
                release_all_keys();
                paused_since = Some(Instant::now());
                paused.store(true, Ordering::SeqCst);
                logging::write("已暂停自动演奏", 0);
            }
            win::sleep_ms(5);
            continue;
        } else if let Some(t) = paused_since.take() {
            paused_total += t.elapsed();
            paused.store(false, Ordering::SeqCst);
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

        if pressed_p >= notes.len() && pressed.is_empty() {
            break;
        }
        let now = Instant::now();
        let effective_start = start_time + paused_total;
        // signed milliseconds since start_time (negative during warm-up)
        let delta: i64 = if now >= effective_start {
            now.duration_since(effective_start).as_millis() as i64
        } else {
            -(effective_start.duration_since(now).as_millis() as i64)
        };
        // Non-global playback already broke out if the target lost foreground.
        // Global mode intentionally ignores foreground changes and keeps
        // sending keys to whichever window is currently active.
        let active = true;

        // release held notes near their end
        let due: Vec<GenshinNote> = pressed
            .iter()
            .filter(|e| delta >= e.delay + e.time - 80)
            .copied()
            .collect();
        if active {
            for e in &due {
                release_note(&mut pressed, e);
            }
        }

        // prepare: release same-key held notes ahead of the next note
        let mut prepare = pressed_p;
        while prepare < notes.len() && delta + 40 >= notes[prepare].delay {
            if active {
                release_note(&mut pressed, &notes[prepare]);
            }
            prepare += 1;
        }

        // press due notes. Unmapped notes are skipped in the same pass (no
        // `break`), so a run of skipped notes cannot delay later short notes.
        while pressed_p < notes.len() && delta >= notes[pressed_p].delay {
            let elem = notes[pressed_p];
            pressed_p += 1;
            if elem.note.is_some() && active {
                play_note(&mut pressed, &elem);
            }
        }

        win::sleep_ms(1);
    }

    // `genshin_stop`: release every mapped key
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
    fn game_mode_selects_matching_executables() {
        let genshin: Vec<&str> = target_exes(GameMode::Genshin).iter().map(|(e, _)| *e).collect();
        assert_eq!(genshin, vec!["GenshinImpact.exe", "YuanShen.exe"]);
        let idv: Vec<&str> = target_exes(GameMode::IdentityV).iter().map(|(e, _)| *e).collect();
        assert_eq!(idv, vec!["dwrg.exe"]);
    }

    #[test]
    fn target_games_include_genshin_and_identity_v() {
        let names: Vec<&str> = TARGET_GAME_EXES.iter().map(|(exe, _)| *exe).collect();
        assert!(names.contains(&"GenshinImpact.exe"));
        assert!(names.contains(&"YuanShen.exe"));
        assert!(names.contains(&"dwrg.exe"));
        assert!(TARGET_GAME_EXES
            .iter()
            .any(|(exe, name)| *exe == "dwrg.exe" && *name == "第五人格"));
    }

    #[test]
    fn pause_toggle_is_ignored_when_idle() {
        let player = GenshinPlayer::new();
        assert!(!player.toggle_pause());
        assert!(!player.is_paused());
        assert!(!player.is_playing());
    }

    #[test]
    fn release_removes_all_same_key() {
        let a = GenshinNote {
            delay: 0,
            time: 100,
            note: Some('a'),
        };
        let b = GenshinNote {
            delay: 0,
            time: 100,
            note: Some('s'),
        };
        let mut pressed = vec![a, b, a];
        release_note(&mut pressed, &a);
        assert_eq!(pressed, vec![b]);
    }
}