//! A deterministic prefix trie map for Nyx OS.
//!
//! [`Trie`] stores string keys mapped to values of type `V`. Internally each
//! node keeps its children in a sorted vector keyed by byte, which makes every
//! traversal order deterministic and free of any reliance on hashing, wall
//! clock time, or randomness. The trie supports the usual map operations plus
//! prefix queries: enumerating all keys sharing a prefix and finding the
//! longest stored key that is a prefix of some text.
//!
//! Keys are treated as byte sequences (UTF-8). Because keys are stored as their
//! original `String`, [`Trie::keys_with_prefix`] and [`Trie::longest_prefix_of`]
//! always return valid UTF-8 slices.
//!
//! # Example
//!
//! ```
//! use nyx_trie::Trie;
//!
//! let mut trie = Trie::new();
//! trie.insert("car", 1);
//! trie.insert("card", 2);
//! trie.insert("dog", 3);
//!
//! assert_eq!(trie.get("card"), Some(&2));
//! assert!(trie.contains("car"));
//! assert_eq!(trie.len(), 3);
//!
//! // Keys are returned in sorted order.
//! assert_eq!(trie.keys_with_prefix("ca"), vec!["car".to_string(), "card".to_string()]);
//!
//! // Longest stored key that is a prefix of the input text.
//! assert_eq!(trie.longest_prefix_of("cardiac"), Some("card"));
//!
//! assert_eq!(trie.remove("car"), Some(1));
//! assert_eq!(trie.get("car"), None);
//! ```

#![forbid(unsafe_code)]

/// A single node in the trie.
///
/// Children are kept sorted by their edge byte so that traversals produce a
/// deterministic, lexicographic ordering of keys.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Node<V> {
    /// The value stored if a key terminates exactly at this node.
    value: Option<V>,
    /// Edges to child nodes, sorted ascending by `byte`.
    children: Vec<(u8, Node<V>)>,
}

impl<V> Node<V> {
    /// Creates an empty node with no value and no children.
    fn new() -> Self {
        Node {
            value: None,
            children: Vec::new(),
        }
    }

    /// Returns the index of the child reached by `byte`, if present.
    ///
    /// Uses binary search over the sorted children vector.
    fn child_index(&self, byte: u8) -> Option<usize> {
        self.children
            .binary_search_by(|(b, _)| b.cmp(&byte))
            .ok()
    }

    /// Returns a reference to the child reached by `byte`, if present.
    fn child(&self, byte: u8) -> Option<&Node<V>> {
        self.child_index(byte).map(|i| &self.children[i].1)
    }

    /// Returns a mutable reference to the child reached by `byte`, if present.
    fn child_mut(&mut self, byte: u8) -> Option<&mut Node<V>> {
        match self.children.binary_search_by(|(b, _)| b.cmp(&byte)) {
            Ok(i) => Some(&mut self.children[i].1),
            Err(_) => None,
        }
    }

    /// Returns a mutable reference to the child reached by `byte`, inserting an
    /// empty node at the sorted position if it does not yet exist.
    fn child_or_insert(&mut self, byte: u8) -> &mut Node<V> {
        match self.children.binary_search_by(|(b, _)| b.cmp(&byte)) {
            Ok(i) => &mut self.children[i].1,
            Err(i) => {
                self.children.insert(i, (byte, Node::new()));
                &mut self.children[i].1
            }
        }
    }

    /// Returns `true` if this node holds no value and has no children, meaning
    /// it can be safely pruned from its parent.
    fn is_prunable(&self) -> bool {
        self.value.is_none() && self.children.is_empty()
    }
}

/// A prefix trie that maps string keys to values of type `V`.
///
/// All ordering is deterministic: results from prefix queries are returned in
/// lexicographic (byte) order, and no hashing, clock, or randomness is used.
///
/// # Example
///
/// ```
/// use nyx_trie::Trie;
///
/// let mut t: Trie<u32> = Trie::new();
/// assert!(t.is_empty());
/// t.insert("hello", 42);
/// assert_eq!(t.get("hello"), Some(&42));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trie<V> {
    root: Node<V>,
    len: usize,
}

impl<V> Default for Trie<V> {
    fn default() -> Self {
        Trie::new()
    }
}

