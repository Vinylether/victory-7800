//! Optional telemetry clocks. Never use these for game time, deadlines,
//! upload budgets, synchronization, or presentation statistics.
//!
//! Some virtual machines implement QPC with a slow platform clock. Reading
//! it around each tiny operation can cost more than the operation itself.
//! `VICTORY_GPU_TIMINGS=0` omits only these diagnostic measurements.

use std::sync::OnceLock;
use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
pub(crate) struct Stamp(Option<Instant>);

pub(crate) fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("VICTORY_GPU_TIMINGS").is_none_or(|v| v != "0"))
}

impl Stamp {
    pub(crate) fn now() -> Self {
        Self(enabled().then(Instant::now))
    }

    pub(crate) fn elapsed(self) -> Duration {
        self.0.map_or(Duration::ZERO, |t| t.elapsed())
    }
}

impl std::ops::Sub for Stamp {
    type Output = Duration;
    fn sub(self, earlier: Self) -> Duration {
        match (self.0, earlier.0) {
            (Some(now), Some(before)) => now.saturating_duration_since(before),
            _ => Duration::ZERO,
        }
    }
}
