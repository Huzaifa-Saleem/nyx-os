//! A deterministic calendar and events model for Nyx OS.
//!
//! Times are explicit epoch seconds ([`i64`]); the library never reads a clock or
//! uses randomness, so all behavior is fully reproducible. Events are identified by
//! auto-assigned ids and stored in a [`Calendar`], which supports adding, removing,
//! looking up, listing (sorted by start), windowed/overlap queries, and finding the
//! next event after a given instant.
//!
//! # Example
//!
//! ```
//! use nyx_calendar::{Calendar, CalError};
//!
//! let mut cal = Calendar::new();
//! let standup = cal.add("Standup", 900, 1800).unwrap();
//! let lunch = cal.add("Lunch", 4300, 6100).unwrap();
//!
//! // Events come back sorted by start time.
//! let ordered: Vec<&str> = cal.events().iter().map(|e| e.title.as_str()).collect();
//! assert_eq!(ordered, vec!["Standup", "Lunch"]);
//!
//! // An event must end at or after it starts.
//! assert_eq!(cal.add("Bad", 10, 5), Err(CalError::EndBeforeStart));
//!
//! // The next event strictly after t = 1000.
//! assert_eq!(cal.next_after(1000).map(|e| e.id), Some(lunch));
//!
//! cal.remove(standup);
//! assert!(cal.get(standup).is_none());
//! ```
#![forbid(unsafe_code)]

/// Errors returned by fallible [`Calendar`] operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CalError {
    /// The requested end time is strictly before the start time.
    EndBeforeStart,
}

impl std::fmt::Display for CalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CalError::EndBeforeStart => write!(f, "event end time is before its start time"),
        }
    }
}

impl std::error::Error for CalError {}

/// A single calendar event spanning a half-open-ish window `[start, end]` in epoch seconds.
///
/// The invariant `end >= start` is guaranteed for any `Event` produced by a
/// [`Calendar`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    /// Stable, calendar-unique identifier.
    pub id: u64,
    /// Human-readable title.
    pub title: String,
    /// Start time in epoch seconds.
    pub start: i64,
    /// End time in epoch seconds; always `>= start`.
    pub end: i64,
}

impl Event {
    /// Returns `true` if this event's time span overlaps `other`'s.
    ///
    /// Two events overlap when each starts at or before the other ends. Events that
    /// merely touch at an endpoint (one ends exactly when the other starts) are
    /// considered overlapping, since the boundary second is shared.
    #[must_use]
    pub fn overlaps(&self, other: &Event) -> bool {
        self.start <= other.end && other.start <= self.end
    }

    /// Returns `true` if this event overlaps the window `[from, to]`.
    ///
    /// When `from > to` the window is empty and the result is always `false`.
    #[must_use]
    pub fn overlaps_window(&self, from: i64, to: i64) -> bool {
        if from > to {
            return false;
        }
        self.start <= to && from <= self.end
    }
}

/// An in-memory collection of [`Event`]s with deterministic id assignment.
///
/// Ids are handed out monotonically starting at `1`. Removing an event never
/// recycles its id, so identifiers remain stable for the lifetime of the calendar.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Calendar {
    events: Vec<Event>,
    next_id: u64,
}

impl Calendar {
    /// Creates an empty calendar.
    #[must_use]
    pub fn new() -> Self {
        Calendar {
            events: Vec::new(),
            next_id: 1,
        }
    }

    /// Adds an event with the given `title` and time span, returning its new id.
    ///
    /// # Errors
    ///
    /// Returns [`CalError::EndBeforeStart`] if `end < start`. In that case the
    /// calendar is left unchanged and no id is consumed.
    pub fn add(
        &mut self,
        title: impl Into<String>,
        start: i64,
        end: i64,
    ) -> Result<u64, CalError> {
        if end < start {
            return Err(CalError::EndBeforeStart);
        }
        let id = self.next_id;
        self.next_id += 1;
        self.events.push(Event {
            id,
            title: title.into(),
            start,
            end,
        });
        Ok(id)
    }

