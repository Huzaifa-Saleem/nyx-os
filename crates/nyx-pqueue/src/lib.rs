//! A deterministic explicit-priority queue backed by a binary heap.
//!
//! [`PQueue<T>`] orders items by an explicit integer priority supplied at
//! `push` time rather than by any ordering on `T` itself, so `T` need not be
//! [`Ord`]. The queue can be configured as a **max-queue** (highest priority
//! popped first) or a **min-queue** (lowest priority popped first). Items that
//! share the same priority are returned in first-in-first-out order, because an
//! internal monotonically increasing sequence counter is used as a tiebreaker.
//!
//! The structure is fully deterministic: it never reads the wall clock and
//! never uses randomness. All ordering inputs (the priority and the implicit
//! insertion order) are explicit, so a given sequence of operations always
//! yields the same result.
//!
//! # Example
//!
//! ```
//! use nyx_pqueue::PQueue;
//!
//! let mut q = PQueue::new_max();
//! q.push("low", 1);
//! q.push("high", 10);
//! q.push("mid", 5);
//!
//! assert_eq!(q.pop(), Some("high"));
//! assert_eq!(q.pop(), Some("mid"));
//! assert_eq!(q.pop(), Some("low"));
//! assert_eq!(q.pop(), None);
//! ```

#![forbid(unsafe_code)]

use std::cmp::Ordering;

/// The direction in which priorities are ordered for popping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// The item with the **highest** priority is popped first.
    Max,
    /// The item with the **lowest** priority is popped first.
    Min,
}

/// An internal heap entry pairing a stored item with its ordering keys.
///
/// `priority` is the caller-supplied priority and `seq` is the insertion
/// sequence number used to break ties in FIFO order.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry<T> {
    priority: i64,
    seq: u64,
    item: T,
}

/// A deterministic priority queue generic over the stored item type `T`.
///
/// Items are pushed with an explicit `i64` priority. Depending on the
/// configured [`Order`], either the highest- or lowest-priority item is popped
/// first; ties are resolved in FIFO insertion order.
///
/// `T` does **not** need to implement [`Ord`]; all ordering is derived from the
/// explicit priority and the internal sequence counter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PQueue<T> {
    /// The heap storage. The root (index 0) is always the next item to pop.
    heap: Vec<Entry<T>>,
    /// Whether this queue pops the max or min priority first.
    order: Order,
    /// Monotonic counter assigning each pushed item a unique sequence number.
    next_seq: u64,
}

impl<T> PQueue<T> {
    /// Creates an empty queue with the given [`Order`].
    ///
    /// Prefer the [`new_max`](Self::new_max) and [`new_min`](Self::new_min)
    /// constructors for the common cases.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_pqueue::{Order, PQueue};
    ///
    /// let q: PQueue<u32> = PQueue::with_order(Order::Min);
    /// assert!(q.is_empty());
    /// ```
    pub fn with_order(order: Order) -> Self {
        PQueue {
            heap: Vec::new(),
            order,
            next_seq: 0,
        }
    }

    /// Creates an empty max-queue: the highest priority is popped first.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_pqueue::PQueue;
    ///
    /// let mut q = PQueue::new_max();
    /// q.push('a', 1);
    /// q.push('b', 2);
    /// assert_eq!(q.pop(), Some('b'));
    /// ```
    pub fn new_max() -> Self {
        Self::with_order(Order::Max)
    }

    /// Creates an empty min-queue: the lowest priority is popped first.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_pqueue::PQueue;
    ///
    /// let mut q = PQueue::new_min();
    /// q.push('a', 1);
    /// q.push('b', 2);
    /// assert_eq!(q.pop(), Some('a'));
    /// ```
    pub fn new_min() -> Self {
        Self::with_order(Order::Min)
    }

    /// Returns the configured ordering direction of this queue.
    pub fn order(&self) -> Order {
        self.order
    }

    /// Returns the number of items currently in the queue.
    pub fn len(&self) -> usize {
        self.heap.len()
    }

    /// Returns `true` if the queue contains no items.
    pub fn is_empty(&self) -> bool {
        self.heap.is_empty()
    }

    /// Removes all items from the queue.
    ///
    /// The configured ordering is preserved. The internal sequence counter is
    /// **not** reset, so determinism is maintained across a clear (later pushes
    /// keep receiving strictly increasing sequence numbers).
    pub fn clear(&mut self) {
        self.heap.clear();
    }

