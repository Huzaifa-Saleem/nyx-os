//! Clipboard with bounded history for Nyx OS.
//!
//! This crate provides a small, dependency-free clipboard model:
//!
//! - [`ClipItem`] — a clipboard payload: either [`ClipItem::Text`] or an
//!   [`ClipItem::Image`] reference (dimensions plus a byte length, never the
//!   pixels themselves).
//! - [`Clipboard`] — a bounded history ring that stores recently copied items
//!   newest-first. Copying the same text twice in a row is de-duplicated so the
//!   history does not fill with repeats. Items can be [`Clipboard::pin`]ned so
//!   they are never evicted by the capacity bound and survive
//!   [`Clipboard::clear`].
//!
//! Every entry carries a stable [`EntryId`] assigned from an internal monotonic
//! counter, so the model is fully deterministic: it never reads the wall clock,
//! randomness, or any global state.
//!
//! # Example
//!
//! ```
//! use nyx_clipboard::{Clipboard, ClipItem};
//!
//! // A clipboard that keeps at most two unpinned entries.
//! let mut cb = Clipboard::new(2);
//!
//! cb.copy(ClipItem::text("alpha"));
//! cb.copy(ClipItem::text("beta"));
//! assert_eq!(cb.current().map(|e| e.item()), Some(&ClipItem::text("beta")));
//!
//! // Copying identical text consecutively is de-duplicated.
//! cb.copy(ClipItem::text("beta"));
//! assert_eq!(cb.len(), 2);
//!
//! // Pin the oldest entry, then overflow the ring: the pin is never evicted.
//! let oldest = cb.history()[1].id();
//! cb.pin_id(oldest).unwrap();
//! cb.copy(ClipItem::text("gamma"));
//! assert!(cb.history().iter().any(|e| e.id() == oldest));
//! ```

#![forbid(unsafe_code)]

/// A clipboard payload.
///
/// Text is owned. Images are stored *by reference*: only their dimensions and
/// the length of their backing bytes are kept, never the pixel data itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipItem {
    /// A plain UTF-8 text payload.
    Text(String),
    /// A reference to an image payload: its dimensions and the byte length of
    /// its backing buffer.
    Image {
        /// Image width in pixels.
        width: u32,
        /// Image height in pixels.
        height: u32,
        /// Length, in bytes, of the referenced image buffer.
        bytes_len: usize,
    },
}

impl ClipItem {
    /// Construct a [`ClipItem::Text`] from anything string-like.
    ///
    /// ```
    /// use nyx_clipboard::ClipItem;
    /// assert_eq!(ClipItem::text("hi"), ClipItem::Text("hi".to_string()));
    /// ```
    pub fn text(s: impl Into<String>) -> Self {
        ClipItem::Text(s.into())
    }

    /// Construct a [`ClipItem::Image`] reference.
    pub fn image(width: u32, height: u32, bytes_len: usize) -> Self {
        ClipItem::Image {
            width,
            height,
            bytes_len,
        }
    }

    /// Returns `true` if this item is text.
    pub fn is_text(&self) -> bool {
        matches!(self, ClipItem::Text(_))
    }

    /// Returns the text payload, or `None` for image items.
    pub fn as_text(&self) -> Option<&str> {
        match self {
            ClipItem::Text(s) => Some(s.as_str()),
            ClipItem::Image { .. } => None,
        }
    }
}

/// A stable identifier for an entry in a [`Clipboard`] history.
///
/// Ids are assigned from an internal monotonic counter and are never reused, so
/// an id refers to the same logical copy for as long as it lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EntryId(u64);

impl EntryId {
    /// The underlying numeric value of this id.
    pub fn value(self) -> u64 {
        self.0
    }
}

/// One entry in the clipboard history: an [`EntryId`], its [`ClipItem`], and
/// whether it is currently pinned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    id: EntryId,
    item: ClipItem,
    pinned: bool,
}

impl Entry {
    /// The stable id of this entry.
    pub fn id(&self) -> EntryId {
        self.id
    }

    /// The clipboard payload of this entry.
    pub fn item(&self) -> &ClipItem {
        &self.item
    }

    /// Whether this entry is pinned (protected from eviction and [`Clipboard::clear`]).
    pub fn is_pinned(&self) -> bool {
        self.pinned
    }
}

