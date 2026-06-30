//! Closed integer intervals and merged interval sets for Nyx OS.
//!
//! This crate provides [`Interval`], a closed integer range `[lo, hi]` with
//! `lo <= hi`, and [`IntervalSet`], a collection of intervals that is always
//! kept sorted and merged (no two stored intervals overlap or are adjacent).
//!
//! All logic is pure and deterministic: there is no use of wall-clock time or
//! randomness, and bad input is reported through `Option` rather than panicking.
//!
//! # Examples
//!
//! ```
//! use nyx_interval::{Interval, IntervalSet};
//!
//! let mut set = IntervalSet::new();
//! set.insert(Interval::new(1, 3).unwrap());
//! set.insert(Interval::new(4, 6).unwrap()); // adjacent -> merges into [1, 6]
//! set.insert(Interval::new(10, 12).unwrap());
//!
//! assert_eq!(set.intervals().len(), 2);
//! assert!(set.contains(5));
//! assert!(!set.contains(8));
//! assert_eq!(set.covered_length(), 9); // 6 + 3
//! ```

#![forbid(unsafe_code)]

/// A closed integer interval `[lo, hi]` with the invariant `lo <= hi`.
///
/// Construct one with [`Interval::new`], which rejects inverted bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Interval {
    /// The inclusive lower bound.
    pub lo: i64,
    /// The inclusive upper bound.
    pub hi: i64,
}

impl Interval {
    /// Creates a new interval `[lo, hi]`, returning `None` if `lo > hi`.
    ///
    /// # Examples
    ///
    /// ```
    /// use nyx_interval::Interval;
    ///
    /// assert!(Interval::new(2, 5).is_some());
    /// assert!(Interval::new(5, 2).is_none());
    /// ```
    pub fn new(lo: i64, hi: i64) -> Option<Interval> {
        if lo <= hi {
            Some(Interval { lo, hi })
        } else {
            None
        }
    }

    /// Returns `true` if `x` lies within `[lo, hi]` (inclusive on both ends).
    pub fn contains(&self, x: i64) -> bool {
        self.lo <= x && x <= self.hi
    }

    /// Returns `true` if this interval shares at least one point with `other`.
    ///
    /// Adjacency (e.g. `[1, 3]` and `[4, 6]`) is *not* an overlap; see
    /// [`Interval::is_adjacent`].
    pub fn overlaps(&self, other: &Interval) -> bool {
        self.lo <= other.hi && other.lo <= self.hi
    }

    /// Returns `true` if the two intervals touch without overlapping, i.e. one
    /// ends exactly one unit before the other begins (such as `[1, 3]` and
    /// `[4, 6]`).
    ///
    /// Returns `false` when adjacency would require integer overflow.
    pub fn is_adjacent(&self, other: &Interval) -> bool {
        matches!(self.hi.checked_add(1), Some(next) if next == other.lo)
            || matches!(other.hi.checked_add(1), Some(next) if next == self.lo)
    }

    /// Returns the overlapping portion of the two intervals, or `None` if they
    /// do not overlap.
    ///
    /// # Examples
    ///
    /// ```
    /// use nyx_interval::Interval;
    ///
    /// let a = Interval::new(1, 5).unwrap();
    /// let b = Interval::new(3, 8).unwrap();
    /// assert_eq!(a.intersection(&b), Interval::new(3, 5));
    /// ```
    pub fn intersection(&self, other: &Interval) -> Option<Interval> {
        let lo = self.lo.max(other.lo);
        let hi = self.hi.min(other.hi);
        Interval::new(lo, hi)
    }

    /// Returns the merged interval spanning both, but only when they overlap or
    /// are adjacent; otherwise returns `None` (the union would be disjoint and
    /// not representable as a single interval).
    ///
    /// # Examples
    ///
    /// ```
    /// use nyx_interval::Interval;
    ///
    /// let a = Interval::new(1, 4).unwrap();
    /// let b = Interval::new(5, 9).unwrap();
    /// assert_eq!(a.union(&b), Interval::new(1, 9)); // adjacent
    ///
    /// let c = Interval::new(20, 25).unwrap();
    /// assert_eq!(a.union(&c), None); // disjoint
    /// ```
    pub fn union(&self, other: &Interval) -> Option<Interval> {
        if self.overlaps(other) || self.is_adjacent(other) {
            Interval::new(self.lo.min(other.lo), self.hi.max(other.hi))
        } else {
            None
        }
    }

