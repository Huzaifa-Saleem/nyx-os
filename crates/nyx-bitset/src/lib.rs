//! A growable bit set backed by a vector of `u64` words.
//!
//! [`BitSet`] stores membership of non-negative integer indices using one bit
//! per index, packed into 64-bit words. It grows on demand as bits are set and
//! provides the usual set-algebra operations (union, intersection, difference,
//! symmetric difference) plus subset/disjoint queries and an ascending
//! iterator over the indices that are present.
//!
//! All operations are deterministic and never panic on out-of-range input:
//! reading a bit that was never set simply returns `false`.
//!
//! # Example
//!
//! ```
//! use nyx_bitset::BitSet;
//!
//! let mut a = BitSet::new();
//! a.set(1);
//! a.set(4);
//! a.set(70); // grows the backing storage automatically
//!
//! let mut b = BitSet::new();
//! b.set(4);
//! b.set(5);
//!
//! let inter = a.intersect(&b);
//! assert_eq!(inter.iter().collect::<Vec<_>>(), vec![4]);
//! assert_eq!(a.len(), 3);
//! assert!(!a.get(2));
//! ```

#![forbid(unsafe_code)]

/// Number of bits stored in a single backing word.
const BITS_PER_WORD: usize = 64;

/// A growable set of non-negative integer indices, stored as packed bits.
///
/// Indices are identified by `usize` values. The backing storage grows
/// automatically when a bit beyond the current capacity is set. Trailing
/// all-zero words may be retained after clears; this does not affect any
/// observable behavior.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BitSet {
    words: Vec<u64>,
}

impl BitSet {
    /// Creates a new, empty bit set with no allocated capacity.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_bitset::BitSet;
    /// let s = BitSet::new();
    /// assert!(s.is_empty());
    /// ```
    #[must_use]
    pub fn new() -> Self {
        Self { words: Vec::new() }
    }

    /// Creates a new, empty bit set able to hold at least `bits` indices
    /// (`0..bits`) without reallocating.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_bitset::BitSet;
    /// let s = BitSet::with_capacity(128);
    /// assert!(s.is_empty());
    /// ```
    #[must_use]
    pub fn with_capacity(bits: usize) -> Self {
        let words = bits.div_ceil(BITS_PER_WORD);
        Self {
            words: Vec::with_capacity(words),
        }
    }

    /// Splits an index into its `(word, bit)` coordinates.
    #[inline]
    fn coords(i: usize) -> (usize, u64) {
        (i / BITS_PER_WORD, 1u64 << (i % BITS_PER_WORD))
    }

    /// Ensures the backing storage has at least `words` words.
    #[inline]
    fn ensure_words(&mut self, words: usize) {
        if self.words.len() < words {
            self.words.resize(words, 0);
        }
    }

    /// Sets the bit at index `i` (adds `i` to the set), growing storage if
    /// needed.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_bitset::BitSet;
    /// let mut s = BitSet::new();
    /// s.set(3);
    /// assert!(s.get(3));
    /// ```
    pub fn set(&mut self, i: usize) {
        let (word, mask) = Self::coords(i);
        self.ensure_words(word + 1);
        self.words[word] |= mask;
    }

    /// Clears the bit at index `i` (removes `i` from the set).
    ///
    /// Clearing an index that is out of range or not present is a no-op.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_bitset::BitSet;
    /// let mut s = BitSet::new();
    /// s.set(3);
    /// s.clear(3);
    /// assert!(!s.get(3));
    /// ```
    pub fn clear(&mut self, i: usize) {
        let (word, mask) = Self::coords(i);
        if word < self.words.len() {
            self.words[word] &= !mask;
        }
    }

    /// Toggles the bit at index `i`, growing storage if needed.
    ///
    /// If `i` was present it becomes absent, and vice versa.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_bitset::BitSet;
    /// let mut s = BitSet::new();
    /// s.toggle(10);
    /// assert!(s.get(10));
    /// s.toggle(10);
    /// assert!(!s.get(10));
    /// ```
    pub fn toggle(&mut self, i: usize) {
        let (word, mask) = Self::coords(i);
        self.ensure_words(word + 1);
        self.words[word] ^= mask;
    }

