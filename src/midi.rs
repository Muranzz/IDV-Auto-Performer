//! MIDI output device and sheet playback thread.
//!
//! Port of `lib/Music.ahk` (`MIDIOutputDevice` + `NotePlayer`) using the
//! Windows `winmm` API directly. The device is optional: like the original,
//! on systems without a MIDI output device the app still plays in Identity V,
//! it just cannot "Listen".

use std::collections::BTreeSet;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::sheet::{MidiEvent, Timeline};
use crate::win;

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

pub struct NotePlayer {
    handle: Option<usize>,
    pub timeline: Timeline,
    playing: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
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
            handle,
            timeline: Timeline::new(),
            playing: Arc::new(AtomicBool::new(false)),
            stop: Arc::new(AtomicBool::new(false)),
            thread: None,
        }
    }

    pub fn has_device(&self) -> bool {
        self.handle.is_some()
    }

    pub fn is_playing(&self) -> bool {
        self.playing.load(Ordering::SeqCst)
    }

    /// Stop playback (if any) and clear the timeline (AHK `Reset`).
    pub fn reset(&mut self) {
        self.stop();
        self.timeline.clear();
    }

    /// Start playing the current timeline (AHK `Start`).
    pub fn start(&mut self) {
        if self.is_playing() {
            return;
        }
        let Some(handle) = self.handle else {
            return;
        };
        // join a finished thread so we don't leak handles
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }

        let mut steps: Vec<(i64, Vec<MidiEvent>)> = Vec::new();
        let mut prev = 0i64;
        for (offset, events) in &self.timeline.map {
            let gap = (*offset - prev).max(0);
            steps.push((gap, events.clone()));
            prev = *offset;
        }
        if steps.is_empty() {
            return;
        }
        self.stop.store(false, Ordering::SeqCst);
        self.playing.store(true, Ordering::SeqCst);
        let stop = self.stop.clone();
        let playing = self.playing.clone();
        self.thread = Some(std::thread::spawn(move || {
            run_sequence(handle, steps, stop, playing);
        }));
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        self.playing.store(false, Ordering::SeqCst);
    }

    /// Play a single short note as a startup sound effect (e.g. a chime).
    /// Never starts timeline playback, and stays silent while a sheet
    /// preview is already playing. The note is released by a detached
    /// timer thread after `hold_ms`.
    pub fn play_chime(&mut self, note: u8, instrument: u8) {
        let Some(handle) = self.handle else {
            return;
        };
        if self.is_playing() {
            return;
        }
        send_program(handle, instrument);
        send_note_on(handle, note, 90);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(450));
            send_note_off(handle, note, 90);
        });
    }
}

impl Default for NotePlayer {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for NotePlayer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        if let Some(h) = self.handle.take() {
            unsafe {
                win::midiOutReset(h as win::HANDLE);
                win::midiOutClose(h as win::HANDLE);
            }
        }
    }
}

fn run_sequence(
    handle: usize,
    steps: Vec<(i64, Vec<MidiEvent>)>,
    stop: Arc<AtomicBool>,
    playing: Arc<AtomicBool>,
) {
    let mut active: BTreeSet<u8> = BTreeSet::new();
    'outer: for (gap, events) in steps {
        let deadline = Instant::now() + Duration::from_millis(gap.max(0) as u64);
        loop {
            if stop.load(Ordering::SeqCst) {
                break 'outer;
            }
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            let remaining = deadline - now;
            std::thread::sleep(remaining.min(Duration::from_millis(2)));
        }
        for ev in events {
            match ev {
                MidiEvent::Instrument(sound) => send_program(handle, sound),
                MidiEvent::NoteOn { index, velocity } => {
                    send_note_on(handle, index, velocity);
                    active.insert(index);
                }
                MidiEvent::NoteOff { index, velocity } => {
                    send_note_off(handle, index, velocity);
                    active.remove(&index);
                }
            }
        }
    }
    // turn off any still-active notes
    for index in active {
        send_note_off(handle, index, 100);
    }
    playing.store(false, Ordering::SeqCst);
}

// silence unused import warning on non-Windows builds (crate is Windows-only)
const _: Option<*mut c_void> = None;
