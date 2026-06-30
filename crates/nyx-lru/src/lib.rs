//! A deterministic, generic least-recently-used (LRU) cache built on pure `std`.
//!
//! [`Lru`] stores up to a fixed `capacity` of key/value pairs. Reads and writes
//! mark entries as most-recently-used; when the cache is full a new insertion
//! evicts the least-recently-used entry. All ordering is fully deterministic and
//! driven only by the sequence of operations — there is no wall-clock or random
//! state involved, so behavior is reproducible across runs.
//!
//! Internally the cache keeps an intrusive doubly-linked list over a `Vec`-backed
//! slab of slots, addressed by index, together with a `HashMap` from key to slot.
//! This gives O(1) `get`/`put` without any `unsafe` code.
//!
//! # Example
//!
//! ```
//! use nyx_lru::Lru;
//!
//! let mut cache: Lru<&str, u32> = Lru::new(2);
//! assert_eq!(cache.put("a", 1), None);
//! assert_eq!(cache.put("b", 2), None);
//!
//! // Touch "a" so it becomes most-recently-used.
//! assert_eq!(cache.get(&"a"), Some(&1));
//!
//! // Inserting "c" evicts the least-recently-used entry, which is now "b",
//! // and `put` returns the evicted value.
//! assert_eq!(cache.put("c", 3), Some(2));
//! assert_eq!(cache.contains(&"b"), false);
//! assert_eq!(cache.get(&"a"), Some(&1));
//! assert_eq!(cache.get(&"c"), Some(&3));
//! assert_eq!(cache.len(), 2);
//! ```

#![forbid(unsafe_code)]

use std::borrow::Borrow;
use std::collections::HashMap;
use std::hash::Hash;

/// Sentinel index meaning "no slot" (used for list head/tail terminators).
const NIL: usize = usize::MAX;

/// A single slot in the slab. When occupied it stores a key/value pair and the
/// neighboring slot indices in the recency-ordered doubly-linked list.
#[derive(Debug, Clone)]
struct Node<K, V> {
    key: K,
    value: V,
    /// Index of the more-recently-used neighbor, or [`NIL`] if this is the head.
    prev: usize,
    /// Index of the less-recently-used neighbor, or [`NIL`] if this is the tail.
    next: usize,
}

/// A fixed-capacity least-recently-used cache mapping keys of type `K` to values
/// of type `V`.
///
/// The most-recently-used entry sits at the head of the internal list and the
/// least-recently-used entry at the tail. [`Lru::get`] and [`Lru::put`] promote
/// the touched entry to the head; [`Lru::peek`] does not change ordering.
///
/// # Example
///
/// ```
/// use nyx_lru::Lru;
///
/// let mut cache = Lru::new(1);
/// cache.put(10u8, "ten");
/// assert_eq!(cache.put(20u8, "twenty"), Some("ten")); // capacity 1 -> "ten" evicted
/// assert_eq!(cache.peek(&10u8), None);
/// assert_eq!(cache.peek(&20u8), Some(&"twenty"));
/// ```
#[derive(Debug, Clone)]
pub struct Lru<K, V>
where
    K: Eq + Hash + Clone,
{
    /// Slab of node slots, indexed by slot id. A slot is `Some` when occupied
    /// and `None` when free (freed slot ids are tracked in `free`).
    nodes: Vec<Option<Node<K, V>>>,
    /// Map from key to its slot index in `nodes`.
    index: HashMap<K, usize>,
    /// Stack of reusable slot indices freed by eviction/removal.
    free: Vec<usize>,
    /// Slot index of the most-recently-used entry, or [`NIL`] when empty.
    head: usize,
    /// Slot index of the least-recently-used entry, or [`NIL`] when empty.
    tail: usize,
    /// Maximum number of entries this cache will hold (always >= 1).
    capacity: usize,
}