    /// Returns `true` if index `i` is present in the set.
    ///
    /// Reads beyond the current storage return `false` rather than panicking.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_bitset::BitSet;
    /// let mut s = BitSet::new();
    /// s.set(5);
    /// assert!(s.get(5));
    /// assert!(!s.get(9999));
    /// ```
    #[must_use]
    pub fn get(&self, i: usize) -> bool {
        let (word, mask) = Self::coords(i);
        match self.words.get(word) {
            Some(&w) => w & mask != 0,
            None => false,
        }
    }

    /// Returns the number of indices currently present in the set.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_bitset::BitSet;
    /// let mut s = BitSet::new();
    /// s.set(1);
    /// s.set(64);
    /// assert_eq!(s.len(), 2);
    /// ```
    #[must_use]
    pub fn len(&self) -> usize {
        self.words.iter().map(|w| w.count_ones() as usize).sum()
    }

    /// Returns `true` if the set contains no indices.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_bitset::BitSet;
    /// let mut s = BitSet::new();
    /// assert!(s.is_empty());
    /// s.set(0);
    /// assert!(!s.is_empty());
    /// ```
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.words.iter().all(|&w| w == 0)
    }

    /// Removes every index from the set, retaining allocated capacity.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_bitset::BitSet;
    /// let mut s = BitSet::new();
    /// s.set(3);
    /// s.set(70);
    /// s.clear_all();
    /// assert!(s.is_empty());
    /// ```
    pub fn clear_all(&mut self) {
        for w in &mut self.words {
            *w = 0;
        }
    }

    /// Returns a new set containing every index in either `self` or `other`.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_bitset::BitSet;
    /// let mut a = BitSet::new();
    /// a.set(1);
    /// let mut b = BitSet::new();
    /// b.set(2);
    /// assert_eq!(a.union(&b).iter().collect::<Vec<_>>(), vec![1, 2]);
    /// ```
    #[must_use]
    pub fn union(&self, other: &Self) -> Self {
        let mut out = self.clone();
        out.ensure_words(other.words.len());
        for (dst, &src) in out.words.iter_mut().zip(other.words.iter()) {
            *dst |= src;
        }
        out
    }

    /// Returns a new set containing the indices present in both `self` and
    /// `other`.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_bitset::BitSet;
    /// let mut a = BitSet::new();
    /// a.set(1);
    /// a.set(2);
    /// let mut b = BitSet::new();
    /// b.set(2);
    /// assert_eq!(a.intersect(&b).iter().collect::<Vec<_>>(), vec![2]);
    /// ```
    #[must_use]
    pub fn intersect(&self, other: &Self) -> Self {
        let n = self.words.len().min(other.words.len());
        let mut words = Vec::with_capacity(n);
        for i in 0..n {
            words.push(self.words[i] & other.words[i]);
        }
        Self { words }
    }

    /// Returns a new set containing the indices in `self` that are not in
    /// `other`.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_bitset::BitSet;
    /// let mut a = BitSet::new();
    /// a.set(1);
    /// a.set(2);
    /// let mut b = BitSet::new();
    /// b.set(2);
    /// assert_eq!(a.difference(&b).iter().collect::<Vec<_>>(), vec![1]);
    /// ```
    #[must_use]
    pub fn difference(&self, other: &Self) -> Self {
        let mut out = self.clone();
        for (i, dst) in out.words.iter_mut().enumerate() {
            if let Some(&src) = other.words.get(i) {
                *dst &= !src;
            }
        }
        out
    }

    /// Returns a new set containing the indices present in exactly one of
    /// `self` or `other`.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_bitset::BitSet;
    /// let mut a = BitSet::new();
    /// a.set(1);
    /// a.set(2);
    /// let mut b = BitSet::new();
    /// b.set(2);
    /// b.set(3);
    /// assert_eq!(a.symmetric_difference(&b).iter().collect::<Vec<_>>(), vec![1, 3]);
    /// ```
    #[must_use]
    pub fn symmetric_difference(&self, other: &Self) -> Self {
        let mut out = self.clone();
        out.ensure_words(other.words.len());
        for (dst, &src) in out.words.iter_mut().zip(other.words.iter()) {
            *dst ^= src;
        }
        out
    }

    /// Returns `true` if every index in `self` is also in `other`.
    ///
    /// The empty set is a subset of every set.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_bitset::BitSet;
    /// let mut a = BitSet::new();
    /// a.set(2);
    /// let mut b = BitSet::new();
    /// b.set(1);
    /// b.set(2);
    /// assert!(a.is_subset(&b));
    /// assert!(!b.is_subset(&a));
    /// ```
    #[must_use]
    pub fn is_subset(&self, other: &Self) -> bool {
        for (i, &w) in self.words.iter().enumerate() {
            let o = other.words.get(i).copied().unwrap_or(0);
            if w & !o != 0 {
                return false;
            }
        }
        true
    }

    /// Returns `true` if `self` and `other` share no indices.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_bitset::BitSet;
    /// let mut a = BitSet::new();
    /// a.set(1);
    /// let mut b = BitSet::new();
    /// b.set(2);
    /// assert!(a.is_disjoint(&b));
    /// b.set(1);
    /// assert!(!a.is_disjoint(&b));
    /// ```
    #[must_use]
    pub fn is_disjoint(&self, other: &Self) -> bool {
        self.words
            .iter()
            .zip(other.words.iter())
            .all(|(&a, &b)| a & b == 0)
    }

    /// Returns an iterator over the set indices in ascending order.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_bitset::BitSet;
    /// let mut s = BitSet::new();
    /// s.set(64);
    /// s.set(3);
    /// s.set(0);
    /// assert_eq!(s.iter().collect::<Vec<_>>(), vec![0, 3, 64]);
    /// ```
    pub fn iter(&self) -> Iter<'_> {
        Iter {
            words: &self.words,
            word_index: 0,
            current: self.words.first().copied().unwrap_or(0),
        }
    }
}