    /// Returns the number of integers contained in the interval.
    ///
    /// For a closed interval `[lo, hi]` this is `hi - lo + 1`. The result is an
    /// `i128` so that very wide intervals (up to the full `i64` span) cannot
    /// overflow.
    ///
    /// # Examples
    ///
    /// ```
    /// use nyx_interval::Interval;
    ///
    /// assert_eq!(Interval::new(3, 3).unwrap().length(), 1);
    /// assert_eq!(Interval::new(1, 6).unwrap().length(), 6);
    /// ```
    pub fn length(&self) -> i128 {
        (self.hi as i128) - (self.lo as i128) + 1
    }
}

/// A set of integers stored as a sorted, fully merged list of [`Interval`]s.
///
/// Invariant: after every [`insert`](IntervalSet::insert) the stored intervals
/// are sorted by `lo` and no two of them overlap or are adjacent.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct IntervalSet {
    intervals: Vec<Interval>,
}

impl IntervalSet {
    /// Creates an empty interval set.
    pub fn new() -> IntervalSet {
        IntervalSet {
            intervals: Vec::new(),
        }
    }

    /// Returns `true` if the set contains no intervals.
    pub fn is_empty(&self) -> bool {
        self.intervals.is_empty()
    }

    /// Inserts an interval, merging it with any existing intervals that overlap
    /// or are adjacent so the set stays sorted and minimal.
    pub fn insert(&mut self, interval: Interval) {
        // Find the contiguous run of stored intervals that must be merged with
        // the newcomer. An existing interval merges if it overlaps `interval`
        // or is adjacent to it.
        let mut merged = interval;

        // Collect the indices to merge while accumulating the spanning bounds.
        let mut start = self.intervals.len();
        let mut end = 0usize;
        let mut found = false;

        for (i, existing) in self.intervals.iter().enumerate() {
            if existing.overlaps(&merged) || existing.is_adjacent(&merged) {
                if !found {
                    start = i;
                    found = true;
                }
                end = i + 1;
                merged = Interval {
                    lo: merged.lo.min(existing.lo),
                    hi: merged.hi.max(existing.hi),
                };
            }
        }

        if found {
            // Replace the whole run [start, end) with the single merged interval.
            self.intervals.splice(start..end, std::iter::once(merged));
        } else {
            // No neighbour to merge with: insert in sorted position.
            let pos = self
                .intervals
                .partition_point(|existing| existing.lo < merged.lo);
            self.intervals.insert(pos, merged);
        }
    }

    /// Returns `true` if `x` is covered by any interval in the set.
    pub fn contains(&self, x: i64) -> bool {
        // Binary search for the last interval whose `lo <= x`, then check `hi`.
        let pos = self.intervals.partition_point(|iv| iv.lo <= x);
        if pos == 0 {
            return false;
        }
        self.intervals[pos - 1].contains(x)
    }

    /// Returns the total number of integers covered by the set.
    ///
    /// Because the stored intervals never overlap, this is simply the sum of
    /// their individual [`Interval::length`]s. The result is an `i128` so the
    /// sum cannot overflow.
    pub fn covered_length(&self) -> i128 {
        self.intervals.iter().map(|iv| iv.length()).sum()
    }

