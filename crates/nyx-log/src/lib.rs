//! In-memory structured logging core for Nyx OS.
//!
//! This crate provides a small, dependency-free logging core suitable for an
//! operating system where wall-clock time and randomness are forbidden in
//! library logic. Records are sequenced with a monotonic counter (no clock),
//! stored in a bounded [`RingBuffer`] that drops the oldest entries when full,
//! and filtered by a configurable minimum [`Level`] plus an optional target.
//!
//! # Example
//!
//! ```
//! use nyx_log::{Logger, Level};
//!
//! // A logger that keeps the last 8 records and accepts Info and above.
//! let mut logger = Logger::new(8, Level::Info);
//!
//! // Below the threshold: dropped by the filter, returns None.
//! assert!(logger.log(Level::Debug, "boot", "probing devices").is_none());
//!
//! // At or above the threshold: stored, returns the assigned sequence number.
//! let seq = logger.log(Level::Warn, "boot", "device timed out").unwrap();
//! assert_eq!(seq, 0);
//!
//! assert_eq!(logger.len(), 1);
//! assert_eq!(logger.count(Level::Warn), 1);
//! assert_eq!(logger.count(Level::Debug), 0);
//! ```

/// Severity level of a log [`Record`].
///
/// Levels are totally ordered from least to most severe:
/// `Trace < Debug < Info < Warn < Error`. This ordering is what drives the
/// minimum-level filter on a [`Logger`] and [`Logger::iter_level`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    /// Extremely verbose tracing detail.
    Trace,
    /// Debugging detail useful during development.
    Debug,
    /// Normal informational messages.
    Info,
    /// Something unexpected but recoverable.
    Warn,
    /// A serious error condition.
    Error,
}

impl Level {
    /// All levels in ascending order of severity.
    ///
    /// Useful for iterating over per-level counts.
    pub const ALL: [Level; 5] = [
        Level::Trace,
        Level::Debug,
        Level::Info,
        Level::Warn,
        Level::Error,
    ];

    /// Returns the lowercase, fixed string name of this level.
    ///
    /// ```
    /// use nyx_log::Level;
    /// assert_eq!(Level::Warn.as_str(), "warn");
    /// ```
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Trace => "trace",
            Level::Debug => "debug",
            Level::Info => "info",
            Level::Warn => "warn",
            Level::Error => "error",
        }
    }

    /// Zero-based index of this level within [`Level::ALL`].
    fn index(self) -> usize {
        match self {
            Level::Trace => 0,
            Level::Debug => 1,
            Level::Info => 2,
            Level::Warn => 3,
            Level::Error => 4,
        }
    }
}

/// A single structured log entry.
///
/// Records are immutable once created. The `seq` field is assigned by the
/// [`Logger`] from a monotonic counter, giving a deterministic, clock-free
/// total order across all records produced by one logger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    /// Monotonic sequence number assigned at creation time.
    pub seq: u64,
    /// Severity of this record.
    pub level: Level,
    /// Subsystem or module that produced the record (e.g. `"boot"`).
    pub target: String,
    /// The human-readable log message.
    pub message: String,
}

/// A fixed-capacity FIFO buffer that overwrites the oldest element when full.
///
/// The buffer never reallocates after construction and never panics on push.
/// When at capacity, [`RingBuffer::push`] evicts and returns the oldest stored
/// element. A capacity of `0` stores nothing and reports every push as evicted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RingBuffer<T> {
    buf: Vec<T>,
    /// Index of the oldest element in `buf` when the buffer is full.
    head: usize,
    capacity: usize,
}

impl<T> RingBuffer<T> {
    /// Creates an empty ring buffer that holds at most `capacity` elements.
    pub fn new(capacity: usize) -> Self {
        RingBuffer {
            buf: Vec::with_capacity(capacity),
            head: 0,
            capacity,
        }
    }

    /// Maximum number of elements the buffer can hold.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Current number of stored elements.
    pub fn len(&self) -> usize {
        self.buf.len()
    }

    /// Returns `true` if no elements are stored.
    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    /// Returns `true` if the buffer is at capacity.
    pub fn is_full(&self) -> bool {
        self.capacity != 0 && self.buf.len() == self.capacity
    }

    /// Pushes `value`, evicting and returning the oldest element if full.
    ///
    /// Returns `Some(old)` when an element was dropped to make room, otherwise
    /// `None`. With a zero capacity, the pushed value is immediately returned.
    pub fn push(&mut self, value: T) -> Option<T> {
        if self.capacity == 0 {
            return Some(value);
        }
        if self.buf.len() < self.capacity {
            // Still filling: append in order. `head` stays at 0.
            self.buf.push(value);
            None
        } else {
            // Full: replace the oldest slot and advance the head.
            let old = std::mem::replace(&mut self.buf[self.head], value);
            self.head = (self.head + 1) % self.capacity;
            Some(old)
        }
    }

