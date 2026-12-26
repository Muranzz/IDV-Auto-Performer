//! MIDI output device and sheet preview playback thread.
//!
//! Port of `lib/Music.ahk` (`MIDIOutputDevice` + `NotePlayer`) using the
//! Windows `winmm` API directly. The device is optional: like the original,
//! on systems without a MIDI output device the app still plays in Identity V,
//! it just cannot "Listen".
//!
//! The preview engine now drives a shared virtual timeline
//! ([`TimelineClock`](crate::domain::playback::TimelineClock)): speed multiplier, seek,
//! loop and a selectable segment range work the same as the auto-player, and
//! the current source position is reported through an atomic for the UI.

use std::collections::BTreeSet;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::domain::playback::{normalize_speed, ClockEvent, TimelineClock};
use crate::domain::score::{MidiEvent, Timeline};
use crate::infra::windows as win;

const CHANNEL: u32 = 0;

fn velocity_byte(velocity: u8) -> u32 {
    let v = velocity.min(100) as f64;
    (v / 100.0 * 127.0).round_ties_even() as u32 & 0x7F
}

fn short_msg(handle: usize, msg: u32) {
    unsafe {
        win::midiOutShortMsg(handle as win::HANDLE, msg);
    }
}

fn send_program(handle: usize, sound: u8) {
    let msg = 0xC0 | CHANNEL | ((sound as u32 & 0x7F) << 8);
    short_msg(handle, msg);
}

fn send_note_on(handle: usize, note: u8, velocity: u8) {
    let msg = 0x90 | CHANNEL | ((note as u32 & 0x7F) << 8) | (velocity_byte(velocity) << 16);
    short_msg(handle, msg);
}

fn send_note_off(handle: usize, note: u8, velocity: u8) {
    let msg = 0x80 | CHANNEL | ((note as u32 & 0x7F) << 8) | (velocity_byte(velocity) << 16);
    short_msg(handle, msg);
}

/// Index of the first event group whose offset is `>= target` (groups are
/// stored in ascending offset order).
fn first_offset_index(events: &[(i64, Vec<MidiEvent>)], target: i64) -> usize {
    events.partition_point(|(o, _)| *o < target)
}