/// Errors returned by fallible [`Clipboard`] operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipError {
    /// A history index was out of bounds for the current history length.
    IndexOutOfBounds {
        /// The index that was requested.
        index: usize,
        /// The current number of entries in the history.
        len: usize,
    },
    /// No entry with the given [`EntryId`] exists in the history.
    UnknownId(EntryId),
}

impl std::fmt::Display for ClipError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ClipError::IndexOutOfBounds { index, len } => {
                write!(f, "history index {index} out of bounds (len {len})")
            }
            ClipError::UnknownId(id) => write!(f, "no entry with id {}", id.0),
        }
    }
}

impl std::error::Error for ClipError {}

/// A clipboard with a bounded, de-duplicating history ring.
///
/// History is kept newest-first: index `0` is the most recently copied entry
/// ([`Clipboard::current`]). The ring holds at most `capacity` *unpinned*
/// entries; pinned entries do not count against the bound and are never evicted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clipboard {
    capacity: usize,
    next_id: u64,
    // Newest first: entries[0] is the most recent.
    entries: Vec<Entry>,
}

impl Clipboard {
    /// Create an empty clipboard that keeps at most `capacity` unpinned
    /// entries. A `capacity` of `0` is clamped to `1` so the clipboard always
    /// retains at least the most recent unpinned copy.
    pub fn new(capacity: usize) -> Self {
        Clipboard {
            capacity: capacity.max(1),
            next_id: 0,
            entries: Vec::new(),
        }
    }

    /// The maximum number of *unpinned* entries retained in history.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// The total number of entries currently in history (pinned and unpinned).
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if the history is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Copy `item` to the clipboard, making it the new [`Clipboard::current`].
    ///
    /// If `item` is text identical to the current entry's text, this is a no-op
    /// (consecutive duplicate text is de-duplicated) and the existing id is
    /// returned. Otherwise a fresh [`EntryId`] is assigned and returned, and the
    /// oldest unpinned entry is evicted if the ring exceeds its capacity.
    pub fn copy(&mut self, item: ClipItem) -> EntryId {
        // De-duplicate consecutive identical text against the current entry.
        if let (Some(front), ClipItem::Text(_)) = (self.entries.first(), &item) {
            if front.item == item {
                return front.id;
            }
        }

        let id = EntryId(self.next_id);
        self.next_id += 1;
        self.entries.insert(
            0,
            Entry {
                id,
                item,
                pinned: false,
            },
        );
        self.evict_if_needed();
        id
    }

    /// The current (most recently copied) entry, or `None` if history is empty.
    pub fn current(&self) -> Option<&Entry> {
        self.entries.first()
    }

    /// The full history, newest first.
    pub fn history(&self) -> &[Entry] {
        &self.entries
    }

    /// Pin the entry at history `index` (newest-first), protecting it from
    /// eviction and [`Clipboard::clear`]. Pinning an already-pinned entry is a
    /// no-op. Returns the entry's [`EntryId`].
    pub fn pin(&mut self, index: usize) -> Result<EntryId, ClipError> {
        let len = self.entries.len();
        let entry = self
            .entries
            .get_mut(index)
            .ok_or(ClipError::IndexOutOfBounds { index, len })?;
        entry.pinned = true;
        Ok(entry.id)
    }

    /// Pin the entry with the given [`EntryId`]. Returns
    /// [`ClipError::UnknownId`] if no such entry exists.
    pub fn pin_id(&mut self, id: EntryId) -> Result<(), ClipError> {
        let entry = self
            .entries
            .iter_mut()
            .find(|e| e.id == id)
            .ok_or(ClipError::UnknownId(id))?;
        entry.pinned = true;
        Ok(())
    }

    /// Unpin the entry at history `index` (newest-first). Unpinning a
    /// not-pinned entry is a no-op. Returns the entry's [`EntryId`].
    ///
    /// Unpinning may leave the history over capacity; the next [`Clipboard::copy`]
    /// will evict down to the bound. The entry is not evicted immediately.
    pub fn unpin(&mut self, index: usize) -> Result<EntryId, ClipError> {
        let len = self.entries.len();
        let entry = self
            .entries
            .get_mut(index)
            .ok_or(ClipError::IndexOutOfBounds { index, len })?;
        entry.pinned = false;
        Ok(entry.id)
    }