    /// Returns an iterator over the stored elements from oldest to newest.
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        let len = self.buf.len();
        (0..len).map(move |i| {
            // Before the buffer is full, `head` is 0 so this is identity order;
            // once full, elements wrap starting at `head`.
            let idx = (self.head + i) % self.capacity.max(1);
            &self.buf[idx]
        })
    }

    /// Removes all stored elements, keeping the configured capacity.
    pub fn clear(&mut self) {
        self.buf.clear();
        self.head = 0;
    }
}

/// A structured, in-memory logger with level and target filtering.
///
/// The logger owns a bounded [`RingBuffer`] of [`Record`]s and a monotonic
/// sequence counter. It is fully deterministic: sequence numbers come from the
/// counter, never from a clock, and identical call sequences produce identical
/// state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Logger {
    buffer: RingBuffer<Record>,
    min_level: Level,
    target_filter: Option<String>,
    next_seq: u64,
    /// Per-level counts of records that passed the filter, indexed by
    /// [`Level::index`].
    counts: [u64; 5],
}

impl Logger {
    /// Creates a logger storing up to `capacity` records and accepting records
    /// whose level is at least `min_level`.
    pub fn new(capacity: usize, min_level: Level) -> Self {
        Logger {
            buffer: RingBuffer::new(capacity),
            min_level,
            target_filter: None,
            next_seq: 0,
            counts: [0; 5],
        }
    }

    /// Restricts logging to records whose target exactly equals `target`.
    ///
    /// Returns the logger for builder-style chaining.
    pub fn with_target_filter(mut self, target: impl Into<String>) -> Self {
        self.target_filter = Some(target.into());
        self
    }

    /// The minimum level currently accepted by the filter.
    pub fn min_level(&self) -> Level {
        self.min_level
    }

    /// Sets the minimum accepted level. Existing records are unaffected.
    pub fn set_min_level(&mut self, level: Level) {
        self.min_level = level;
    }

    /// The active target filter, if any.
    pub fn target_filter(&self) -> Option<&str> {
        self.target_filter.as_deref()
    }

    /// Returns `true` if a record with `level` and `target` would be accepted.
    pub fn accepts(&self, level: Level, target: &str) -> bool {
        if level < self.min_level {
            return false;
        }
        match &self.target_filter {
            Some(t) => t == target,
            None => true,
        }
    }

    /// Records a log entry if it passes the level and target filters.
    ///
    /// On success the entry is stored (evicting the oldest record if the buffer
    /// is full) and its assigned sequence number is returned. Returns `None`
    /// when the entry is filtered out; no sequence number is consumed in that
    /// case, keeping sequence numbers contiguous across stored records.
    pub fn log(
        &mut self,
        level: Level,
        target: impl Into<String>,
        message: impl Into<String>,
    ) -> Option<u64> {
        let target = target.into();
        if !self.accepts(level, &target) {
            return None;
        }
        let seq = self.next_seq;
        self.next_seq += 1;
        self.counts[level.index()] += 1;
        self.buffer.push(Record {
            seq,
            level,
            target,
            message: message.into(),
        });
        Some(seq)
    }

    /// Returns an iterator over currently stored records, oldest first.
    ///
    /// Note that records evicted by the ring buffer are not included, while
    /// per-level [`Logger::count`]s reflect every accepted record ever logged.
    pub fn records(&self) -> impl Iterator<Item = &Record> {
        self.buffer.iter()
    }

    /// Returns the stored records whose level is at least `min`, oldest first.
    pub fn iter_level(&self, min: Level) -> impl Iterator<Item = &Record> {
        self.buffer.iter().filter(move |r| r.level >= min)
    }

    /// Number of accepted records logged at exactly `level`.
    ///
    /// This counter includes records that have since been evicted from the
    /// bounded buffer.
    pub fn count(&self, level: Level) -> u64 {
        self.counts[level.index()]
    }

    /// Total number of accepted records logged across all levels.
    pub fn total(&self) -> u64 {
        self.counts.iter().sum()
    }

    /// Number of records currently held in the buffer.
    pub fn len(&self) -> usize {
        self.buffer.len()
    }

    /// Returns `true` if no records are currently stored.
    pub fn is_empty(&self) -> bool {
        self.buffer.is_empty()
    }

    /// The next sequence number that will be assigned.
    pub fn next_seq(&self) -> u64 {
        self.next_seq
    }

