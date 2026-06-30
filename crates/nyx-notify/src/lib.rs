//! Deterministic notification center model for Nyx OS.
//!
//! This crate models a desktop-style notification center with no dependency on
//! wall-clock time or randomness. Notification ids are assigned by an internal
//! monotonic counter, so behaviour is fully reproducible.
//!
//! Notifications carry a [`Priority`], an owning `app`, and an optional `group`
//! label. The [`Center`] posts notifications, dismisses them by id, and groups
//! visible notifications by their `(app, group)` key. A [`DoNotDisturb`] policy
//! suppresses anything below a minimum allowed priority, while `Critical`
//! always breaks through.
//!
//! # Example
//!
//! ```
//! use nyx_notify::{Center, DoNotDisturb, Priority};
//!
//! let mut center = Center::new();
//! let chat = center.post("chat", "Ada", "ping", Priority::Normal, Some("dms"));
//! let alarm = center.post("clock", "Wake up", "alarm", Priority::Critical, None);
//!
//! // Two unread notifications so far.
//! assert_eq!(center.unread(), 2);
//!
//! // Turn on Do-Not-Disturb: only High and above are visible.
//! center.set_dnd(DoNotDisturb::min(Priority::High));
//! let visible: Vec<u64> = center.visible().map(|n| n.id).collect();
//! assert_eq!(visible, vec![alarm]); // Critical still breaks through.
//!
//! // Dismissing the chat notification removes it entirely.
//! assert!(center.dismiss(chat));
//! assert_eq!(center.len(), 1);
//! ```

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

/// Relative importance of a [`Notification`].
///
/// Ordering is meaningful: `Low < Normal < High < Critical`. This lets a
/// [`DoNotDisturb`] policy compare a notification's priority against its
/// minimum allowed priority.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Priority {
    /// Informational; safe to suppress aggressively.
    Low,
    /// The default level for ordinary notifications.
    Normal,
    /// Important; should be surfaced unless explicitly silenced.
    High,
    /// Always breaks through Do-Not-Disturb (alarms, low battery, etc.).
    Critical,
}

impl Default for Priority {
    fn default() -> Self {
        Priority::Normal
    }
}

/// A single posted notification.
///
/// Instances are created by [`Center::post`]; the `id` is assigned by the
/// center and is unique for the lifetime of that center.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    /// Unique, monotonically increasing identifier within its [`Center`].
    pub id: u64,
    /// Identifier of the application that posted the notification.
    pub app: String,
    /// Short human-readable headline.
    pub title: String,
    /// Longer descriptive text.
    pub body: String,
    /// Importance used by Do-Not-Disturb filtering.
    pub priority: Priority,
    /// Optional grouping label within the owning app (e.g. a thread id).
    pub group: Option<String>,
}

impl Notification {
    /// The grouping key used by [`Center::groups`].
    ///
    /// Notifications without an explicit `group` are keyed by app and an empty
    /// string, so all "ungrouped" notifications from one app collapse together.
    pub fn group_key(&self) -> (String, String) {
        (self.app.clone(), self.group.clone().unwrap_or_default())
    }
}

/// Do-Not-Disturb policy.
///
/// While active, only notifications whose [`Priority`] is greater than or equal
/// to `min_priority` are visible. [`Priority::Critical`] always breaks through
/// regardless of the configured minimum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DoNotDisturb {
    enabled: bool,
    min_priority: Priority,
}

impl DoNotDisturb {
    /// An inactive policy that lets everything through.
    pub fn off() -> Self {
        DoNotDisturb {
            enabled: false,
            min_priority: Priority::Low,
        }
    }

    /// An active policy allowing only `min_priority` and above (plus Critical).
    pub fn min(min_priority: Priority) -> Self {
        DoNotDisturb {
            enabled: true,
            min_priority,
        }
    }

    /// Whether the policy is currently suppressing low-priority notifications.
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// The minimum priority allowed through while enabled.
    pub fn min_priority(&self) -> Priority {
        self.min_priority
    }

    /// Returns `true` if a notification of `priority` should be shown.
    ///
    /// When disabled, everything is allowed. When enabled, `Critical` always
    /// passes and other priorities must meet or exceed `min_priority`.
    pub fn allows(&self, priority: Priority) -> bool {
        if !self.enabled || priority == Priority::Critical {
            return true;
        }
        priority >= self.min_priority
    }
}

