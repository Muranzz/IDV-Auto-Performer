//! Global hotkeys (F8 = stop, F9 = start, F10 = pause / resume), ported from
//! the AHK `F8::` / `F9::` and extended with F10.
//!
//! Rather than registering hotkeys with the window message loop, a small
//! background thread polls `GetAsyncKeyState` and emits rising-edge events.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;

const VK_F8: i32 = 0x77;
const VK_F9: i32 = 0x78;
const VK_F10: i32 = 0x79;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hotkey {
    Stop,
    Play,
    PauseToggle,
}

pub fn spawn(stop_flag: Arc<AtomicBool>) -> Receiver<Hotkey> {
    let (tx, rx): (Sender<Hotkey>, Receiver<Hotkey>) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut f8_prev = false;
        let mut f9_prev = false;
        let mut f10_prev = false;
        while !stop_flag.load(Ordering::Relaxed) {
            let f8 = win_is_down(VK_F8);
            if f8 && !f8_prev {
                let _ = tx.send(Hotkey::Stop);
            }
            f8_prev = f8;
            let f9 = win_is_down(VK_F9);
            if f9 && !f9_prev {
                let _ = tx.send(Hotkey::Play);
            }
            f9_prev = f9;
            let f10 = win_is_down(VK_F10);
            if f10 && !f10_prev {
                let _ = tx.send(Hotkey::PauseToggle);
            }
            f10_prev = f10;
            std::thread::sleep(std::time::Duration::from_millis(8));
        }
    });
    rx
}

fn win_is_down(vk: i32) -> bool {
    crate::infra::windows::is_key_down(vk)
}