/// 每个试音键只保留一个可取消的定时器。重按、开始试听和关闭设备前先完成旧的松键。
struct ChimeTimer {
    cancel: std::sync::mpsc::Sender<()>,
    worker: Option<JoinHandle<()>>,
}
impl ChimeTimer {
    fn start(release: impl FnOnce() + Send + 'static) -> Self {
        let (cancel, rx) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            let _ = rx.recv_timeout(Duration::from_millis(450));
            release();
        });
        Self {
            cancel,
            worker: Some(worker),
        }
    }
}
impl Drop for ChimeTimer {
    fn drop(&mut self) {
        let _ = self.cancel.send(());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

pub struct NotePlayer {
    chimes: std::collections::BTreeMap<u8, ChimeTimer>,
    handle: Option<usize>,
    pub timeline: Timeline,
    playing: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    pause: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    position_ms: Arc<AtomicI64>,
    total_ms: Arc<AtomicI64>,
    speed_bits: Arc<AtomicU32>,
    updates: Arc<crate::domain::playback::PlaybackUpdates>,
    thread: Option<JoinHandle<()>>,
}

impl NotePlayer {
    pub fn new() -> Self {
        let mut raw: win::HANDLE = std::ptr::null_mut();
        let status = unsafe { win::midiOutOpen(&mut raw as *mut win::HANDLE, 0, 0, 0, 0) };
        let handle = if status == 0 && !raw.is_null() {
            let h = raw as usize;
            // `Device.SetVolume(100)`: 100% maps to 0xFFFF on both channels.
            let vol: u32 = 0xFFFF;
            unsafe {
                win::midiOutSetVolume(raw, vol | (vol << 16));
            }
            Some(h)
        } else {
            None
        };
        NotePlayer {
            chimes: Default::default(),
            handle,
            timeline: Timeline::new(),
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

    pub fn has_device(&self) -> bool {
        self.handle.is_some()
    }

    pub fn is_playing(&self) -> bool {
        self.playing.load(Ordering::SeqCst)
    }

    /// True while MIDI preview playback is frozen by pause.
    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::SeqCst)
    }

    /// Flip pause / resume request. Returns the new desired state, or `false`
    /// when nothing is playing (mirrors `player::IdvPlayer::toggle_pause`).
    pub fn toggle_pause(&self) -> bool {
        if !self.is_playing() {
            return false;
        }
        let next = !self.pause.load(Ordering::SeqCst);
        self.pause.store(next, Ordering::SeqCst);
        next
    }

    /// Stop playback (if any) and clear the timeline (AHK `Reset`).
    pub fn reset(&mut self) {
        self.stop();
        self.timeline.clear();
    }

    /// Start playing the current timeline with default options (whole piece,
    /// normal speed) (AHK `Start`).
    #[allow(dead_code)] // legacy API retained for compatibility
    pub fn start(&mut self) {
        let _ = self.start_with(crate::domain::playback::PlayOptions::default());
    }

    /// Start playing the current timeline with explicit practice options.
    ///
    /// Returns `false` when there is no MIDI output device. Any previous
    /// playback is stopped first.
    pub fn start_with(&mut self, opts: crate::domain::playback::PlayOptions) -> bool {
        let Some(handle) = self.handle else {
            return false;
        };
        // join a finished thread so we don't leak handles
        self.stop();

        let events: Vec<(i64, Vec<MidiEvent>)> = self
            .timeline
            .map
            .iter()
            .map(|(offset, events)| (*offset, events.clone()))
            .collect();
        let total = self.total_ms();
        let opts = opts.normalized(total);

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
        self.thread = Some(std::thread::spawn(move || {
            run_midi(
                handle,
                events,
                stop,
                playing,
                pause,
                paused,
                position_ms,
                total_ms,
                speed_bits,
                updates,
            );
        }));
        true
    }

    pub fn stop(&mut self) {
        self.chimes.clear();
        self.stop.store(true, Ordering::SeqCst);
        self.pause.store(false, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        self.playing.store(false, Ordering::SeqCst);
        self.paused.store(false, Ordering::SeqCst);
    }

    /// Current source-timeline position in milliseconds.
    pub fn position_ms(&self) -> i64 {
        self.position_ms.load(Ordering::SeqCst)
    }

    /// 按末尾事件与谱面结束位置中较晚者计算，保留末尾休止。
    pub fn total_ms(&self) -> i64 {
        self.timeline
            .map
            .keys()
            .next_back()
            .copied()
            .unwrap_or(0)
            .max(self.timeline.offset.round_ties_even() as i64)
            .max(0)
    }

    /// Request a seek to a source-timeline position (clamped to `0..=total`).
    /// Ignored while idle; consumed by the playback thread on its next tick.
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

    /// 播放启动提示或琴键试音，避免与正在播放的乐谱冲突。
    pub fn play_chime(&mut self, note: u8, instrument: u8) {
        let Some(handle) = self.handle else {
            return;
        };
        if self.is_playing() {
            return;
        }
        self.chimes.remove(&note);
        send_program(handle, instrument);
        send_note_on(handle, note, 90);
        self.chimes.insert(
            note,
            ChimeTimer::start(move || send_note_off(handle, note, 90)),
        );
    }
}

impl Default for NotePlayer {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for NotePlayer {
    fn drop(&mut self) {
        self.stop();
        if let Some(h) = self.handle.take() {
            unsafe {
                win::midiOutReset(h as win::HANDLE);
                win::midiOutClose(h as win::HANDLE);
            }
        }
    }
}

/// 定位到长音中途时，恢复此前生效的乐器和仍未结束的音。目标点的起音由正常派发处理。
fn sounding_before(
    events: &[(i64, Vec<MidiEvent>)],
    position: i64,
) -> (Option<u8>, [Option<u8>; 128]) {
    let mut program = None;
    let mut voices = [None; 128];
    for (at, group) in events.iter().take_while(|x| x.0 <= position) {
        for ev in group {
            match *ev {
                MidiEvent::Instrument(p) => program = Some(p),
                MidiEvent::NoteOn { index, velocity } => {
                    voices[index as usize] = (*at < position).then_some(velocity)
                }
                MidiEvent::NoteOff { index, .. } => voices[index as usize] = None,
            }
        }
    }
    (program, voices)
}

#[allow(clippy::too_many_arguments)]
fn run_midi(
    handle: usize,
    events: Vec<(i64, Vec<MidiEvent>)>,
    stop: Arc<AtomicBool>,
    playing: Arc<AtomicBool>,
    pause: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    position_ms: Arc<AtomicI64>,
    total_ms: Arc<AtomicI64>,
    speed_bits: Arc<AtomicU32>,
    updates: Arc<crate::domain::playback::PlaybackUpdates>,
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
    let mut active: BTreeSet<u8> = BTreeSet::new();
    let mut cursor = first_offset_index(&events, clock.pos_ms());
    let mut last_wall = Instant::now();
    let mut was_paused = false;

    while !stop.load(Ordering::SeqCst) {
        // --- pending seek: silence active notes, reposition the cursor --
        // Handled before the pause branch so rewind/fast-forward also works
        // while MIDI preview is paused.
        if updates.apply(&mut clock, total) {
            for index in &active {
                send_note_off(handle, *index, 100);
            }
            active.clear();
            restore = true;
            last_wall = Instant::now();
            cursor = first_offset_index(&events, clock.pos_ms());
            position_ms.store(clock.pos_ms(), Ordering::SeqCst);
        }

        // --- pause / resume ----------------------------------------------
        if pause.load(Ordering::SeqCst) {
            if !was_paused {
                for index in &active {
                    send_note_off(handle, *index, 100);
                }
                active.clear();
                clock.set_paused(true);
                was_paused = true;
                paused.store(true, Ordering::SeqCst);
            }
            position_ms.store(clock.pos_ms(), Ordering::SeqCst);
            last_wall = Instant::now();
            std::thread::sleep(Duration::from_millis(5));
            continue;
        } else if was_paused {
            clock.set_paused(false);
            was_paused = false;
            cursor = first_offset_index(&events, clock.pos_ms());
            restore = true;
            paused.store(false, Ordering::SeqCst);
            last_wall = Instant::now();
        }

        // --- live speed / loop configuration ------------------------
        clock.set_speed(f32::from_bits(speed_bits.load(Ordering::SeqCst)));

        let now = Instant::now();
        let dt = now.duration_since(last_wall);
        last_wall = now;
        match clock.advance_elapsed(dt) {
            ClockEvent::Wrapped => {
                for index in &active {
                    send_note_off(handle, *index, 100);
                }
                active.clear();
                cursor = first_offset_index(&events, clock.pos_ms());
                restore = true;
            }
            ClockEvent::Finished => break,
            ClockEvent::Continue => {}
        }

        let pos = clock.pos_ms();
        if restore {
            let (program, voices) = sounding_before(&events, pos);
            if let Some(p) = program {
                send_program(handle, p);
            }
            for (i, v) in voices.into_iter().enumerate() {
                if let Some(velocity) = v {
                    send_note_on(handle, i as u8, velocity);
                    active.insert(i as u8);
                }
            }
            cursor = first_offset_index(&events, pos);
            restore = false;
        }
        while cursor < events.len() && events[cursor].0 <= pos {
            for ev in &events[cursor].1 {
                match ev {
                    MidiEvent::Instrument(sound) => send_program(handle, *sound),
                    MidiEvent::NoteOn { index, velocity } => {
                        send_note_on(handle, *index, *velocity);
                        active.insert(*index);
                    }
                    MidiEvent::NoteOff { index, velocity } => {
                        send_note_off(handle, *index, *velocity);
                        active.remove(index);
                    }
                }
            }
            cursor += 1;
        }

        position_ms.store(pos, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(2));
    }

    // turn off any still-active notes
    for index in active {
        send_note_off(handle, index, 100);
    }
    playing.store(false, Ordering::SeqCst);
    paused.store(false, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::playback::total_duration_ms;
    use crate::domain::score::PlayNote;

    #[test]
    fn chime_release_completes_before_retrigger_or_device_close() {
        let (tx, rx) = std::sync::mpsc::channel();
        let pending = ChimeTimer::start(move || tx.send(1).unwrap());
        drop(pending);
        assert_eq!(rx.try_recv().unwrap(), 1);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn seek_restores_only_sustained_sound() {
        let sheet = crate::domain::score::parse_sheet("bpm=120\n( 1 3 ) & 1 2", 4);
        let v = sheet.timeline.map.into_iter().collect::<Vec<_>>();
        let (prog, notes) = sounding_before(&v, 500);
        assert_eq!(prog, Some(4));
        assert_eq!(notes[60], Some(50));
        assert_eq!(notes[64], None);
        assert!(sounding_before(&v, 1000).1.iter().all(Option::is_none));
    }
    #[test]
    fn velocity_byte_clamps_and_rounds() {
        assert_eq!(velocity_byte(0), 0);
        assert_eq!(velocity_byte(50), 64); // 50/100*127 = 63.5 -> ties even
        assert_eq!(velocity_byte(100), 127);
        assert_eq!(velocity_byte(127), 127); // >100 clamped to 100
        assert_eq!(velocity_byte(255), 127);
    }

    #[test]
    fn first_offset_index_finds_group_at_or_after_target() {
        let events = vec![
            (0, vec![MidiEvent::Instrument(0)]),
            (
                500,
                vec![MidiEvent::NoteOn {
                    index: 60,
                    velocity: 50,
                }],
            ),
            (
                1000,
                vec![MidiEvent::NoteOff {
                    index: 60,
                    velocity: 50,
                }],
            ),
        ];
        assert_eq!(first_offset_index(&events, 0), 0);
        assert_eq!(first_offset_index(&events, 500), 1);
        assert_eq!(first_offset_index(&events, 900), 2);
        assert_eq!(first_offset_index(&events, 1000), 2);
        assert_eq!(first_offset_index(&events, 1200), 3);
        assert!(events.is_sorted_by_key(|(o, _)| *o));
    }

    #[test]
    fn total_duration_helper_matches_sheet_notes() {
        let notes = [
            PlayNote {
                delay: 0,
                time: 750,
                note: Some('z'),
            },
            PlayNote {
                delay: 750,
                time: 500,
                note: Some('x'),
            },
        ];
        assert_eq!(total_duration_ms(&notes), 1250);
        assert_eq!(total_duration_ms(&[]), 0);
    }

    #[test]
    fn pause_toggle_ignored_when_idle() {
        let mut p = NotePlayer::new();
        assert!(!p.is_playing());
        assert!(!p.is_paused());
        assert!(!p.toggle_pause());
        assert!(!p.is_paused());
        p.stop();
        assert!(!p.is_paused());
    }
}

// silence unused import warning on non-Windows builds (crate is Windows-only)
const _: Option<*mut c_void> = None;