    /// Returns the merged, sorted intervals as a slice.
    pub fn intervals(&self) -> &[Interval] {
        &self.intervals
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_rejects_inverted_bounds() {
        assert_eq!(Interval::new(5, 2), None);
        assert_eq!(Interval::new(3, 3), Some(Interval { lo: 3, hi: 3 }));
        assert_eq!(Interval::new(-4, 4), Some(Interval { lo: -4, hi: 4 }));
    }

    #[test]
    fn contains_is_inclusive() {
        let iv = Interval::new(1, 5).unwrap();
        assert!(iv.contains(1));
        assert!(iv.contains(5));
        assert!(iv.contains(3));
        assert!(!iv.contains(0));
        assert!(!iv.contains(6));
    }

    #[test]
    fn overlaps_and_adjacency() {
        let a = Interval::new(1, 5).unwrap();
        let b = Interval::new(5, 9).unwrap(); // shares point 5
        let c = Interval::new(6, 9).unwrap(); // adjacent, no shared point
        let d = Interval::new(8, 9).unwrap(); // disjoint

        assert!(a.overlaps(&b));
        assert!(!a.overlaps(&c));
        assert!(a.is_adjacent(&c));
        assert!(!a.is_adjacent(&b)); // overlapping is not adjacency
        assert!(!a.overlaps(&d));
        assert!(!a.is_adjacent(&d));
    }

    #[test]
    fn intersection_behaviour() {
        let a = Interval::new(1, 5).unwrap();
        let b = Interval::new(3, 8).unwrap();
        let c = Interval::new(10, 12).unwrap();
        assert_eq!(a.intersection(&b), Interval::new(3, 5));
        assert_eq!(a.intersection(&c), None);
        // intersection is symmetric
        assert_eq!(a.intersection(&b), b.intersection(&a));
    }

    #[test]
    fn union_only_when_joined() {
        let a = Interval::new(1, 4).unwrap();
        let overlapping = Interval::new(3, 9).unwrap();
        let adjacent = Interval::new(5, 9).unwrap();
        let disjoint = Interval::new(7, 9).unwrap();

        assert_eq!(a.union(&overlapping), Interval::new(1, 9));
        assert_eq!(a.union(&adjacent), Interval::new(1, 9));
        assert_eq!(a.union(&disjoint), None);
    }

    #[test]
    fn length_counts_integers() {
        assert_eq!(Interval::new(0, 0).unwrap().length(), 1);
        assert_eq!(Interval::new(-3, 3).unwrap().length(), 7);
        // Full span must not overflow.
        assert_eq!(
            Interval::new(i64::MIN, i64::MAX).unwrap().length(),
            (i64::MAX as i128) - (i64::MIN as i128) + 1
        );
    }

    #[test]
    fn adjacency_does_not_overflow() {
        let top = Interval::new(i64::MAX, i64::MAX).unwrap();
        let other = Interval::new(0, 10).unwrap();
        // No panic, and not adjacent (would require MAX + 1).
        assert!(!top.is_adjacent(&other));
    }

    #[test]
    fn set_merges_overlapping_and_adjacent() {
        let mut set = IntervalSet::new();
        set.insert(Interval::new(1, 3).unwrap());
        set.insert(Interval::new(4, 6).unwrap()); // adjacent
        set.insert(Interval::new(6, 8).unwrap()); // overlaps
        assert_eq!(set.intervals(), &[Interval::new(1, 8).unwrap()]);
        assert_eq!(set.covered_length(), 8);
    }

    #[test]
    fn set_keeps_disjoint_sorted() {
        let mut set = IntervalSet::new();
        set.insert(Interval::new(10, 12).unwrap());
        set.insert(Interval::new(1, 3).unwrap());
        set.insert(Interval::new(5, 6).unwrap());
        assert_eq!(
            set.intervals(),
            &[
                Interval::new(1, 3).unwrap(),
                Interval::new(5, 6).unwrap(),
                Interval::new(10, 12).unwrap(),
            ]
        );
        assert_eq!(set.covered_length(), 3 + 2 + 3);
    }

    #[test]
    fn set_bridges_gap_with_spanning_insert() {
        let mut set = IntervalSet::new();
        set.insert(Interval::new(1, 2).unwrap());
        set.insert(Interval::new(5, 6).unwrap());
        set.insert(Interval::new(9, 10).unwrap());
        // One interval that touches/overlaps all three should merge them.
        set.insert(Interval::new(2, 9).unwrap());
        assert_eq!(set.intervals(), &[Interval::new(1, 10).unwrap()]);
        assert_eq!(set.covered_length(), 10);
    }

    #[test]
    fn set_contains_uses_coverage() {
        let mut set = IntervalSet::new();
        set.insert(Interval::new(1, 3).unwrap());
        set.insert(Interval::new(10, 12).unwrap());
        assert!(set.contains(1));
        assert!(set.contains(11));
        assert!(!set.contains(0));
        assert!(!set.contains(5));
        assert!(!set.contains(13));
    }

    #[test]
    fn empty_set_defaults() {
        let set = IntervalSet::new();
        assert!(set.is_empty());
        assert_eq!(set.covered_length(), 0);
        assert!(!set.contains(0));
        assert_eq!(set, IntervalSet::default());
    }

    #[test]
    fn set_handles_negative_and_duplicate_inserts() {
        let mut set = IntervalSet::new();
        set.insert(Interval::new(-5, -1).unwrap());
        set.insert(Interval::new(-5, -1).unwrap()); // duplicate
        set.insert(Interval::new(-3, 0).unwrap()); // overlaps and extends
        assert_eq!(set.intervals(), &[Interval::new(-5, 0).unwrap()]);
        assert_eq!(set.covered_length(), 6);
    }
}
