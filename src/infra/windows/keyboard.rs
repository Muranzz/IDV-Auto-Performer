use super::*;
/// Send a key press/release through `SendInput` with both virtual key and
/// scan code (matches AHK's Event send mode closely enough for game input).
pub fn send_key_vk(vk: u8, down: bool) {
    unsafe {
        let scan = MapVirtualKeyW(vk as u32, 0) as u16;
        let flags = if down { 0 } else { 0x0002 }; // KEYEVENTF_KEYUP
        let mut inputs = [Input {
            r#type: 1, // INPUT_KEYBOARD
            u: InputUnion {
                ki: KeybdInput {
                    w_vk: vk as u16,
                    w_scan: scan,
                    dw_flags: flags,
                    time: 0,
                    dw_extra_info: 0,
                },
            },
        }];
        // The game's PC key hints are physical-key based. Send only the
        // left-bracket scan code so the virtual-key event cannot be mapped
        // to the wrong character by the game's keyboard layout.
        if vk == 0xDB {
            inputs[0].u.ki.w_vk = 0;
            inputs[0].u.ki.dw_flags = 0x0008 | flags; // KEYEVENTF_SCANCODE
        }
        SendInput(
            inputs.len() as UINT,
            inputs.as_ptr(),
            std::mem::size_of::<Input>() as i32,
        );
    }
}

/// Is the virtual key currently held down? (used for global F8/F9 hotkeys)
pub fn is_key_down(vk: i32) -> bool {
    unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
}