impl<K, V> Lru<K, V>
where
    K: Eq + Hash + Clone,
{
    /// Creates a new cache holding at most `capacity` entries.
    ///
    /// A `capacity` of `0` is clamped up to `1`, so the returned cache always
    /// holds at least one entry.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_lru::Lru;
    ///
    /// let cache: Lru<u32, u32> = Lru::new(0); // clamped to 1
    /// assert_eq!(cache.capacity(), 1);
    /// ```
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        let capacity = capacity.max(1);
        Lru {
            nodes: Vec::new(),
            index: HashMap::new(),
            free: Vec::new(),
            head: NIL,
            tail: NIL,
            capacity,
        }
    }

    /// Returns the maximum number of entries the cache can hold.
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Returns the number of entries currently stored.
    #[must_use]
    pub fn len(&self) -> usize {
        self.index.len()
    }

    /// Returns `true` if the cache holds no entries.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.index.is_empty()
    }

    /// Returns `true` if a value is stored for `key`, without affecting recency.
    pub fn contains<Q>(&self, key: &Q) -> bool
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        self.index.contains_key(key)
    }

    /// Returns a reference to the value for `key` without changing recency order.
    ///
    /// Unlike [`Lru::get`], this does not promote the entry to most-recently-used.
    pub fn peek<Q>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        let &slot = self.index.get(key)?;
        self.nodes[slot].as_ref().map(|n| &n.value)
    }

    /// Returns a reference to the value for `key`, marking it most-recently-used.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_lru::Lru;
    ///
    /// let mut cache = Lru::new(2);
    /// cache.put("x", 1);
    /// assert_eq!(cache.get(&"x"), Some(&1));
    /// assert_eq!(cache.get(&"missing"), None);
    /// ```
    pub fn get<Q>(&mut self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        let slot = *self.index.get(key)?;
        self.move_to_head(slot);
        self.nodes[slot].as_ref().map(|n| &n.value)
    }

    /// Inserts `value` for `key`, marking it most-recently-used.
    ///
    /// If `key` was already present, its value is replaced and the previous value
    /// is returned. Otherwise, if the cache is at capacity, the least-recently-used
    /// entry is evicted and its value is returned. When no displacement occurs the
    /// method returns `None`.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_lru::Lru;
    ///
    /// let mut cache = Lru::new(1);
    /// assert_eq!(cache.put("k", 1), None);
    /// assert_eq!(cache.put("k", 2), Some(1)); // replaced existing value
    /// assert_eq!(cache.put("other", 3), Some(2)); // evicted LRU "k"
    /// ```
    pub fn put(&mut self, key: K, value: V) -> Option<V> {
        // Update in place if the key already exists.
        if let Some(&slot) = self.index.get(&key) {
            // `slot` is guaranteed occupied because it came from `index`.
            if let Some(node) = self.nodes[slot].as_mut() {
                let old = std::mem::replace(&mut node.value, value);
                self.move_to_head(slot);
                return Some(old);
            }
        }

        // Evict the LRU entry first if we are full.
        let mut evicted = None;
        if self.index.len() >= self.capacity {
            evicted = self.pop_lru().map(|(_, v)| v);
        }

        let slot = self.allocate(key.clone(), value);
        self.index.insert(key, slot);
        self.push_head(slot);
        evicted
    }

    /// Removes and returns the least-recently-used entry, or `None` if empty.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_lru::Lru;
    ///
    /// let mut cache = Lru::new(2);
    /// cache.put(1, "a");
    /// cache.put(2, "b"); // 2 is most-recently-used, 1 is least
    /// assert_eq!(cache.pop_lru(), Some((1, "a")));
    /// assert_eq!(cache.pop_lru(), Some((2, "b")));
    /// assert_eq!(cache.pop_lru(), None);
    /// ```
    pub fn pop_lru(&mut self) -> Option<(K, V)> {
        if self.tail == NIL {
            return None;
        }
        let slot = self.tail;
        self.unlink(slot);
        let node = self.take(slot)?;
        self.index.remove(&node.key);
        Some((node.key, node.value))
    }

    /// Removes all entries, leaving capacity unchanged.
    pub fn clear(&mut self) {
        self.nodes.clear();
        self.index.clear();
        self.free.clear();
        self.head = NIL;
        self.tail = NIL;
    }

    // --- internal slab / list helpers ---

    /// Returns the `prev` link of an occupied `slot`, or [`NIL`] otherwise.
    fn prev_of(&self, slot: usize) -> usize {
        self.nodes[slot].as_ref().map_or(NIL, |n| n.prev)
    }

    /// Returns the `next` link of an occupied `slot`, or [`NIL`] otherwise.
    fn next_of(&self, slot: usize) -> usize {
        self.nodes[slot].as_ref().map_or(NIL, |n| n.next)
    }

    /// Sets the `prev` link of `slot` if it is occupied.
    fn set_prev(&mut self, slot: usize, value: usize) {
        if let Some(node) = self.nodes[slot].as_mut() {
            node.prev = value;
        }
    }

    /// Sets the `next` link of `slot` if it is occupied.
    fn set_next(&mut self, slot: usize, value: usize) {
        if let Some(node) = self.nodes[slot].as_mut() {
            node.next = value;
        }
    }

    /// Reserves a slot for a new node and returns its index, reusing freed slots
    /// when available. The node's links are left as [`NIL`]; callers must link it.
    fn allocate(&mut self, key: K, value: V) -> usize {
        let node = Node {
            key,
            value,
            prev: NIL,
            next: NIL,
        };
        if let Some(slot) = self.free.pop() {
            self.nodes[slot] = Some(node);
            slot
        } else {
            self.nodes.push(Some(node));
            self.nodes.len() - 1
        }
    }

    /// Moves the node out of `slot`, returning the slot to the free list for
    /// later reuse. The slot must already be unlinked. Returns `None` if the slot
    /// was already empty (which should not happen for callers honoring invariants).
    fn take(&mut self, slot: usize) -> Option<Node<K, V>> {
        let node = self.nodes[slot].take();
        if node.is_some() {
            self.free.push(slot);
        }
        node
    }

    /// Inserts an already-allocated, unlinked `slot` at the head of the list.
    fn push_head(&mut self, slot: usize) {
        self.set_prev(slot, NIL);
        self.set_next(slot, self.head);
        if self.head != NIL {
            self.set_prev(self.head, slot);
        }
        self.head = slot;
        if self.tail == NIL {
            self.tail = slot;
        }
    }

    /// Detaches `slot` from the list, fixing up its neighbors and head/tail.
    fn unlink(&mut self, slot: usize) {
        let prev = self.prev_of(slot);
        let next = self.next_of(slot);
        if prev != NIL {
            self.set_next(prev, next);
        } else {
            self.head = next;
        }
        if next != NIL {
            self.set_prev(next, prev);
        } else {
            self.tail = prev;
        }
        self.set_prev(slot, NIL);
        self.set_next(slot, NIL);
    }

    /// Promotes `slot` to the head of the list (most-recently-used).
    fn move_to_head(&mut self, slot: usize) {
        if self.head == slot {
            return;
        }
        self.unlink(slot);
        self.push_head(slot);
    }
}