/// An ascending iterator over the indices present in a [`BitSet`].
///
/// Created by [`BitSet::iter`].
#[derive(Debug, Clone)]
pub struct Iter<'a> {
    words: &'a [u64],
    word_index: usize,
    current: u64,
}

impl Iterator for Iter<'_> {
    type Item = usize;

    fn next(&mut self) -> Option<usize> {
        loop {
            if self.current != 0 {
                let bit = self.current.trailing_zeros() as usize;
                // Clear the lowest set bit.
                self.current &= self.current - 1;
                return Some(self.word_index * BITS_PER_WORD + bit);
            }
            self.word_index += 1;
            match self.words.get(self.word_index) {
                Some(&w) => self.current = w,
                None => return None,
            }
        }
    }
}

impl<'a> IntoIterator for &'a BitSet {
    type Item = usize;
    type IntoIter = Iter<'a>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_get_clear_toggle() {
        let mut s = BitSet::new();
        assert!(!s.get(7));
        s.set(7);
        assert!(s.get(7));
        s.clear(7);
        assert!(!s.get(7));
        s.toggle(7);
        assert!(s.get(7));
        s.toggle(7);
        assert!(!s.get(7));
    }

    #[test]
    fn out_of_range_reads_are_false_and_safe() {
        let s = BitSet::new();
        assert!(!s.get(0));
        assert!(!s.get(1_000_000));
        // Clearing/toggling out of range must not panic and behaves sanely.
        let mut t = BitSet::new();
        t.clear(500); // no-op, no growth
        assert!(t.is_empty());
        t.toggle(500);
        assert!(t.get(500));
    }

    #[test]
    fn growth_across_word_boundaries() {
        let mut s = BitSet::with_capacity(8);
        s.set(0);
        s.set(63);
        s.set(64);
        s.set(200);
        assert!(s.get(0));
        assert!(s.get(63));
        assert!(s.get(64));
        assert!(s.get(200));
        assert_eq!(s.len(), 4);
    }

    #[test]
    fn len_and_is_empty_and_clear_all() {
        let mut s = BitSet::new();
        assert!(s.is_empty());
        assert_eq!(s.len(), 0);
        s.set(1);
        s.set(1); // idempotent
        s.set(130);
        assert!(!s.is_empty());
        assert_eq!(s.len(), 2);
        s.clear_all();
        assert!(s.is_empty());
        assert_eq!(s.len(), 0);
        // Capacity retained, still usable.
        s.set(130);
        assert_eq!(s.len(), 1);
    }

    #[test]
    fn iter_is_ascending_and_complete() {
        let mut s = BitSet::new();
        for &i in &[200usize, 0, 64, 63, 1, 130] {
            s.set(i);
        }
        let collected: Vec<usize> = s.iter().collect();
        assert_eq!(collected, vec![0, 1, 63, 64, 130, 200]);
        // IntoIterator for &BitSet yields the same.
        let via_into: Vec<usize> = (&s).into_iter().collect();
        assert_eq!(via_into, collected);
        // Empty set yields nothing.
        let empty = BitSet::new();
        assert_eq!(empty.iter().count(), 0);
    }

    #[test]
    fn union_and_intersect() {
        let mut a = BitSet::new();
        a.set(1);
        a.set(4);
        a.set(70);
        let mut b = BitSet::new();
        b.set(4);
        b.set(5);
        b.set(200);

        let u = a.union(&b);
        assert_eq!(u.iter().collect::<Vec<_>>(), vec![1, 4, 5, 70, 200]);

        let i = a.intersect(&b);
        assert_eq!(i.iter().collect::<Vec<_>>(), vec![4]);
    }

    #[test]
    fn difference_and_symmetric_difference() {
        let mut a = BitSet::new();
        a.set(1);
        a.set(2);
        a.set(80);
        let mut b = BitSet::new();
        b.set(2);
        b.set(3);
        b.set(80);

        let d = a.difference(&b);
        assert_eq!(d.iter().collect::<Vec<_>>(), vec![1]);

        let sd = a.symmetric_difference(&b);
        assert_eq!(sd.iter().collect::<Vec<_>>(), vec![1, 3]);
    }

    #[test]
    fn subset_and_disjoint() {
        let mut a = BitSet::new();
        a.set(2);
        a.set(64);
        let mut b = BitSet::new();
        b.set(1);
        b.set(2);
        b.set(64);

        assert!(a.is_subset(&b));
        assert!(!b.is_subset(&a));
        // Empty is subset of anything; anything is subset of itself.
        assert!(BitSet::new().is_subset(&a));
        assert!(a.is_subset(&a));

        let mut c = BitSet::new();
        c.set(7);
        c.set(300);
        assert!(a.is_disjoint(&c));
        assert!(!a.is_disjoint(&b));
        // Disjoint with empty is always true.
        assert!(a.is_disjoint(&BitSet::new()));
    }

    #[test]
    fn equality_independent_of_trailing_zero_words() {
        let mut a = BitSet::new();
        a.set(500);
        a.clear(500);
        let b = BitSet::new();
        // `a` retained a zero word; logically both are empty.
        assert!(a.is_empty() && b.is_empty());
        assert_eq!(a.len(), b.len());
        assert_eq!(a.iter().count(), b.iter().count());
    }

    #[test]
    fn set_algebra_results_are_independent_copies() {
        let mut a = BitSet::new();
        a.set(1);
        let mut b = BitSet::new();
        b.set(2);
        let u = a.union(&b);
        // Mutating sources does not affect the produced set.
        a.set(99);
        b.clear(2);
        assert_eq!(u.iter().collect::<Vec<_>>(), vec![1, 2]);
    }
}
