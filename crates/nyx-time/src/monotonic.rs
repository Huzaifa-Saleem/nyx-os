//! A deterministic stopwatch driven by an explicit clock value.

use crate::Duration;

/// A monotonic stopwatch with no real clock of its own.
///
/// The caller supplies the current monotonic time (in milliseconds) on each
/// [`tick`](Monotonic::tick). The stopwatch tracks elapsed time and rejects
/// any tick that would move time backwards, so it is impossible to produce a
/// negative elapsed value. This mirrors how a kernel monotonic source behaves
/// while staying fully reproducible in tests.
///
/// ```
/// use nyx_time::Monotonic;
///
/// let mut sw = Monotonic::start(1_000);
/// assert_eq!(sw.tick(1_500).unwrap().as_millis(), 500);
/// assert_eq!(sw.elapsed().as_millis(), 500);
/// // A backwards tick is rejected and leaves state untouched.
/// assert!(sw.tick(1_200).is_none());
/// assert_eq!(sw.elapsed().as_millis(), 500);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Monotonic {
    start_ms: u64,
    last_ms: u64,
}

impl Monotonic {
    /// Starts a stopwatch anchored at `now_ms` (the current monotonic ms).
    pub const fn start(now_ms: u64) -> Self {
        Monotonic {
            start_ms: now_ms,
            last_ms: now_ms,
        }
    }

    /// Advances the stopwatch to `now_ms`.
    ///
    /// Returns the [`Duration`] elapsed since the previous tick, or `None` if
    /// `now_ms` is earlier than the last observed time (in which case the
    /// stopwatch is left unchanged).
    pub fn tick(&mut self, now_ms: u64) -> Option<Duration> {
        let delta = now_ms.checked_sub(self.last_ms)?;
        self.last_ms = now_ms;
        Some(Duration::from_millis(delta))
    }

    /// Total time elapsed since [`start`](Monotonic::start), as of the last tick.
    pub fn elapsed(&self) -> Duration {
        Duration::from_millis(self.last_ms - self.start_ms)
    }

    /// The monotonic value of the most recent tick (or the start value).
    pub const fn last(&self) -> u64 {
        self.last_ms
    }

    /// Resets the stopwatch to start fresh at `now_ms`.
    pub fn reset(&mut self, now_ms: u64) {
        self.start_ms = now_ms;
        self.last_ms = now_ms;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_stopwatch_has_zero_elapsed() {
        let sw = Monotonic::start(42);
        assert!(sw.elapsed().is_zero());
        assert_eq!(sw.last(), 42);
    }

    #[test]
    fn ticks_accumulate() {
        let mut sw = Monotonic::start(1_000);
        assert_eq!(sw.tick(1_500), Some(Duration::from_millis(500)));
        assert_eq!(sw.tick(1_750), Some(Duration::from_millis(250)));
        assert_eq!(sw.elapsed(), Duration::from_millis(750));
        assert_eq!(sw.last(), 1_750);
    }

    #[test]
    fn zero_delta_tick_is_allowed() {
        let mut sw = Monotonic::start(1_000);
        assert_eq!(sw.tick(1_000), Some(Duration::ZERO));
        assert!(sw.elapsed().is_zero());
    }

    #[test]
    fn backwards_tick_is_rejected_without_panic() {
        let mut sw = Monotonic::start(1_000);
        sw.tick(2_000).unwrap();
        assert_eq!(sw.tick(1_500), None);
        // State is preserved after a rejected tick.
        assert_eq!(sw.last(), 2_000);
        assert_eq!(sw.elapsed(), Duration::from_millis(1_000));
    }

    #[test]
    fn reset_rebases_origin() {
        let mut sw = Monotonic::start(1_000);
        sw.tick(5_000).unwrap();
        sw.reset(10_000);
        assert!(sw.elapsed().is_zero());
        assert_eq!(sw.last(), 10_000);
        assert_eq!(sw.tick(10_400), Some(Duration::from_millis(400)));
        assert_eq!(sw.elapsed(), Duration::from_millis(400));
    }

    #[test]
    fn equality_and_clone() {
        let a = Monotonic::start(7);
        let b = a.clone();
        assert_eq!(a, b);
    }

    #[test]
    fn long_running_does_not_overflow() {
        let mut sw = Monotonic::start(0);
        let big = 1_000_000_000_000u64; // ~31 years in ms
        assert_eq!(sw.tick(big), Some(Duration::from_millis(big)));
        assert_eq!(sw.elapsed(), Duration::from_millis(big));
    }
}