impl<K, V> Default for Lru<K, V>
where
    K: Eq + Hash + Clone,
{
    /// Creates a cache with capacity `1`.
    fn default() -> Self {
        Lru::new(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_clamps_zero_capacity_to_one() {
        let cache: Lru<u32, u32> = Lru::new(0);
        assert_eq!(cache.capacity(), 1);
        assert!(cache.is_empty());
        assert_eq!(cache.len(), 0);
    }

    #[test]
    fn put_and_get_basic() {
        let mut cache = Lru::new(3);
        assert_eq!(cache.put("a", 1), None);
        assert_eq!(cache.put("b", 2), None);
        assert_eq!(cache.get(&"a"), Some(&1));
        assert_eq!(cache.get(&"b"), Some(&2));
        assert_eq!(cache.get(&"missing"), None);
        assert_eq!(cache.len(), 2);
        assert!(!cache.is_empty());
    }

    #[test]
    fn put_replaces_existing_and_returns_old_value() {
        let mut cache = Lru::new(2);
        assert_eq!(cache.put("k", 10), None);
        assert_eq!(cache.put("k", 20), Some(10));
        assert_eq!(cache.len(), 1);
        assert_eq!(cache.peek(&"k"), Some(&20));
    }

    #[test]
    fn eviction_order_is_least_recently_used() {
        let mut cache = Lru::new(2);
        cache.put("a", 1);
        cache.put("b", 2);
        // Access "a" -> "b" becomes LRU.
        assert_eq!(cache.get(&"a"), Some(&1));
        // Inserting "c" evicts "b".
        assert_eq!(cache.put("c", 3), Some(2));
        assert!(!cache.contains(&"b"));
        assert!(cache.contains(&"a"));
        assert!(cache.contains(&"c"));
        assert_eq!(cache.len(), 2);
    }

    #[test]
    fn peek_does_not_change_recency() {
        let mut cache = Lru::new(2);
        cache.put("a", 1);
        cache.put("b", 2);
        // Peeking "a" must NOT promote it; "a" stays LRU.
        assert_eq!(cache.peek(&"a"), Some(&1));
        assert_eq!(cache.put("c", 3), Some(1)); // evicts "a"
        assert!(!cache.contains(&"a"));
        assert!(cache.contains(&"b"));
        assert!(cache.contains(&"c"));
    }

    #[test]
    fn pop_lru_returns_entries_in_order() {
        let mut cache = Lru::new(3);
        cache.put(1, "a");
        cache.put(2, "b");
        cache.put(3, "c");
        // 1 is least-recently-used, 3 is most.
        assert_eq!(cache.pop_lru(), Some((1, "a")));
        assert_eq!(cache.pop_lru(), Some((2, "b")));
        assert_eq!(cache.pop_lru(), Some((3, "c")));
        assert_eq!(cache.pop_lru(), None);
        assert!(cache.is_empty());
    }

    #[test]
    fn capacity_one_evicts_each_insert() {
        let mut cache = Lru::new(1);
        assert_eq!(cache.put("a", 1), None);
        assert_eq!(cache.put("b", 2), Some(1));
        assert_eq!(cache.put("c", 3), Some(2));
        assert_eq!(cache.len(), 1);
        assert_eq!(cache.peek(&"c"), Some(&3));
        assert!(!cache.contains(&"a"));
        assert!(!cache.contains(&"b"));
    }

    #[test]
    fn clear_empties_but_keeps_capacity() {
        let mut cache = Lru::new(4);
        cache.put("a", 1);
        cache.put("b", 2);
        assert_eq!(cache.len(), 2);
        cache.clear();
        assert!(cache.is_empty());
        assert_eq!(cache.len(), 0);
        assert_eq!(cache.capacity(), 4);
        // Still usable after clear.
        assert_eq!(cache.put("x", 9), None);
        assert_eq!(cache.get(&"x"), Some(&9));
    }

    #[test]
    fn slot_reuse_after_eviction_keeps_links_consistent() {
        // Exercise the free-list reuse path heavily and verify ordering holds.
        let mut cache = Lru::new(2);
        for i in 0..50 {
            cache.put(i, i * 10);
            assert!(cache.len() <= 2);
        }
        // Last two inserted keys remain: 48 (LRU) and 49 (MRU).
        assert_eq!(cache.peek(&48), Some(&480));
        assert_eq!(cache.peek(&49), Some(&490));
        assert_eq!(cache.pop_lru(), Some((48, 480)));
        assert_eq!(cache.pop_lru(), Some((49, 490)));
        assert!(cache.is_empty());
    }

    #[test]
    fn get_promotes_then_reinsert_updates_order() {
        let mut cache = Lru::new(3);
        cache.put(1, 1);
        cache.put(2, 2);
        cache.put(3, 3);
        // Order LRU->MRU: 1,2,3
        assert_eq!(cache.get(&1), Some(&1)); // now 2,3,1
        assert_eq!(cache.put(4, 4), Some(2)); // evicts 2 -> 3,1,4
        assert!(!cache.contains(&2));
        assert_eq!(cache.put(5, 5), Some(3)); // evicts 3 -> 1,4,5
        assert!(!cache.contains(&3));
        assert!(cache.contains(&1));
        assert!(cache.contains(&4));
        assert!(cache.contains(&5));
    }

    #[test]
    fn default_has_capacity_one() {
        let cache: Lru<u8, u8> = Lru::default();
        assert_eq!(cache.capacity(), 1);
        assert!(cache.is_empty());
    }
}
