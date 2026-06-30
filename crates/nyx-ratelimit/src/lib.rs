//! A deterministic token-bucket rate limiter with explicit, caller-supplied time.
//!
//! This crate models the classic token-bucket algorithm without any reliance on a
//! real clock or randomness. Every operation that depends on elapsed time takes a
//! `now` value (in seconds) supplied by the caller, which makes behaviour fully
//! deterministic and trivially testable.
//!
//! A bucket holds up to `capacity` tokens and refills at `refill_per_sec` tokens
//! per second, never exceeding its capacity. Acquiring tokens succeeds when enough
//! are available after accounting for the time elapsed since the last operation.
//!
//! All inputs are validated: non-finite (NaN / infinite) and negative time values
//! are rejected, and construction with invalid parameters returns an error instead
//! of panicking.
//!
//! # Example
//!
//! ```
//! use nyx_ratelimit::TokenBucket;
//!
//! // 10-token bucket refilling at 5 tokens/sec, starting at t = 0.
//! let mut bucket = TokenBucket::new(10.0, 5.0, 0.0).unwrap();
//!
//! // Spend all 10 tokens immediately.
//! assert!(bucket.try_acquire(10.0, 0.0));
//! // Bucket is now empty, so another acquire fails.
//! assert!(!bucket.try_acquire(1.0, 0.0));
//!
//! // We need to wait 1/5 second for a single token to refill.
//! assert_eq!(bucket.retry_after(1.0, 0.0), 0.2);
//!
//! // After 2 seconds, 10 tokens have refilled (capped at capacity).
//! assert_eq!(bucket.available(2.0), 10.0);
//! assert!(bucket.try_acquire(10.0, 2.0));
//! ```

#![forbid(unsafe_code)]

use std::error::Error;
use std::fmt;

/// Errors returned when constructing a [`TokenBucket`] with invalid parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BucketError {
    /// `capacity` was not a finite, strictly positive number.
    InvalidCapacity,
    /// `refill_per_sec` was not a finite, non-negative number.
    InvalidRefillRate,
    /// The initial `now` value was not a finite, non-negative number.
    InvalidTime,
}

impl fmt::Display for BucketError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BucketError::InvalidCapacity => {
                write!(f, "capacity must be a finite number greater than zero")
            }
            BucketError::InvalidRefillRate => {
                write!(f, "refill rate must be a finite, non-negative number")
            }
            BucketError::InvalidTime => {
                write!(f, "time must be a finite, non-negative number")
            }
        }
    }
}

impl Error for BucketError {}

/// A token bucket whose refill is driven entirely by caller-supplied time.
///
/// Time is expressed in seconds as `f64`. The bucket records the most recent
/// `now` it has seen; subsequent operations refill the bucket based on the
/// elapsed time relative to that recorded instant. Supplying a `now` earlier
/// than the recorded instant (clock going backwards) does not remove tokens —
/// elapsed time is clamped to be non-negative.
#[derive(Debug, Clone, PartialEq)]
pub struct TokenBucket {
    capacity: f64,
    refill_per_sec: f64,
    tokens: f64,
    last: f64,
}

/// Returns `true` if `v` is finite and non-negative.
fn is_valid_nonneg(v: f64) -> bool {
    v.is_finite() && v >= 0.0
}

impl TokenBucket {
    /// Creates a new full token bucket.
    ///
    /// * `capacity` — maximum number of tokens the bucket can hold; must be
    ///   finite and strictly greater than zero.
    /// * `refill_per_sec` — tokens added per second; must be finite and
    ///   non-negative (zero means the bucket never refills).
    /// * `now` — the initial reference time in seconds; must be finite and
    ///   non-negative.
    ///
    /// The bucket starts full (holding `capacity` tokens).
    ///
    /// # Errors
    ///
    /// Returns a [`BucketError`] describing the first invalid argument.
    pub fn new(capacity: f64, refill_per_sec: f64, now: f64) -> Result<Self, BucketError> {
        if !capacity.is_finite() || capacity <= 0.0 {
            return Err(BucketError::InvalidCapacity);
        }
        if !is_valid_nonneg(refill_per_sec) {
            return Err(BucketError::InvalidRefillRate);
        }
        if !is_valid_nonneg(now) {
            return Err(BucketError::InvalidTime);
        }
        Ok(TokenBucket {
            capacity,
            refill_per_sec,
            tokens: capacity,
            last: now,
        })
    }

    /// The configured maximum number of tokens.
    pub fn capacity(&self) -> f64 {
        self.capacity
    }