impl Default for DoNotDisturb {
    fn default() -> Self {
        DoNotDisturb::off()
    }
}

/// A group of visible notifications sharing the same `(app, group)` key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// The application that owns the group.
    pub app: String,
    /// The group label, or an empty string for ungrouped notifications.
    pub group: String,
    /// Ids of the notifications in this group, in posting order.
    pub ids: Vec<u64>,
}

impl Group {
    /// Number of notifications in this group.
    pub fn len(&self) -> usize {
        self.ids.len()
    }

    /// Whether the group has no notifications.
    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }
}

/// A notification center.
///
/// Holds posted notifications in insertion order, assigns ids from an internal
/// monotonic counter, and applies a [`DoNotDisturb`] policy to determine
/// visibility. No wall-clock time or randomness is used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Center {
    next_id: u64,
    items: Vec<Notification>,
    dnd: DoNotDisturb,
}

impl Center {
    /// Creates an empty center with Do-Not-Disturb off.
    pub fn new() -> Self {
        Center {
            next_id: 1,
            items: Vec::new(),
            dnd: DoNotDisturb::off(),
        }
    }

    /// Posts a new notification and returns its freshly assigned id.
    ///
    /// Ids are assigned from a monotonic counter, never reused even after a
    /// dismissal, and never derived from a clock.
    pub fn post(
        &mut self,
        app: &str,
        title: &str,
        body: &str,
        priority: Priority,
        group: Option<&str>,
    ) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.items.push(Notification {
            id,
            app: app.to_string(),
            title: title.to_string(),
            body: body.to_string(),
            priority,
            group: group.map(|g| g.to_string()),
        });
        id
    }

    /// Dismisses the notification with `id`.
    ///
    /// Returns `true` if a matching notification was found and removed, or
    /// `false` if no notification had that id. Never panics on unknown ids.
    pub fn dismiss(&mut self, id: u64) -> bool {
        if let Some(pos) = self.items.iter().position(|n| n.id == id) {
            self.items.remove(pos);
            true
        } else {
            false
        }
    }

    /// Removes every notification, leaving the id counter untouched.
    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// Replaces the active Do-Not-Disturb policy.
    pub fn set_dnd(&mut self, dnd: DoNotDisturb) {
        self.dnd = dnd;
    }

    /// The currently active Do-Not-Disturb policy.
    pub fn dnd(&self) -> DoNotDisturb {
        self.dnd
    }

    /// Total number of stored notifications, regardless of visibility.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether the center holds no notifications.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Looks up a notification by id.
    pub fn get(&self, id: u64) -> Option<&Notification> {
        self.items.iter().find(|n| n.id == id)
    }

    /// Iterates over every stored notification in posting order.
    pub fn all(&self) -> impl Iterator<Item = &Notification> {
        self.items.iter()
    }

    /// Iterates over the notifications currently allowed by the DnD policy.
    ///
    /// Order matches posting order.
    pub fn visible(&self) -> impl Iterator<Item = &Notification> {
        let dnd = self.dnd;
        self.items.iter().filter(move |n| dnd.allows(n.priority))
    }

    /// Count of visible notifications under the active DnD policy.
    ///
    /// Suppressed notifications are not counted as unread.
    pub fn unread(&self) -> usize {
        self.visible().count()
    }

    /// Groups the visible notifications by their `(app, group)` key.
    ///
    /// Groups are returned sorted by key for deterministic output; the ids
    /// inside each group preserve posting order.
    pub fn groups(&self) -> Vec<Group> {
        let mut map: BTreeMap<(String, String), Vec<u64>> = BTreeMap::new();
        for n in self.visible() {
            map.entry(n.group_key()).or_default().push(n.id);
        }
        map.into_iter()
            .map(|((app, group), ids)| Group { app, group, ids })
            .collect()
    }
}

