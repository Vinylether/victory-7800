//! Optional local analog controller for reproducible driving measurements.
//! `VICTORY_TEST_PAD_FILE`: sequence, duration_ms, button_bits (decimal),
//! LT, RT, LX, LY, RX, RY, separated by spaces. Write atomically. A command
//! lasts at most 30 seconds and cannot renew itself. Losing focus cancels it.
//! Unset by default; no file reads or locks on the normal input path.

use super::PadState;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Default)]
struct Commands {
    sequence: Option<u64>,
    expires: Option<Instant>,
    checked: Option<Instant>,
    pad: PadState,
    reported: Option<(Option<u64>, bool, bool)>,
    delivered_polls: u64,
}

fn parse(text: &str) -> Option<(u64, Duration, PadState)> {
    let mut fields = text.split_whitespace();
    let sequence = fields.next()?.parse().ok()?;
    let ms = fields.next()?.parse::<u64>().ok()?;
    if ms > 30_000 { return None; }
    let buttons = fields.next()?.parse::<u32>().ok()?;
    if buttons & !0x3fff != 0 { return None; }
    let mut axis = [0.0; 6];
    for (index, value) in axis.iter_mut().enumerate() {
        *value = fields.next()?.parse::<f32>().ok()?;
        let low = if index < 2 { 0.0 } else { -1.0 };
        if !value.is_finite() || !(low..=1.0).contains(value) { return None; }
    }
    if fields.next().is_some() { return None; }
    Some((sequence, Duration::from_millis(ms), PadState {
        buttons, left_trigger: axis[0], right_trigger: axis[1],
        left_x: axis[2], left_y: axis[3], right_x: axis[4], right_y: axis[5],
    }))
}

impl Commands {
    fn accept(&mut self, text: &str, now: Instant) {
        match parse(text) {
            Some((sequence, duration, pad)) if self.sequence.is_none_or(|old| sequence > old) => {
                self.sequence = Some(sequence);
                self.expires = now.checked_add(duration);
                self.pad = pad;
                self.delivered_polls = 0;
            }
            None => { self.expires = None; }
            _ => {}
        }
    }

    fn current(&mut self, now: Instant, focused: bool) -> PadState {
        if !focused { self.expires = None; }
        if self.expires.is_some_and(|end| now < end) { self.pad } else { PadState::default() }
    }
}

pub(super) fn read(focused: bool) -> Option<PadState> {
    static PATH: OnceLock<Option<PathBuf>> = OnceLock::new();
    let path = PATH.get_or_init(|| std::env::var_os("VICTORY_TEST_PAD_FILE").map(PathBuf::from)).as_ref()?;
    static STATE: Mutex<Commands> = Mutex::new(Commands {
        sequence: None, expires: None, checked: None,
        pad: PadState { buttons: 0, left_trigger: 0.0, right_trigger: 0.0,
            left_x: 0.0, left_y: 0.0, right_x: 0.0, right_y: 0.0 },
        reported: None, delivered_polls: 0,
    });
    let now = Instant::now();
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if state.checked.is_none_or(|last| now.duration_since(last) >= Duration::from_millis(20)) {
        state.checked = Some(now);
        match std::fs::read_to_string(path) {
            Ok(text) => state.accept(&text, now),
            Err(_) => state.expires = None,
        }
    }
    let pad = state.current(now, focused);
    let active = state.expires.is_some_and(|end| now < end);
    if active { state.delivered_polls += 1; }
    let report = (state.sequence, focused, active);
    if state.reported != Some(report) {
        state.reported = Some(report);
        // Only transition writes, on the opt-in test path. The sequence is
        // a string so JSON readers cannot round a nanosecond-sized integer.
        let json = format!(
            "{{\"sequence\":\"{}\",\"focused\":{},\"active\":{},\"delivered_polls\":{},\"buttons\":{},\"lt\":{},\"rt\":{},\"lx\":{},\"ly\":{},\"rx\":{},\"ry\":{}}}",
            state.sequence.unwrap_or(0), focused, active, state.delivered_polls,
            pad.buttons, pad.left_trigger, pad.right_trigger,
            pad.left_x, pad.left_y, pad.right_x, pad.right_y,
        );
        let _ = std::fs::write(path.with_extension("ack.json"), json);
    }
    Some(pad)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn analog_input_expires_and_does_not_replay_after_focus_loss() {
        let now = Instant::now();
        let mut state = Commands::default();
        let command = "1 1000 32 0 0.3 -0.2 0 0 0";
        state.accept(command, now);
        assert_eq!(state.current(now, true).right_trigger, 0.3);
        assert_eq!(state.current(now, true).left_x, -0.2);
        state.accept(command, now + Duration::from_secs(1));
        assert_eq!(state.current(now + Duration::from_secs(1), true), PadState::default());
        state.accept("2 1000 0 0 0.5 0 0 0 0", now);
        assert_eq!(state.current(now, false), PadState::default());
        state.accept("2 1000 0 0 0.5 0 0 0 0", now);
        assert_eq!(state.current(now, true), PadState::default());
    }
    #[test]
    fn malformed_input_releases_the_pad() {
        for invalid in ["1 31000 0 0 1 0 0 0 0", "1 1000 0 0 NaN 0 0 0 0",
                        "1 1000 0 -1 0 0 0 0 0", "1 1000 0 0 1 2 0 0 0", "1 1000"] {
            let now = Instant::now();
            let mut state = Commands::default();
            state.accept("1 1000 0 0 1 0 0 0 0", now);
            state.accept(invalid, now);
            assert_eq!(state.current(now, true), PadState::default());
        }
    }
}
