use super::*;
pub fn local_time() -> SystemTime {
    let mut st = SystemTime::default();
    unsafe {
        GetLocalTime(&mut st);
    }
    st
}

/// `(hour, minute, second, millisecond)` for log lines.
pub fn local_clock() -> (u16, u16, u16, u16) {
    let st = local_time();
    (st.hour, st.minute, st.second, st.milliseconds)
}

pub fn timer_resolution_begin() {
    unsafe {
        timeBeginPeriod(1);
    }
}

pub fn timer_resolution_end() {
    unsafe {
        timeEndPeriod(1);
    }
}

pub fn sleep_ms(ms: u32) {
    unsafe {
        Sleep(ms);
    }
}