    /// The configured refill rate in tokens per second.
    pub fn refill_per_sec(&self) -> f64 {
        self.refill_per_sec
    }

    /// Computes how many tokens would be present at `now` without mutating the
    /// bucket. Invalid (`NaN`/infinite/negative) or stale (earlier than the last
    /// recorded time) `now` values yield no additional refill.
    fn tokens_at(&self, now: f64) -> f64 {
        if !is_valid_nonneg(now) || now <= self.last {
            return self.tokens;
        }
        let elapsed = now - self.last;
        let refilled = self.tokens + elapsed * self.refill_per_sec;
        if refilled > self.capacity {
            self.capacity
        } else {
            refilled
        }
    }

    /// Returns the number of tokens available at `now`, accounting for refill
    /// since the last operation, without consuming anything.
    ///
    /// An invalid or backwards `now` is treated as "no time has passed".
    pub fn available(&self, now: f64) -> f64 {
        self.tokens_at(now)
    }

    /// Attempts to consume `tokens` from the bucket at time `now`.
    ///
    /// The bucket is first refilled based on the time elapsed since the last
    /// operation (capped at capacity). If at least `tokens` are then available,
    /// they are consumed and `true` is returned; otherwise the bucket is left
    /// with its refilled amount and `false` is returned.
    ///
    /// The internal "last seen" time advances to `now` whenever `now` is a valid
    /// time at or after the previous one, regardless of success. Requests for a
    /// non-positive, `NaN`, or infinite `tokens` amount are rejected (`false`):
    /// a request of `0.0` or less is not a meaningful acquisition. A request
    /// larger than `capacity` can never succeed and returns `false`.
    pub fn try_acquire(&mut self, tokens: f64, now: f64) -> bool {
        if !tokens.is_finite() || tokens <= 0.0 {
            return false;
        }

        // Refill first, advancing the clock if `now` is valid and not in the past.
        let current = self.tokens_at(now);
        self.tokens = current;
        if is_valid_nonneg(now) && now > self.last {
            self.last = now;
        }

        if tokens > self.capacity {
            return false;
        }
        if current + f64::EPSILON >= tokens {
            // Clamp to avoid tiny negative residue from floating-point rounding.
            self.tokens = (current - tokens).max(0.0);
            true
        } else {
            false
        }
    }