    /// Returns a reference to the next item to be popped without removing it,
    /// or `None` if the queue is empty.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_pqueue::PQueue;
    ///
    /// let mut q = PQueue::new_max();
    /// q.push("x", 7);
    /// assert_eq!(q.peek(), Some(&"x"));
    /// assert_eq!(q.len(), 1); // peek does not remove
    /// ```
    pub fn peek(&self) -> Option<&T> {
        self.heap.first().map(|e| &e.item)
    }

    /// Returns the priority of the next item to be popped without removing it,
    /// or `None` if the queue is empty.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_pqueue::PQueue;
    ///
    /// let mut q = PQueue::new_min();
    /// q.push("x", 7);
    /// q.push("y", 3);
    /// assert_eq!(q.peek_priority(), Some(3));
    /// ```
    pub fn peek_priority(&self) -> Option<i64> {
        self.heap.first().map(|e| e.priority)
    }

    /// Pushes `item` into the queue with the given explicit `priority`.
    ///
    /// Among items with equal priority, this item will be popped after all
    /// items already present that share its priority (FIFO tiebreak).
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_pqueue::PQueue;
    ///
    /// let mut q = PQueue::new_max();
    /// q.push("first", 5);
    /// q.push("second", 5);
    /// // Same priority -> FIFO order.
    /// assert_eq!(q.pop(), Some("first"));
    /// assert_eq!(q.pop(), Some("second"));
    /// ```
    pub fn push(&mut self, item: T, priority: i64) {
        let seq = self.next_seq;
        // Saturating ensures no panic even in the (practically impossible)
        // event of overflow after 2^64 pushes; determinism is preserved up to
        // that bound.
        self.next_seq = self.next_seq.saturating_add(1);

        let entry = Entry {
            priority,
            seq,
            item,
        };
        self.heap.push(entry);
        self.sift_up(self.heap.len() - 1);
    }

    /// Removes and returns the next item (highest or lowest priority depending
    /// on the configured [`Order`]), or `None` if the queue is empty.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_pqueue::PQueue;
    ///
    /// let mut q = PQueue::new_min();
    /// q.push(10, 2);
    /// q.push(20, 1);
    /// assert_eq!(q.pop(), Some(20));
    /// assert_eq!(q.pop(), Some(10));
    /// assert_eq!(q.pop(), None);
    /// ```
    pub fn pop(&mut self) -> Option<T> {
        let n = self.heap.len();
        if n == 0 {
            return None;
        }
        // Move the last element to the root, then restore the heap.
        self.heap.swap(0, n - 1);
        let entry = self.heap.pop();
        if !self.heap.is_empty() {
            self.sift_down(0);
        }
        entry.map(|e| e.item)
    }

    /// Pushes `item` with `priority`, then immediately pops and returns the
    /// queue's top item. This can be more efficient than separate calls and is
    /// useful for fixed-capacity scheduling loops.
    ///
    /// Note that the returned item may be `item` itself if it sorts to the top.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_pqueue::PQueue;
    ///
    /// let mut q = PQueue::new_max();
    /// q.push("a", 1);
    /// // "b" (priority 9) outranks "a" (priority 1), so it pops immediately.
    /// assert_eq!(q.push_pop("b", 9), "b");
    /// assert_eq!(q.pop(), Some("a"));
    /// ```
    pub fn push_pop(&mut self, item: T, priority: i64) -> T {
        let seq = self.next_seq;
        self.next_seq = self.next_seq.saturating_add(1);
        let entry = Entry {
            priority,
            seq,
            item,
        };

        // If the queue is empty or the new entry would be the top anyway,
        // just return it without touching the heap.
        match self.heap.first() {
            Some(top) if self.is_higher(top, &entry) => {
                // The existing top outranks the new entry: swap them in.
                let old_top = std::mem::replace(&mut self.heap[0], entry);
                self.sift_down(0);
                old_top.item
            }
            _ => entry.item,
        }
    }

    /// Returns `true` if entry `a` should be popped before entry `b`.
    ///
    /// For a max-queue, higher priority wins; for a min-queue, lower priority
    /// wins. Ties are broken by the smaller sequence number (FIFO).
    fn is_higher(&self, a: &Entry<T>, b: &Entry<T>) -> bool {
        match self.compare(a, b) {
            Ordering::Less => true,
            Ordering::Greater => false,
            // Equal priority is impossible here because seq is unique; the
            // sequence comparison resolves it. This arm is unreachable in
            // practice but kept total for safety.
            Ordering::Equal => false,
        }
    }