    /// Removes the event with the given `id`, returning it if it existed.
    pub fn remove(&mut self, id: u64) -> Option<Event> {
        let idx = self.events.iter().position(|e| e.id == id)?;
        Some(self.events.remove(idx))
    }

    /// Returns a reference to the event with the given `id`, if present.
    #[must_use]
    pub fn get(&self, id: u64) -> Option<&Event> {
        self.events.iter().find(|e| e.id == id)
    }

    /// Returns the number of events currently stored.
    #[must_use]
    pub fn len(&self) -> usize {
        self.events.len()
    }

    /// Returns `true` if the calendar contains no events.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    /// Returns all events sorted by start time (ties broken by id for stability).
    #[must_use]
    pub fn events(&self) -> Vec<&Event> {
        let mut out: Vec<&Event> = self.events.iter().collect();
        out.sort_by(|a, b| a.start.cmp(&b.start).then(a.id.cmp(&b.id)));
        out
    }

    /// Returns events overlapping the inclusive window `[from, to]`, sorted by start.
    ///
    /// An empty window (`from > to`) yields an empty vector.
    #[must_use]
    pub fn events_in(&self, from: i64, to: i64) -> Vec<&Event> {
        let mut out: Vec<&Event> = self
            .events
            .iter()
            .filter(|e| e.overlaps_window(from, to))
            .collect();
        out.sort_by(|a, b| a.start.cmp(&b.start).then(a.id.cmp(&b.id)));
        out
    }

    /// Returns stored events that overlap `probe`, sorted by start.
    ///
    /// The `probe` is compared by time span only; an event sharing `probe`'s id (for
    /// instance when `probe` is one of this calendar's own events) is still excluded
    /// from the result so callers get genuine conflicts rather than the event itself.
    #[must_use]
    pub fn overlapping(&self, probe: &Event) -> Vec<&Event> {
        let mut out: Vec<&Event> = self
            .events
            .iter()
            .filter(|e| e.id != probe.id && e.overlaps(probe))
            .collect();
        out.sort_by(|a, b| a.start.cmp(&b.start).then(a.id.cmp(&b.id)));
        out
    }