    /// Clears stored records but preserves counters and the sequence counter.
    ///
    /// This models flushing the in-memory view without rewinding the
    /// deterministic sequence, so newly logged records keep increasing `seq`.
    pub fn clear(&mut self) {
        self.buffer.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_ordering_is_total_and_ascending() {
        assert!(Level::Trace < Level::Debug);
        assert!(Level::Debug < Level::Info);
        assert!(Level::Info < Level::Warn);
        assert!(Level::Warn < Level::Error);
        // ALL is sorted ascending.
        let mut sorted = Level::ALL;
        sorted.sort();
        assert_eq!(sorted, Level::ALL);
        assert_eq!(Level::Error.as_str(), "error");
    }

    #[test]
    fn log_below_min_level_is_filtered_and_consumes_no_seq() {
        let mut logger = Logger::new(4, Level::Info);
        assert_eq!(logger.log(Level::Trace, "sys", "noise"), None);
        assert_eq!(logger.log(Level::Debug, "sys", "noise"), None);
        // No seq consumed by filtered entries.
        assert_eq!(logger.next_seq(), 0);
        let seq = logger.log(Level::Info, "sys", "ok").unwrap();
        assert_eq!(seq, 0);
        assert_eq!(logger.next_seq(), 1);
        assert_eq!(logger.len(), 1);
    }

    #[test]
    fn seq_is_monotonic_and_deterministic() {
        let mut logger = Logger::new(16, Level::Trace);
        let s0 = logger.log(Level::Trace, "a", "0").unwrap();
        let s1 = logger.log(Level::Error, "b", "1").unwrap();
        let s2 = logger.log(Level::Info, "c", "2").unwrap();
        assert_eq!((s0, s1, s2), (0, 1, 2));
        let seqs: Vec<u64> = logger.records().map(|r| r.seq).collect();
        assert_eq!(seqs, vec![0, 1, 2]);
    }

    #[test]
    fn ring_buffer_drops_oldest_when_full() {
        let mut logger = Logger::new(3, Level::Trace);
        for i in 0..5 {
            logger.log(Level::Info, "t", format!("m{i}")).unwrap();
        }
        // Only the last 3 records remain in the buffer.
        assert_eq!(logger.len(), 3);
        let msgs: Vec<&str> = logger.records().map(|r| r.message.as_str()).collect();
        assert_eq!(msgs, vec!["m2", "m3", "m4"]);
        let seqs: Vec<u64> = logger.records().map(|r| r.seq).collect();
        assert_eq!(seqs, vec![2, 3, 4]);
        // But the per-level counter still reflects all 5 accepted records.
        assert_eq!(logger.count(Level::Info), 5);
        assert_eq!(logger.total(), 5);
    }

    #[test]
    fn target_filter_only_accepts_matching_target() {
        let mut logger = Logger::new(8, Level::Trace).with_target_filter("net");
        assert_eq!(logger.target_filter(), Some("net"));
        assert!(logger.log(Level::Error, "disk", "io error").is_none());
        assert!(logger.log(Level::Info, "net", "link up").is_some());
        assert_eq!(logger.len(), 1);
        assert!(logger.accepts(Level::Trace, "net"));
        assert!(!logger.accepts(Level::Trace, "disk"));
    }

    #[test]
    fn iter_level_filters_by_minimum_severity() {
        let mut logger = Logger::new(8, Level::Trace);
        logger.log(Level::Trace, "t", "trace").unwrap();
        logger.log(Level::Info, "t", "info").unwrap();
        logger.log(Level::Warn, "t", "warn").unwrap();
        logger.log(Level::Error, "t", "error").unwrap();
        let warn_and_up: Vec<&str> = logger
            .iter_level(Level::Warn)
            .map(|r| r.message.as_str())
            .collect();
        assert_eq!(warn_and_up, vec!["warn", "error"]);
    }

    #[test]
    fn counts_track_each_level_independently() {
        let mut logger = Logger::new(32, Level::Trace);
        logger.log(Level::Info, "t", "a").unwrap();
        logger.log(Level::Info, "t", "b").unwrap();
        logger.log(Level::Error, "t", "c").unwrap();
        assert_eq!(logger.count(Level::Info), 2);
        assert_eq!(logger.count(Level::Error), 1);
        assert_eq!(logger.count(Level::Warn), 0);
        let total: u64 = Level::ALL.iter().map(|&l| logger.count(l)).sum();
        assert_eq!(total, logger.total());
        assert_eq!(total, 3);
    }

    #[test]
    fn zero_capacity_logger_stores_nothing_but_counts() {
        let mut logger = Logger::new(0, Level::Trace);
        let seq = logger.log(Level::Error, "t", "lost").unwrap();
        assert_eq!(seq, 0);
        assert_eq!(logger.len(), 0);
        assert!(logger.is_empty());
        assert_eq!(logger.records().count(), 0);
        // Counter still advances deterministically.
        assert_eq!(logger.count(Level::Error), 1);
        assert_eq!(logger.next_seq(), 1);
    }

    #[test]
    fn clear_preserves_counts_and_seq() {
        let mut logger = Logger::new(4, Level::Trace);
        logger.log(Level::Info, "t", "a").unwrap();
        logger.log(Level::Info, "t", "b").unwrap();
        logger.clear();
        assert!(logger.is_empty());
        assert_eq!(logger.count(Level::Info), 2);
        // Sequence keeps climbing after a clear.
        let seq = logger.log(Level::Info, "t", "c").unwrap();
        assert_eq!(seq, 2);
    }

    #[test]
    fn ring_buffer_direct_eviction_semantics() {
        let mut rb: RingBuffer<u32> = RingBuffer::new(2);
        assert_eq!(rb.push(1), None);
        assert_eq!(rb.push(2), None);
        assert!(rb.is_full());
        assert_eq!(rb.push(3), Some(1));
        assert_eq!(rb.push(4), Some(2));
        let items: Vec<u32> = rb.iter().copied().collect();
        assert_eq!(items, vec![3, 4]);
        assert_eq!(rb.capacity(), 2);
    }
}