    /// Orders two entries so that `Ordering::Less` means "pop earlier".
    ///
    /// This converts the configured [`Order`] plus the FIFO tiebreak into a
    /// total order used by the binary-heap operations.
    fn compare(&self, a: &Entry<T>, b: &Entry<T>) -> Ordering {
        let by_priority = match self.order {
            // Max-queue: a higher priority should sort earlier (be "less").
            Order::Max => b.priority.cmp(&a.priority),
            // Min-queue: a lower priority should sort earlier (be "less").
            Order::Min => a.priority.cmp(&b.priority),
        };
        // FIFO tiebreak: the earlier-inserted (smaller seq) sorts earlier.
        by_priority.then_with(|| a.seq.cmp(&b.seq))
    }

    /// Restores the heap property by moving the element at `index` up toward
    /// the root while it should pop before its parent.
    fn sift_up(&mut self, mut index: usize) {
        while index > 0 {
            let parent = (index - 1) / 2;
            if self.compare(&self.heap[index], &self.heap[parent]) == Ordering::Less {
                self.heap.swap(index, parent);
                index = parent;
            } else {
                break;
            }
        }
    }

    /// Restores the heap property by moving the element at `index` down toward
    /// the leaves while a child should pop before it.
    fn sift_down(&mut self, mut index: usize) {
        let n = self.heap.len();
        loop {
            let left = 2 * index + 1;
            let right = 2 * index + 2;
            let mut best = index;

            if left < n && self.compare(&self.heap[left], &self.heap[best]) == Ordering::Less {
                best = left;
            }
            if right < n && self.compare(&self.heap[right], &self.heap[best]) == Ordering::Less {
                best = right;
            }
            if best == index {
                break;
            }
            self.heap.swap(index, best);
            index = best;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_queues_are_empty() {
        let q: PQueue<u32> = PQueue::new_max();
        assert!(q.is_empty());
        assert_eq!(q.len(), 0);
        assert_eq!(q.peek(), None);
        assert_eq!(q.order(), Order::Max);

        let q2: PQueue<u32> = PQueue::new_min();
        assert_eq!(q2.order(), Order::Min);
    }

    #[test]
    fn max_queue_pops_highest_first() {
        let mut q = PQueue::new_max();
        q.push("low", 1);
        q.push("high", 100);
        q.push("mid", 50);

        assert_eq!(q.len(), 3);
        assert_eq!(q.peek(), Some(&"high"));
        assert_eq!(q.pop(), Some("high"));
        assert_eq!(q.pop(), Some("mid"));
        assert_eq!(q.pop(), Some("low"));
        assert_eq!(q.pop(), None);
        assert!(q.is_empty());
    }

    #[test]
    fn min_queue_pops_lowest_first() {
        let mut q = PQueue::new_min();
        q.push("low", 1);
        q.push("high", 100);
        q.push("mid", 50);

        assert_eq!(q.peek(), Some(&"low"));
        assert_eq!(q.pop(), Some("low"));
        assert_eq!(q.pop(), Some("mid"));
        assert_eq!(q.pop(), Some("high"));
        assert_eq!(q.pop(), None);
    }

    #[test]
    fn fifo_tiebreak_for_equal_priorities() {
        let mut q = PQueue::new_max();
        for i in 0..5 {
            q.push(i, 7); // all the same priority
        }
        // Equal priority -> FIFO insertion order, regardless of max/min.
        for i in 0..5 {
            assert_eq!(q.pop(), Some(i));
        }
        assert_eq!(q.pop(), None);

        let mut q = PQueue::new_min();
        for i in 0..5 {
            q.push(i, -3);
        }
        for i in 0..5 {
            assert_eq!(q.pop(), Some(i));
        }
    }

    #[test]
    fn mixed_priorities_and_ties_stay_deterministic() {
        let mut q = PQueue::new_max();
        q.push("a", 5);
        q.push("b", 10);
        q.push("c", 5);
        q.push("d", 10);
        q.push("e", 1);

        // Priority 10 group first (b before d), then priority 5 (a before c),
        // then priority 1 (e).
        assert_eq!(q.pop(), Some("b"));
        assert_eq!(q.pop(), Some("d"));
        assert_eq!(q.pop(), Some("a"));
        assert_eq!(q.pop(), Some("c"));
        assert_eq!(q.pop(), Some("e"));
        assert_eq!(q.pop(), None);
    }

    #[test]
    fn handles_negative_and_extreme_priorities() {
        let mut q = PQueue::new_max();
        q.push("min", i64::MIN);
        q.push("zero", 0);
        q.push("max", i64::MAX);
        q.push("neg", -100);

        assert_eq!(q.pop(), Some("max"));
        assert_eq!(q.pop(), Some("zero"));
        assert_eq!(q.pop(), Some("neg"));
        assert_eq!(q.pop(), Some("min"));
    }

    #[test]
    fn peek_and_peek_priority_do_not_mutate() {
        let mut q = PQueue::new_min();
        q.push("a", 3);
        q.push("b", 1);
        q.push("c", 2);

        assert_eq!(q.peek(), Some(&"b"));
        assert_eq!(q.peek_priority(), Some(1));
        // Peeking twice yields the same result and leaves length unchanged.
        assert_eq!(q.peek(), Some(&"b"));
        assert_eq!(q.len(), 3);

        let empty: PQueue<u8> = PQueue::new_max();
        assert_eq!(empty.peek_priority(), None);
    }

    #[test]
    fn clear_empties_but_preserves_determinism() {
        let mut q = PQueue::new_max();
        q.push("a", 1);
        q.push("b", 2);
        q.clear();
        assert!(q.is_empty());
        assert_eq!(q.len(), 0);
        assert_eq!(q.pop(), None);

        // After clear, FIFO ordering must still hold for new equal-priority items.
        q.push("x", 5);
        q.push("y", 5);
        assert_eq!(q.pop(), Some("x"));
        assert_eq!(q.pop(), Some("y"));
    }

    #[test]
    fn push_pop_behaves_correctly() {
        let mut q = PQueue::new_max();
        // On an empty queue, push_pop returns the item itself.
        assert_eq!(q.push_pop("solo", 5), "solo");
        assert!(q.is_empty());

        q.push("a", 1);
        // New item outranks existing -> returns the new item.
        assert_eq!(q.push_pop("b", 9), "b");
        assert_eq!(q.peek(), Some(&"a"));

        // New item does not outrank existing -> returns existing top.
        q.push("c", 10);
        assert_eq!(q.push_pop("d", 2), "c");
        // "a" (1) and "d" (2) remain; max pops "d" first.
        assert_eq!(q.pop(), Some("d"));
        assert_eq!(q.pop(), Some("a"));
        assert_eq!(q.pop(), None);
    }

    #[test]
    fn min_push_pop_respects_order() {
        let mut q = PQueue::new_min();
        q.push("hi", 100);
        // For a min-queue, a smaller priority outranks -> returned immediately.
        assert_eq!(q.push_pop("lo", 1), "lo");
        assert_eq!(q.peek(), Some(&"hi"));
        // A larger priority does not outrank the current min.
        assert_eq!(q.push_pop("bigger", 200), "hi");
        assert_eq!(q.pop(), Some("bigger"));
        assert!(q.is_empty());
    }

    #[test]
    fn large_workload_matches_reference_sort() {
        // Build a deterministic pseudo-sequence without RNG.
        let mut q = PQueue::new_max();
        let mut expected: Vec<(i64, u64)> = Vec::new();
        for i in 0u64..200 {
            // Deterministic spread of priorities with intentional collisions.
            let p = (i as i64 * 7) % 13;
            q.push(i, p);
            expected.push((p, i));
        }
        // Reference: sort by priority descending, then by insertion seq ascending.
        expected.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));

        let mut popped = Vec::new();
        while let Some(item) = q.pop() {
            popped.push(item);
        }
        let expected_items: Vec<u64> = expected.into_iter().map(|(_, i)| i).collect();
        assert_eq!(popped, expected_items);
    }

    #[test]
    fn derived_traits_work() {
        let mut a = PQueue::new_max();
        a.push(1, 1);
        let b = a.clone();
        assert_eq!(a, b);
        // Order is Copy + comparable.
        assert_ne!(Order::Max, Order::Min);
        // Debug is available.
        let _ = format!("{:?}", a);
    }
}
