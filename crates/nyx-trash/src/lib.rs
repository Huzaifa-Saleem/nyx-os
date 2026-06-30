//! A deterministic, in-memory trash/recycle-bin model for Nyx OS.
//!
//! This crate models a trash can (recycle bin) without touching any real files.
//! Items are pushed in with their original path and size, get an auto-assigned
//! id from an internal counter, and can later be listed (newest first), restored
//! (removing them from the trash), permanently deleted, or wiped all at once.
//!
//! Everything is pure: ids come from an explicit internal counter, never from a
//! clock or randomness, so behaviour is fully reproducible.
//!
//! # Example
//!
//! ```
//! use nyx_trash::{Trash, TrashError};
//!
//! let mut trash = Trash::new();
//! let id = trash.put("/home/user/notes.txt", 1024);
//! assert_eq!(trash.len(), 1);
//! assert_eq!(trash.total_size(), 1024);
//!
//! // The name is derived from the path's last component.
//! let restored = trash.restore(id).unwrap();
//! assert_eq!(restored.name, "notes.txt");
//! assert_eq!(restored.original_path, "/home/user/notes.txt");
//! assert!(trash.is_empty());
//!
//! // Restoring an unknown id fails instead of panicking.
//! assert_eq!(trash.restore(id), Err(TrashError::NotFound(id)));
//! ```

#![forbid(unsafe_code)]

use std::fmt;

/// A single entry stored in the [`Trash`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrashItem {
    /// Stable, unique identifier assigned by the [`Trash`] counter.
    pub id: u64,
    /// The path the item originally lived at before being trashed.
    pub original_path: String,
    /// The final component of `original_path` (the file/dir name).
    pub name: String,
    /// Logical size of the item in bytes.
    pub size_bytes: u64,
}

/// Errors returned by fallible [`Trash`] operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrashError {
    /// No item with the given id exists in the trash.
    NotFound(u64),
}

impl fmt::Display for TrashError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TrashError::NotFound(id) => write!(f, "no trash item with id {id}"),
        }
    }
}

impl std::error::Error for TrashError {}

/// Derive the trailing name component from a path string.
///
/// Trailing separators are ignored. If no usable component is found, the whole
/// (trimmed) input is returned so an item always has a non-empty name when the
/// input is non-empty.
fn derive_name(path: &str) -> String {
    let trimmed = path.trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        // The path was empty or consisted solely of separators (e.g. "/").
        // Fall back to the original input so the name is never silently lost.
        return path.to_string();
    }
    match trimmed.rsplit(['/', '\\']).next() {
        Some(last) if !last.is_empty() => last.to_string(),
        _ => trimmed.to_string(),
    }
}

/// An in-memory trash can holding [`TrashItem`]s.
///
/// Items are kept in insertion order internally; [`Trash::list`] reports them
/// newest first. Ids are handed out from a monotonically increasing counter and
/// are never reused, even after items are removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trash {
    items: Vec<TrashItem>,
    next_id: u64,
}

impl Default for Trash {
    fn default() -> Self {
        Trash::new()
    }
}

impl Trash {
    /// Create a new, empty trash can.
    pub fn new() -> Self {
        Trash {
            items: Vec::new(),
            next_id: 1,
        }
    }

    /// Move an item into the trash, returning its newly assigned id.
    ///
    /// The [`TrashItem::name`] is derived from the last component of
    /// `original_path`.
    pub fn put(&mut self, original_path: impl Into<String>, size_bytes: u64) -> u64 {
        let original_path = original_path.into();
        let name = derive_name(&original_path);
        let id = self.next_id;
        self.next_id += 1;
        self.items.push(TrashItem {
            id,
            original_path,
            name,
            size_bytes,
        });
        id
    }

    /// List the trashed items, newest first.
    pub fn list(&self) -> Vec<TrashItem> {
        self.items.iter().rev().cloned().collect()
    }

    /// Remove the item with `id` from the trash and return it (a restore).
    ///
    /// Returns [`TrashError::NotFound`] if no such item exists.
    pub fn restore(&mut self, id: u64) -> Result<TrashItem, TrashError> {
        self.take(id)
    }

    /// Permanently remove the item with `id` from the trash.
    ///
    /// Returns [`TrashError::NotFound`] if no such item exists.
    pub fn delete(&mut self, id: u64) -> Result<(), TrashError> {
        self.take(id).map(|_| ())
    }

    /// Permanently remove every item from the trash.
    pub fn empty(&mut self) {
        self.items.clear();
    }

    /// Total logical size, in bytes, of all items currently in the trash.
    pub fn total_size(&self) -> u64 {
        self.items.iter().map(|item| item.size_bytes).sum()
    }