impl<V> Trie<V> {
    /// Creates a new, empty trie.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_trie::Trie;
    ///
    /// let t: Trie<i32> = Trie::new();
    /// assert!(t.is_empty());
    /// ```
    pub fn new() -> Self {
        Trie {
            root: Node::new(),
            len: 0,
        }
    }

    /// Returns the number of keys stored in the trie.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Returns `true` if the trie contains no keys.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Inserts `value` for `key`, returning the previously stored value if the
    /// key was already present.
    ///
    /// An empty key is allowed and is stored at the root.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_trie::Trie;
    ///
    /// let mut t = Trie::new();
    /// assert_eq!(t.insert("a", 1), None);
    /// assert_eq!(t.insert("a", 2), Some(1));
    /// ```
    pub fn insert(&mut self, key: &str, value: V) -> Option<V> {
        let mut node = &mut self.root;
        for &byte in key.as_bytes() {
            node = node.child_or_insert(byte);
        }
        let previous = node.value.replace(value);
        if previous.is_none() {
            self.len += 1;
        }
        previous
    }

    /// Returns a reference to the value stored for `key`, if any.
    pub fn get(&self, key: &str) -> Option<&V> {
        let mut node = &self.root;
        for &byte in key.as_bytes() {
            node = node.child(byte)?;
        }
        node.value.as_ref()
    }

    /// Returns a mutable reference to the value stored for `key`, if any.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_trie::Trie;
    ///
    /// let mut t = Trie::new();
    /// t.insert("k", 1);
    /// if let Some(v) = t.get_mut("k") {
    ///     *v += 10;
    /// }
    /// assert_eq!(t.get("k"), Some(&11));
    /// ```
    pub fn get_mut(&mut self, key: &str) -> Option<&mut V> {
        let mut node = &mut self.root;
        for &byte in key.as_bytes() {
            node = node.child_mut(byte)?;
        }
        node.value.as_mut()
    }

    /// Returns `true` if `key` is stored in the trie.
    pub fn contains(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    /// Removes `key` from the trie, returning its value if it was present.
    ///
    /// Nodes that become empty as a result of removal are pruned so the trie
    /// stays compact.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_trie::Trie;
    ///
    /// let mut t = Trie::new();
    /// t.insert("x", 9);
    /// assert_eq!(t.remove("x"), Some(9));
    /// assert_eq!(t.remove("x"), None);
    /// ```
    pub fn remove(&mut self, key: &str) -> Option<V> {
        let bytes = key.as_bytes();
        let removed = Self::remove_inner(&mut self.root, bytes);
        if removed.is_some() {
            self.len -= 1;
        }
        removed
    }

    /// Recursively removes `bytes` starting at `node`, pruning empty children
    /// on the way back up. Returns the removed value, if any.
    fn remove_inner(node: &mut Node<V>, bytes: &[u8]) -> Option<V> {
        match bytes.split_first() {
            None => node.value.take(),
            Some((&first, rest)) => {
                let index = node.child_index(first)?;
                let removed = Self::remove_inner(&mut node.children[index].1, rest);
                if removed.is_some() && node.children[index].1.is_prunable() {
                    node.children.remove(index);
                }
                removed
            }
        }
    }

    /// Returns all stored keys that begin with `prefix`, in sorted order.
    ///
    /// A key exactly equal to `prefix` is included. If `prefix` is empty, every
    /// key in the trie is returned.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_trie::Trie;
    ///
    /// let mut t = Trie::new();
    /// t.insert("apple", 1);
    /// t.insert("app", 2);
    /// t.insert("apply", 3);
    /// t.insert("banana", 4);
    /// assert_eq!(
    ///     t.keys_with_prefix("app"),
    ///     vec!["app".to_string(), "apple".to_string(), "apply".to_string()]
    /// );
    /// ```
    pub fn keys_with_prefix(&self, prefix: &str) -> Vec<String> {
        // Descend to the node corresponding to `prefix`.
        let mut node = &self.root;
        for &byte in prefix.as_bytes() {
            match node.child(byte) {
                Some(child) => node = child,
                None => return Vec::new(),
            }
        }
        let mut results = Vec::new();
        let mut buffer: Vec<u8> = prefix.as_bytes().to_vec();
        Self::collect_keys(node, &mut buffer, &mut results);
        results
    }

    /// Depth-first collection of all keys under `node`, using `buffer` to track
    /// the path bytes from the root. Children are visited in sorted byte order,
    /// so collected keys come out lexicographically sorted.
    fn collect_keys(node: &Node<V>, buffer: &mut Vec<u8>, results: &mut Vec<String>) {
        if node.value.is_some() {
            // Path bytes always originate from valid UTF-8 keys, so this is safe.
            if let Ok(key) = std::str::from_utf8(buffer) {
                results.push(key.to_string());
            }
        }
        for (byte, child) in &node.children {
            buffer.push(*byte);
            Self::collect_keys(child, buffer, results);
            buffer.pop();
        }
    }

    /// Returns the longest stored key that is a prefix of `text`, if one exists.
    ///
    /// The returned slice borrows from `text`. When multiple stored keys are
    /// prefixes of `text`, the longest one is chosen.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_trie::Trie;
    ///
    /// let mut t = Trie::new();
    /// t.insert("/usr", 1);
    /// t.insert("/usr/local", 2);
    /// assert_eq!(t.longest_prefix_of("/usr/local/bin"), Some("/usr/local"));
    /// assert_eq!(t.longest_prefix_of("/etc/passwd"), None);
    /// ```
    pub fn longest_prefix_of<'t>(&self, text: &'t str) -> Option<&'t str> {
        let bytes = text.as_bytes();
        let mut node = &self.root;
        let mut best: Option<usize> = None;
        if node.value.is_some() {
            best = Some(0);
        }
        for (i, &byte) in bytes.iter().enumerate() {
            match node.child(byte) {
                Some(child) => {
                    node = child;
                    if node.value.is_some() {
                        best = Some(i + 1);
                    }
                }
                None => break,
            }
        }
        best.map(|end| &text[..end])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_is_empty() {
        let t: Trie<i32> = Trie::new();
        assert!(t.is_empty());
        assert_eq!(t.len(), 0);
        assert_eq!(t.get("anything"), None);
        assert!(!t.contains("anything"));
    }