impl Default for Center {
    fn default() -> Self {
        Center::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn post_assigns_monotonic_ids() {
        let mut c = Center::new();
        let a = c.post("mail", "A", "body", Priority::Normal, None);
        let b = c.post("mail", "B", "body", Priority::Normal, None);
        let d = c.post("mail", "C", "body", Priority::Normal, None);
        assert_eq!((a, b, d), (1, 2, 3));
        assert_eq!(c.len(), 3);
        assert!(!c.is_empty());
    }

    #[test]
    fn ids_are_not_reused_after_dismissal() {
        let mut c = Center::new();
        let first = c.post("mail", "A", "x", Priority::Normal, None);
        assert!(c.dismiss(first));
        let second = c.post("mail", "B", "x", Priority::Normal, None);
        assert_eq!(first, 1);
        assert_eq!(second, 2);
    }

    #[test]
    fn dismiss_unknown_id_returns_false() {
        let mut c = Center::new();
        c.post("mail", "A", "x", Priority::Normal, None);
        assert!(!c.dismiss(999));
        assert_eq!(c.len(), 1);
    }

    #[test]
    fn unread_counts_only_visible() {
        let mut c = Center::new();
        c.post("a", "low", "x", Priority::Low, None);
        c.post("a", "high", "x", Priority::High, None);
        assert_eq!(c.unread(), 2);
        c.set_dnd(DoNotDisturb::min(Priority::High));
        // Only the High notification remains visible.
        assert_eq!(c.unread(), 1);
    }

    #[test]
    fn critical_breaks_through_dnd() {
        let mut c = Center::new();
        c.post("a", "noise", "x", Priority::Low, None);
        let crit = c.post("a", "alarm", "x", Priority::Critical, None);
        c.set_dnd(DoNotDisturb::min(Priority::High));
        let visible: Vec<u64> = c.visible().map(|n| n.id).collect();
        assert_eq!(visible, vec![crit]);
    }

    #[test]
    fn dnd_off_allows_everything() {
        let dnd = DoNotDisturb::off();
        assert!(!dnd.is_enabled());
        assert!(dnd.allows(Priority::Low));
        assert!(dnd.allows(Priority::Critical));
    }

    #[test]
    fn dnd_min_priority_boundary() {
        let dnd = DoNotDisturb::min(Priority::Normal);
        assert!(dnd.is_enabled());
        assert_eq!(dnd.min_priority(), Priority::Normal);
        assert!(!dnd.allows(Priority::Low));
        assert!(dnd.allows(Priority::Normal));
        assert!(dnd.allows(Priority::High));
        assert!(dnd.allows(Priority::Critical));
    }

    #[test]
    fn groups_by_app_and_group_key() {
        let mut c = Center::new();
        let a1 = c.post("chat", "m1", "x", Priority::Normal, Some("dms"));
        let a2 = c.post("chat", "m2", "x", Priority::Normal, Some("dms"));
        let b1 = c.post("chat", "m3", "x", Priority::Normal, Some("team"));
        let u1 = c.post("mail", "m4", "x", Priority::Normal, None);

        let groups = c.groups();
        // BTreeMap order: ("chat","dms"), ("chat","team"), ("mail","")
        assert_eq!(groups.len(), 3);
        assert_eq!(groups[0].app, "chat");
        assert_eq!(groups[0].group, "dms");
        assert_eq!(groups[0].ids, vec![a1, a2]);
        assert_eq!(groups[0].len(), 2);
        assert_eq!(groups[1].group, "team");
        assert_eq!(groups[1].ids, vec![b1]);
        assert_eq!(groups[2].app, "mail");
        assert_eq!(groups[2].group, "");
        assert_eq!(groups[2].ids, vec![u1]);
    }

    #[test]
    fn groups_respect_dnd_visibility() {
        let mut c = Center::new();
        c.post("chat", "lo", "x", Priority::Low, Some("dms"));
        let hi = c.post("chat", "hi", "x", Priority::High, Some("dms"));
        c.set_dnd(DoNotDisturb::min(Priority::High));
        let groups = c.groups();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].ids, vec![hi]);
    }

    #[test]
    fn get_and_clear_behave() {
        let mut c = Center::new();
        let id = c.post("mail", "A", "body", Priority::Normal, Some("inbox"));
        let n = c.get(id).expect("notification should exist");
        assert_eq!(n.title, "A");
        assert_eq!(n.group_key(), ("mail".to_string(), "inbox".to_string()));
        assert!(c.get(424242).is_none());
        c.clear();
        assert!(c.is_empty());
        assert_eq!(c.unread(), 0);
    }

    #[test]
    fn group_key_defaults_to_empty_for_ungrouped() {
        let n = Notification {
            id: 7,
            app: "sys".to_string(),
            title: "t".to_string(),
            body: "b".to_string(),
            priority: Priority::Normal,
            group: None,
        };
        assert_eq!(n.group_key(), ("sys".to_string(), String::new()));
    }
}