    /// Unpin the entry with the given [`EntryId`]. Returns
    /// [`ClipError::UnknownId`] if no such entry exists.
    pub fn unpin_id(&mut self, id: EntryId) -> Result<(), ClipError> {
        let entry = self
            .entries
            .iter_mut()
            .find(|e| e.id == id)
            .ok_or(ClipError::UnknownId(id))?;
        entry.pinned = false;
        Ok(())
    }

    /// Clear the history, keeping only pinned entries (newest-first order is
    /// preserved). Returns the number of entries removed.
    pub fn clear(&mut self) -> usize {
        let before = self.entries.len();
        self.entries.retain(|e| e.pinned);
        before - self.entries.len()
    }

    /// Look up an entry by its [`EntryId`].
    pub fn get(&self, id: EntryId) -> Option<&Entry> {
        self.entries.iter().find(|e| e.id == id)
    }

    /// Number of currently pinned entries.
    pub fn pinned_count(&self) -> usize {
        self.entries.iter().filter(|e| e.is_pinned()).count()
    }

    /// Evict the oldest unpinned entries while the unpinned count exceeds the
    /// capacity bound. Pinned entries are skipped and never removed.
    fn evict_if_needed(&mut self) {
        while self.unpinned_count() > self.capacity {
            // Find the oldest (closest to the end) unpinned entry.
            if let Some(pos) = self.entries.iter().rposition(|e| !e.pinned) {
                self.entries.remove(pos);
            } else {
                break;
            }
        }
    }