    #[test]
    fn insert_and_get() {
        let mut t = Trie::new();
        assert_eq!(t.insert("car", 1), None);
        assert_eq!(t.insert("card", 2), None);
        assert_eq!(t.insert("dog", 3), None);
        assert_eq!(t.len(), 3);
        assert_eq!(t.get("car"), Some(&1));
        assert_eq!(t.get("card"), Some(&2));
        assert_eq!(t.get("dog"), Some(&3));
        assert_eq!(t.get("ca"), None);
        assert_eq!(t.get("cards"), None);
    }

    #[test]
    fn insert_overwrites_returns_old() {
        let mut t = Trie::new();
        assert_eq!(t.insert("key", 10), None);
        assert_eq!(t.insert("key", 20), Some(10));
        assert_eq!(t.len(), 1, "overwrite must not change length");
        assert_eq!(t.get("key"), Some(&20));
    }

    #[test]
    fn contains_and_get_mut() {
        let mut t = Trie::new();
        t.insert("alpha", 5);
        assert!(t.contains("alpha"));
        assert!(!t.contains("alph"));
        if let Some(v) = t.get_mut("alpha") {
            *v += 100;
        }
        assert_eq!(t.get("alpha"), Some(&105));
        assert_eq!(t.get_mut("missing"), None);
    }

    #[test]
    fn empty_key_is_supported() {
        let mut t = Trie::new();
        assert_eq!(t.insert("", 7), None);
        assert!(t.contains(""));
        assert_eq!(t.get(""), Some(&7));
        assert_eq!(t.len(), 1);
        // Empty prefix returns all keys including the empty key.
        t.insert("a", 1);
        assert_eq!(t.keys_with_prefix(""), vec!["".to_string(), "a".to_string()]);
        assert_eq!(t.remove(""), Some(7));
        assert!(!t.contains(""));
    }