    /// Returns the number of seconds the caller must wait from `now` until
    /// `tokens` tokens are available.
    ///
    /// Returns `0.0` if the tokens are already available at `now`. Returns
    /// [`f64::INFINITY`] if the request can never be satisfied — either because
    /// `tokens` exceeds the bucket's capacity, or because the bucket does not
    /// refill (`refill_per_sec == 0`) and currently lacks enough tokens.
    ///
    /// Invalid `tokens` requests (non-positive, `NaN`, infinite) return `0.0`,
    /// mirroring the fact that [`try_acquire`](Self::try_acquire) treats them as
    /// no-ops.
    pub fn retry_after(&self, tokens: f64, now: f64) -> f64 {
        if !tokens.is_finite() || tokens <= 0.0 {
            return 0.0;
        }
        if tokens > self.capacity {
            return f64::INFINITY;
        }

        let current = self.tokens_at(now);
        if current + f64::EPSILON >= tokens {
            return 0.0;
        }
        if self.refill_per_sec <= 0.0 {
            return f64::INFINITY;
        }
        (tokens - current) / self.refill_per_sec
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_rejects_invalid_capacity() {
        assert_eq!(TokenBucket::new(0.0, 1.0, 0.0), Err(BucketError::InvalidCapacity));
        assert_eq!(TokenBucket::new(-5.0, 1.0, 0.0), Err(BucketError::InvalidCapacity));
        assert_eq!(TokenBucket::new(f64::NAN, 1.0, 0.0), Err(BucketError::InvalidCapacity));
        assert_eq!(
            TokenBucket::new(f64::INFINITY, 1.0, 0.0),
            Err(BucketError::InvalidCapacity)
        );
    }

    #[test]
    fn new_rejects_invalid_refill_and_time() {
        assert_eq!(
            TokenBucket::new(10.0, -1.0, 0.0),
            Err(BucketError::InvalidRefillRate)
        );
        assert_eq!(
            TokenBucket::new(10.0, f64::NAN, 0.0),
            Err(BucketError::InvalidRefillRate)
        );
        assert_eq!(TokenBucket::new(10.0, 1.0, -1.0), Err(BucketError::InvalidTime));
        assert_eq!(
            TokenBucket::new(10.0, 1.0, f64::INFINITY),
            Err(BucketError::InvalidTime)
        );
    }

    #[test]
    fn starts_full() {
        let bucket = TokenBucket::new(10.0, 5.0, 0.0).unwrap();
        assert_eq!(bucket.available(0.0), 10.0);
        assert_eq!(bucket.capacity(), 10.0);
        assert_eq!(bucket.refill_per_sec(), 5.0);
    }

    #[test]
    fn acquire_consumes_tokens() {
        let mut bucket = TokenBucket::new(10.0, 1.0, 0.0).unwrap();
        assert!(bucket.try_acquire(4.0, 0.0));
        assert_eq!(bucket.available(0.0), 6.0);
        assert!(bucket.try_acquire(6.0, 0.0));
        assert_eq!(bucket.available(0.0), 0.0);
        assert!(!bucket.try_acquire(1.0, 0.0));
    }

    #[test]
    fn refills_over_time_and_caps_at_capacity() {
        let mut bucket = TokenBucket::new(10.0, 5.0, 0.0).unwrap();
        assert!(bucket.try_acquire(10.0, 0.0));
        assert_eq!(bucket.available(0.0), 0.0);
        // 1 second -> 5 tokens.
        assert_eq!(bucket.available(1.0), 5.0);
        // 10 seconds -> would be 50 but capped at 10.
        assert_eq!(bucket.available(10.0), 10.0);
        // Consume after the cap; only capacity should be available.
        assert!(bucket.try_acquire(10.0, 10.0));
        assert!(!bucket.try_acquire(0.001, 10.0));
    }

    #[test]
    fn acquire_larger_than_capacity_always_fails() {
        let mut bucket = TokenBucket::new(5.0, 1.0, 0.0).unwrap();
        assert!(!bucket.try_acquire(6.0, 0.0));
        // No tokens were consumed by the failed oversized request.
        assert_eq!(bucket.available(0.0), 5.0);
    }

    #[test]
    fn retry_after_basic() {
        let mut bucket = TokenBucket::new(10.0, 5.0, 0.0).unwrap();
        assert_eq!(bucket.retry_after(5.0, 0.0), 0.0);
        assert!(bucket.try_acquire(10.0, 0.0));
        // Need 1 token, refilling at 5/sec -> 0.2 s.
        assert_eq!(bucket.retry_after(1.0, 0.0), 0.2);
        // Need all 10, refilling at 5/sec -> 2.0 s.
        assert_eq!(bucket.retry_after(10.0, 0.0), 2.0);
    }

    #[test]
    fn retry_after_infinite_when_unsatisfiable() {
        let mut bucket = TokenBucket::new(10.0, 0.0, 0.0).unwrap();
        // Exceeds capacity -> never satisfiable.
        assert_eq!(bucket.retry_after(20.0, 0.0), f64::INFINITY);
        // Empty, zero refill -> never satisfiable.
        assert!(bucket.try_acquire(10.0, 0.0));
        assert_eq!(bucket.retry_after(1.0, 0.0), f64::INFINITY);
    }

    #[test]
    fn invalid_inputs_are_guarded() {
        let mut bucket = TokenBucket::new(10.0, 5.0, 5.0).unwrap();
        // Non-positive / non-finite acquire amounts are rejected without effect.
        assert!(!bucket.try_acquire(0.0, 5.0));
        assert!(!bucket.try_acquire(-1.0, 5.0));
        assert!(!bucket.try_acquire(f64::NAN, 5.0));
        assert!(!bucket.try_acquire(f64::INFINITY, 5.0));
        assert_eq!(bucket.available(5.0), 10.0);

        // Invalid `now` for available/retry_after acts as "no time passed".
        assert_eq!(bucket.available(f64::NAN), 10.0);
        assert_eq!(bucket.retry_after(0.0, 5.0), 0.0);
        assert_eq!(bucket.retry_after(f64::NAN, 5.0), 0.0);
    }

    #[test]
    fn backwards_time_does_not_drain_or_advance() {
        let mut bucket = TokenBucket::new(10.0, 5.0, 100.0).unwrap();
        assert!(bucket.try_acquire(10.0, 100.0));
        // A `now` in the past should not change tokens nor the recorded time.
        assert_eq!(bucket.available(50.0), 0.0);
        assert!(!bucket.try_acquire(1.0, 50.0));
        // Forward progress from the real last time (100) still works.
        assert_eq!(bucket.available(101.0), 5.0);
    }

    #[test]
    fn error_display_messages() {
        assert!(!BucketError::InvalidCapacity.to_string().is_empty());
        assert!(!BucketError::InvalidRefillRate.to_string().is_empty());
        assert!(!BucketError::InvalidTime.to_string().is_empty());
    }
}