    /// Returns the earliest event that starts strictly after `t`, if any.
    ///
    /// Ties on start time are broken by the smallest id.
    #[must_use]
    pub fn next_after(&self, t: i64) -> Option<&Event> {
        self.events
            .iter()
            .filter(|e| e.start > t)
            .min_by(|a, b| a.start.cmp(&b.start).then(a.id.cmp(&b.id)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_assigns_monotonic_ids_starting_at_one() {
        let mut cal = Calendar::new();
        let a = cal.add("a", 0, 10).unwrap();
        let b = cal.add("b", 20, 30).unwrap();
        let c = cal.add("c", 5, 5).unwrap();
        assert_eq!((a, b, c), (1, 2, 3));
        assert_eq!(cal.len(), 3);
        assert!(!cal.is_empty());
    }

    #[test]
    fn add_rejects_end_before_start_without_consuming_id() {
        let mut cal = Calendar::new();
        assert_eq!(cal.add("bad", 100, 50), Err(CalError::EndBeforeStart));
        assert!(cal.is_empty());
        // Next successful add still gets id 1 (no id was consumed by the failure).
        assert_eq!(cal.add("ok", 0, 0).unwrap(), 1);
    }

    #[test]
    fn get_and_remove_roundtrip() {
        let mut cal = Calendar::new();
        let id = cal.add("meeting", 100, 200).unwrap();
        assert_eq!(cal.get(id).map(|e| e.title.as_str()), Some("meeting"));

        let removed = cal.remove(id).unwrap();
        assert_eq!(removed.title, "meeting");
        assert!(cal.get(id).is_none());
        // Removing a missing id is a no-op returning None.
        assert_eq!(cal.remove(id), None);
        assert_eq!(cal.remove(9999), None);
    }

    #[test]
    fn events_are_sorted_by_start_then_id() {
        let mut cal = Calendar::new();
        cal.add("late", 1000, 1100).unwrap();
        cal.add("early", 0, 50).unwrap();
        // Same start time as "early" -> tie broken by id (this one is later id).
        cal.add("early-tie", 0, 10).unwrap();
        let titles: Vec<&str> = cal.events().iter().map(|e| e.title.as_str()).collect();
        assert_eq!(titles, vec!["early", "early-tie", "late"]);
    }

    #[test]
    fn events_in_returns_overlapping_window() {
        let mut cal = Calendar::new();
        cal.add("before", 0, 100).unwrap();
        cal.add("inside", 200, 300).unwrap();
        cal.add("after", 1000, 1100).unwrap();
        // Window [150, 400] overlaps only "inside".
        let hit: Vec<&str> = cal.events_in(150, 400).iter().map(|e| e.title.as_str()).collect();
        assert_eq!(hit, vec!["inside"]);
    }

    #[test]
    fn events_in_touching_boundary_counts_as_overlap() {
        let mut cal = Calendar::new();
        cal.add("touch", 100, 200).unwrap();
        // Window that touches the event's start exactly.
        let hit = cal.events_in(50, 100);
        assert_eq!(hit.len(), 1);
        // Window that touches the event's end exactly.
        let hit2 = cal.events_in(200, 250);
        assert_eq!(hit2.len(), 1);
    }

    #[test]
    fn events_in_empty_window_is_empty() {
        let mut cal = Calendar::new();
        cal.add("e", 0, 100).unwrap();
        assert!(cal.events_in(50, 49).is_empty());
    }

    #[test]
    fn overlapping_detects_busy_and_excludes_self_by_id() {
        let mut cal = Calendar::new();
        let a = cal.add("a", 0, 100).unwrap();
        cal.add("b", 50, 150).unwrap();
        cal.add("c", 200, 300).unwrap();

        // Probe by reference to an existing event: it should not list itself.
        let probe = cal.get(a).unwrap().clone();
        let busy: Vec<&str> = cal.overlapping(&probe).iter().map(|e| e.title.as_str()).collect();
        assert_eq!(busy, vec!["b"]);
    }

    #[test]
    fn overlapping_with_external_probe_lists_all_conflicts() {
        let mut cal = Calendar::new();
        cal.add("x", 0, 100).unwrap();
        cal.add("y", 90, 110).unwrap();
        cal.add("z", 500, 600).unwrap();
        // External probe (id 0 never collides with real ids that start at 1).
        let probe = Event { id: 0, title: "probe".into(), start: 95, end: 105 };
        let busy: Vec<&str> = cal.overlapping(&probe).iter().map(|e| e.title.as_str()).collect();
        assert_eq!(busy, vec!["x", "y"]);
    }

    #[test]
    fn next_after_is_strict_and_ordered() {
        let mut cal = Calendar::new();
        cal.add("at-100", 100, 150).unwrap();
        cal.add("at-200", 200, 250).unwrap();

        // Strictly after 100 -> the 200 event, not the one starting exactly at 100.
        assert_eq!(cal.next_after(100).map(|e| e.start), Some(200));
        // Before everything -> earliest.
        assert_eq!(cal.next_after(-1).map(|e| e.start), Some(100));
        // After everything -> None.
        assert_eq!(cal.next_after(10_000), None);
    }

    #[test]
    fn event_overlaps_helpers() {
        let a = Event { id: 1, title: "a".into(), start: 0, end: 10 };
        let b = Event { id: 2, title: "b".into(), start: 10, end: 20 };
        let c = Event { id: 3, title: "c".into(), start: 11, end: 20 };
        assert!(a.overlaps(&b)); // touch at 10
        assert!(!a.overlaps(&c)); // gap between 10 and 11
        assert!(a.overlaps_window(-5, 0));
        assert!(!a.overlaps_window(11, 20));
        assert!(!a.overlaps_window(5, 4)); // empty window
    }

    #[test]
    fn display_renders_error() {
        let msg = format!("{}", CalError::EndBeforeStart);
        assert!(msg.contains("before"));
    }
}