    fn unpinned_count(&self) -> usize {
        self.entries.iter().filter(|e| !e.pinned).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_sets_current_newest_first() {
        let mut cb = Clipboard::new(8);
        cb.copy(ClipItem::text("one"));
        cb.copy(ClipItem::text("two"));
        assert_eq!(cb.len(), 2);
        assert_eq!(cb.current().unwrap().item(), &ClipItem::text("two"));
        assert_eq!(cb.history()[0].item(), &ClipItem::text("two"));
        assert_eq!(cb.history()[1].item(), &ClipItem::text("one"));
    }

    #[test]
    fn empty_clipboard_has_no_current() {
        let cb = Clipboard::new(4);
        assert!(cb.is_empty());
        assert_eq!(cb.current(), None);
        assert_eq!(cb.len(), 0);
    }

    #[test]
    fn consecutive_identical_text_is_deduplicated() {
        let mut cb = Clipboard::new(8);
        let a = cb.copy(ClipItem::text("dup"));
        let b = cb.copy(ClipItem::text("dup"));
        assert_eq!(a, b, "duplicate copy returns the same id");
        assert_eq!(cb.len(), 1);

        // Non-consecutive duplicate is *not* deduplicated.
        cb.copy(ClipItem::text("other"));
        cb.copy(ClipItem::text("dup"));
        assert_eq!(cb.len(), 3);
    }

    #[test]
    fn identical_images_are_not_deduplicated() {
        // De-duplication is text-only by spec.
        let mut cb = Clipboard::new(8);
        cb.copy(ClipItem::image(10, 10, 400));
        cb.copy(ClipItem::image(10, 10, 400));
        assert_eq!(cb.len(), 2);
    }

    #[test]
    fn capacity_bound_evicts_oldest_unpinned() {
        let mut cb = Clipboard::new(2);
        cb.copy(ClipItem::text("a"));
        cb.copy(ClipItem::text("b"));
        cb.copy(ClipItem::text("c"));
        assert_eq!(cb.len(), 2);
        // "a" (oldest) was evicted.
        assert_eq!(cb.history()[0].item(), &ClipItem::text("c"));
        assert_eq!(cb.history()[1].item(), &ClipItem::text("b"));
    }

    #[test]
    fn capacity_zero_is_clamped_to_one() {
        let mut cb = Clipboard::new(0);
        assert_eq!(cb.capacity(), 1);
        cb.copy(ClipItem::text("a"));
        cb.copy(ClipItem::text("b"));
        assert_eq!(cb.len(), 1);
        assert_eq!(cb.current().unwrap().item(), &ClipItem::text("b"));
    }

    #[test]
    fn pinned_entries_are_never_evicted() {
        let mut cb = Clipboard::new(2);
        let first = cb.copy(ClipItem::text("keep"));
        cb.pin_id(first).unwrap();
        // Fill the unpinned budget and overflow it repeatedly.
        cb.copy(ClipItem::text("x"));
        cb.copy(ClipItem::text("y"));
        cb.copy(ClipItem::text("z"));
        assert!(cb.get(first).is_some(), "pinned entry survives eviction");
        assert_eq!(cb.unpinned_count(), 2);
        assert_eq!(cb.pinned_count(), 1);
    }

    #[test]
    fn pin_and_unpin_by_index() {
        let mut cb = Clipboard::new(8);
        cb.copy(ClipItem::text("a"));
        cb.copy(ClipItem::text("b"));
        let id = cb.pin(1).unwrap();
        assert!(cb.get(id).unwrap().is_pinned());
        let id2 = cb.unpin(1).unwrap();
        assert_eq!(id, id2);
        assert!(!cb.get(id).unwrap().is_pinned());
    }

    #[test]
    fn out_of_bounds_index_errors() {
        let mut cb = Clipboard::new(4);
        cb.copy(ClipItem::text("a"));
        assert_eq!(
            cb.pin(5),
            Err(ClipError::IndexOutOfBounds { index: 5, len: 1 })
        );
        assert_eq!(
            cb.unpin(2),
            Err(ClipError::IndexOutOfBounds { index: 2, len: 1 })
        );
    }

    #[test]
    fn unknown_id_errors() {
        let mut cb = Clipboard::new(4);
        cb.copy(ClipItem::text("a"));
        let bogus = EntryId(999);
        assert_eq!(cb.pin_id(bogus), Err(ClipError::UnknownId(bogus)));
        assert_eq!(cb.unpin_id(bogus), Err(ClipError::UnknownId(bogus)));
        assert!(cb.get(bogus).is_none());
    }

    #[test]
    fn clear_keeps_pinned_only() {
        let mut cb = Clipboard::new(8);
        cb.copy(ClipItem::text("a"));
        let keep = cb.copy(ClipItem::text("b"));
        cb.copy(ClipItem::text("c"));
        cb.pin_id(keep).unwrap();
        let removed = cb.clear();
        assert_eq!(removed, 2);
        assert_eq!(cb.len(), 1);
        assert_eq!(cb.current().unwrap().id(), keep);
        assert!(cb.current().unwrap().is_pinned());
    }

    #[test]
    fn ids_are_monotonic_and_unique() {
        let mut cb = Clipboard::new(8);
        let a = cb.copy(ClipItem::text("a"));
        let b = cb.copy(ClipItem::text("b"));
        let c = cb.copy(ClipItem::image(1, 1, 3));
        assert!(a.value() < b.value() && b.value() < c.value());
    }

    #[test]
    fn unpin_then_copy_evicts_now_unpinned_old_entry() {
        let mut cb = Clipboard::new(1);
        let pinned = cb.copy(ClipItem::text("old"));
        cb.pin_id(pinned).unwrap();
        cb.copy(ClipItem::text("new")); // unpinned budget is 1
        assert_eq!(cb.len(), 2);
        // Unpin the old one; next copy should evict it to honor capacity 1.
        cb.unpin_id(pinned).unwrap();
        cb.copy(ClipItem::text("newer"));
        assert!(cb.get(pinned).is_none());
        assert_eq!(cb.unpinned_count(), 1);
    }

    #[test]
    fn clip_item_helpers() {
        let t = ClipItem::text("hello");
        assert!(t.is_text());
        assert_eq!(t.as_text(), Some("hello"));
        let img = ClipItem::image(2, 3, 24);
        assert!(!img.is_text());
        assert_eq!(img.as_text(), None);
    }

    #[test]
    fn error_display_is_readable() {
        let e = ClipError::IndexOutOfBounds { index: 3, len: 1 };
        assert_eq!(e.to_string(), "history index 3 out of bounds (len 1)");
        let e2 = ClipError::UnknownId(EntryId(7));
        assert_eq!(e2.to_string(), "no entry with id 7");
    }
}