    /// Number of items currently in the trash.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Returns `true` if the trash holds no items.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Borrow the item with `id`, if present, without removing it.
    pub fn get(&self, id: u64) -> Option<&TrashItem> {
        self.items.iter().find(|item| item.id == id)
    }

    /// Internal helper: remove and return the item with `id`.
    fn take(&mut self, id: u64) -> Result<TrashItem, TrashError> {
        match self.items.iter().position(|item| item.id == id) {
            Some(idx) => Ok(self.items.remove(idx)),
            None => Err(TrashError::NotFound(id)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn put_assigns_incrementing_ids_and_derives_name() {
        let mut trash = Trash::new();
        let a = trash.put("/home/user/a.txt", 10);
        let b = trash.put("/home/user/b.txt", 20);
        assert_eq!(a, 1);
        assert_eq!(b, 2);
        assert_eq!(trash.get(a).unwrap().name, "a.txt");
        assert_eq!(trash.get(b).unwrap().name, "b.txt");
        assert_eq!(trash.get(a).unwrap().original_path, "/home/user/a.txt");
    }

    #[test]
    fn len_and_total_size_track_contents() {
        let mut trash = Trash::new();
        assert_eq!(trash.len(), 0);
        assert!(trash.is_empty());
        assert_eq!(trash.total_size(), 0);
        trash.put("/x/one", 100);
        trash.put("/x/two", 250);
        assert_eq!(trash.len(), 2);
        assert!(!trash.is_empty());
        assert_eq!(trash.total_size(), 350);
    }

    #[test]
    fn list_is_newest_first() {
        let mut trash = Trash::new();
        trash.put("/first", 1);
        trash.put("/second", 2);
        trash.put("/third", 3);
        let names: Vec<String> = trash.list().into_iter().map(|i| i.name).collect();
        assert_eq!(names, vec!["third", "second", "first"]);
    }

    #[test]
    fn restore_removes_and_returns_item() {
        let mut trash = Trash::new();
        let id = trash.put("/home/user/report.pdf", 4096);
        let other = trash.put("/home/user/keep.txt", 7);
        let restored = trash.restore(id).unwrap();
        assert_eq!(restored.id, id);
        assert_eq!(restored.name, "report.pdf");
        assert_eq!(restored.size_bytes, 4096);
        // Only the other item remains.
        assert_eq!(trash.len(), 1);
        assert_eq!(trash.total_size(), 7);
        assert!(trash.get(other).is_some());
        assert!(trash.get(id).is_none());
    }

    #[test]
    fn restore_unknown_id_returns_not_found() {
        let mut trash = Trash::new();
        trash.put("/a", 1);
        assert_eq!(trash.restore(999), Err(TrashError::NotFound(999)));
        // Trash is unchanged.
        assert_eq!(trash.len(), 1);
    }

    #[test]
    fn delete_is_permanent_and_fallible() {
        let mut trash = Trash::new();
        let id = trash.put("/a", 5);
        assert_eq!(trash.delete(id), Ok(()));
        assert_eq!(trash.len(), 0);
        assert_eq!(trash.delete(id), Err(TrashError::NotFound(id)));
    }

    #[test]
    fn empty_clears_everything() {
        let mut trash = Trash::new();
        trash.put("/a", 1);
        trash.put("/b", 2);
        trash.put("/c", 3);
        trash.empty();
        assert!(trash.is_empty());
        assert_eq!(trash.total_size(), 0);
        assert!(trash.list().is_empty());
    }

    #[test]
    fn ids_are_not_reused_after_removal() {
        let mut trash = Trash::new();
        let a = trash.put("/a", 1);
        trash.delete(a).unwrap();
        let b = trash.put("/b", 2);
        assert_ne!(a, b);
        assert_eq!(b, 2);
    }

    #[test]
    fn name_derivation_handles_edge_cases() {
        let mut trash = Trash::new();
        let trailing = trash.put("/home/user/dir/", 0);
        assert_eq!(trash.get(trailing).unwrap().name, "dir");

        let no_sep = trash.put("plainfile", 0);
        assert_eq!(trash.get(no_sep).unwrap().name, "plainfile");

        let windows = trash.put("C:\\Users\\me\\thing.dat", 0);
        assert_eq!(trash.get(windows).unwrap().name, "thing.dat");

        let root = trash.put("/", 0);
        assert_eq!(trash.get(root).unwrap().name, "/");
    }

    #[test]
    fn default_matches_new() {
        let from_new = Trash::new();
        let from_default = Trash::default();
        // new() starts the counter at 1; ensure default behaves identically.
        let mut a = from_new;
        let mut b = from_default;
        assert_eq!(a.put("/x", 1), b.put("/x", 1));
    }

    #[test]
    fn error_displays_human_message() {
        let err = TrashError::NotFound(42);
        assert_eq!(err.to_string(), "no trash item with id 42");
    }
}
