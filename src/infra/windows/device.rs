use super::*;
#[link(name = "winmm")]
extern "system" {
    pub fn midiOutOpen(
        hmo: *mut HANDLE,
        device_id: UINT,
        callback: usize,
        instance: usize,
        flags: DWORD,
    ) -> UINT;
    pub fn midiOutClose(hmo: HANDLE) -> UINT;
    pub fn midiOutShortMsg(hmo: HANDLE, msg: DWORD) -> UINT;
    pub fn midiOutSetVolume(hmo: HANDLE, volume: DWORD) -> UINT;
    pub fn midiOutReset(hmo: HANDLE) -> UINT;
    pub fn timeBeginPeriod(period: UINT) -> UINT;
    pub fn timeEndPeriod(period: UINT) -> UINT;
}
