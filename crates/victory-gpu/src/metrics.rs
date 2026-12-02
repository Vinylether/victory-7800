//! Optional telemetry clocks and counters. Never use these for game time, deadlines,
//! upload budgets, synchronization, or presentation statistics.
//!
//! Some virtual machines implement QPC with a slow platform clock. Reading
//! it around each tiny operation can cost more than the operation itself.
//! `VICTORY_GPU_TIMINGS=0` omits only these diagnostic measurements.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
pub(crate) struct Stamp(Option<Instant>);

pub(crate) fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("VICTORY_GPU_TIMINGS").is_none_or(|v| v != "0"))
}

/// An observational counter, with no atomic writes when telemetry is off.
/// Do not use for fences, budgets, object lifetimes, scheduling, or frame
/// counts. Arguments are still evaluated, including any work being counted.
pub(crate) struct Counter(AtomicU64);

impl Counter {
    pub(crate) const fn new(value: u64) -> Self { Self(AtomicU64::new(value)) }

    #[inline]
    pub(crate) fn fetch_add(&self, value: u64, order: Ordering) -> u64 {
        if enabled() { self.0.fetch_add(value, order) } else { 0 }
    }

    #[inline]
    pub(crate) fn fetch_sub(&self, value: u64, order: Ordering) -> u64 {
        if enabled() { self.0.fetch_sub(value, order) } else { 0 }
    }

    #[inline]
    pub(crate) fn load(&self, order: Ordering) -> u64 { self.0.load(order) }

    #[inline]
    pub(crate) fn swap(&self, value: u64, order: Ordering) -> u64 {
        if enabled() { self.0.swap(value, order) } else { 0 }
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Run with VICTORY_GPU_TIMINGS=0 and =1 in separate test processes.
    #[test]
    fn optional_counts_preserve_work_and_enabled_totals() {
        let count = Counter::new(0);
        let work = AtomicU64::new(0);
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    for _ in 0..1000 {
                        count.fetch_add({ work.fetch_add(1, Ordering::Relaxed); 1 }, Ordering::Relaxed);
                    }
                });
            }
        });
        assert_eq!(work.load(Ordering::Relaxed), 8000);
        assert_eq!(count.load(Ordering::Relaxed), if enabled() { 8000 } else { 0 });
        count.fetch_sub(2000, Ordering::Relaxed);
        assert_eq!(count.swap(0, Ordering::Relaxed), if enabled() { 6000 } else { 0 });
        assert_eq!(count.load(Ordering::Relaxed), 0);
    }
}