    #[test]
    fn remove_basic_and_missing() {
        let mut t = Trie::new();
        t.insert("a", 1);
        t.insert("ab", 2);
        t.insert("abc", 3);
        assert_eq!(t.len(), 3);
        assert_eq!(t.remove("ab"), Some(2));
        assert_eq!(t.len(), 2);
        assert_eq!(t.get("ab"), None);
        // Siblings/descendants remain intact.
        assert_eq!(t.get("a"), Some(&1));
        assert_eq!(t.get("abc"), Some(&3));
        // Removing absent key is a no-op.
        assert_eq!(t.remove("xyz"), None);
        assert_eq!(t.remove("ab"), None);
        assert_eq!(t.len(), 2);
    }

    #[test]
    fn remove_prunes_then_reinsert() {
        let mut t = Trie::new();
        t.insert("hello", 1);
        assert_eq!(t.remove("hello"), Some(1));
        assert!(t.is_empty());
        // Pruning must not corrupt the structure; reinsert works cleanly.
        assert_eq!(t.insert("hello", 2), None);
        assert_eq!(t.get("hello"), Some(&2));
        assert_eq!(t.len(), 1);
    }

    #[test]
    fn keys_with_prefix_sorted_and_scoped() {
        let mut t = Trie::new();
        for (k, v) in [("apply", 3), ("app", 2), ("apple", 1), ("banana", 4), ("ape", 5)] {
            t.insert(k, v);
        }
        assert_eq!(
            t.keys_with_prefix("app"),
            vec!["app".to_string(), "apple".to_string(), "apply".to_string()]
        );
        assert_eq!(t.keys_with_prefix("ap"), vec![
            "ape".to_string(),
            "app".to_string(),
            "apple".to_string(),
            "apply".to_string()
        ]);
        assert_eq!(t.keys_with_prefix("z"), Vec::<String>::new());
        assert_eq!(t.keys_with_prefix("banana"), vec!["banana".to_string()]);
    }

    #[test]
    fn longest_prefix_of_cases() {
        let mut t = Trie::new();
        t.insert("/usr", 1);
        t.insert("/usr/local", 2);
        t.insert("/usr/local/bin", 3);
        assert_eq!(t.longest_prefix_of("/usr/local/share"), Some("/usr/local"));
        assert_eq!(t.longest_prefix_of("/usr/local/bin/cat"), Some("/usr/local/bin"));
        assert_eq!(t.longest_prefix_of("/usr"), Some("/usr"));
        assert_eq!(t.longest_prefix_of("/usrx"), Some("/usr"));
        assert_eq!(t.longest_prefix_of("/us"), None);
        assert_eq!(t.longest_prefix_of("/etc"), None);
    }

    #[test]
    fn longest_prefix_empty_key_matches_anything() {
        let mut t = Trie::new();
        t.insert("", 0);
        t.insert("ab", 1);
        // Empty key is a prefix of every text.
        assert_eq!(t.longest_prefix_of("hello"), Some(""));
        assert_eq!(t.longest_prefix_of("abc"), Some("ab"));
        assert_eq!(t.longest_prefix_of(""), Some(""));
    }

    #[test]
    fn unicode_keys_roundtrip() {
        let mut t = Trie::new();
        t.insert("café", 1);
        t.insert("cafétéria", 2);
        t.insert("naïve", 3);
        assert_eq!(t.get("café"), Some(&1));
        assert_eq!(t.longest_prefix_of("cafétéria!"), Some("cafétéria"));
        // Multi-byte prefix query still yields valid UTF-8 keys.
        assert_eq!(
            t.keys_with_prefix("café"),
            vec!["café".to_string(), "cafétéria".to_string()]
        );
    }

    #[test]
    fn deterministic_repeated_queries() {
        let mut t = Trie::new();
        for (k, v) in [("delta", 4), ("alpha", 1), ("charlie", 3), ("bravo", 2)] {
            t.insert(k, v);
        }
        let first = t.keys_with_prefix("");
        let second = t.keys_with_prefix("");
        assert_eq!(first, second);
        assert_eq!(
            first,
            vec![
                "alpha".to_string(),
                "bravo".to_string(),
                "charlie".to_string(),
                "delta".to_string()
            ]
        );
    }

    #[test]
    fn clone_and_eq() {
        let mut a = Trie::new();
        a.insert("one", 1);
        a.insert("two", 2);
        let b = a.clone();
        assert_eq!(a, b);
        let mut c = a.clone();
        c.insert("three", 3);
        assert_ne!(a, c);
    }
}
