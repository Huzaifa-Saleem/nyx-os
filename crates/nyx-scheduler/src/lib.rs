//! A deterministic, explicit-time task scheduler for Nyx OS.
//!
//! Time is never read from a real clock: every query takes an explicit `now`
//! tick (an opaque `u64` chosen by the caller — e.g. milliseconds, frames, or
//! logical ticks). This makes the scheduler fully reproducible and trivial to
//! test.
//!
//! Tasks carry a [`String`] label and a [`Schedule`]:
//! - [`Schedule::At`] fires exactly once at a given tick.
//! - [`Schedule::Every`] fires repeatedly on a fixed interval, and when run it
//!   "catches up" past any missed intervals so its next fire is always strictly
//!   in the future of `now`.
//!
//! # Example
//!
//! ```
//! use nyx_scheduler::{Scheduler, Schedule};
//!
//! let mut sched = Scheduler::new();
//! let once = sched.add("boot".to_string(), Schedule::At(10));
//! let tick = sched.add("heartbeat".to_string(), Schedule::every(5, 5));
//!
//! // Nothing is due before tick 5.
//! assert_eq!(sched.due(4), Vec::new());
//!
//! // At tick 12 both the one-shot (due at 10) and the recurring (due at 5)
//! // tasks fire, in time order (5 before 10).
//! let fired = sched.run_due(12);
//! assert_eq!(fired, vec![tick, once]);
//!
//! // The one-shot is gone; the recurring task caught up past 5 and 10 and is
//! // now scheduled for 15 (the first multiple of 5 strictly after 12).
//! assert_eq!(sched.next_wakeup(), Some(15));
//! ```

#![forbid(unsafe_code)]

use std::collections::HashMap;

/// A unique identifier for a scheduled task.
///
/// Ids are assigned by a [`Scheduler`] from an internal monotonic counter and
/// are never reused within the lifetime of that scheduler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TaskId(pub u64);

/// When a task should fire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Schedule {
    /// Fire exactly once at the given tick, then never again.
    At(u64),
    /// Fire repeatedly every `interval` ticks. `next` is the tick of the next
    /// scheduled fire.
    ///
    /// Prefer constructing with [`Schedule::every`], which validates the
    /// interval, over building this variant directly.
    Every {
        /// The gap between consecutive fires, in ticks. Must be non-zero.
        interval: u64,
        /// The tick at which the next fire is due.
        next: u64,
    },
}

impl Schedule {
    /// Build a recurring schedule with the given non-zero `interval` and first
    /// fire tick `first`.
    ///
    /// Returns `None` if `interval` is zero (an interval of zero can never
    /// advance and would loop forever).
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_scheduler::Schedule;
    /// assert!(Schedule::every_checked(0, 5).is_none());
    /// assert_eq!(
    ///     Schedule::every_checked(5, 10),
    ///     Some(Schedule::Every { interval: 5, next: 10 }),
    /// );
    /// ```
    pub fn every_checked(interval: u64, first: u64) -> Option<Schedule> {
        if interval == 0 {
            None
        } else {
            Some(Schedule::Every {
                interval,
                next: first,
            })
        }
    }

    /// Build a recurring schedule, clamping a zero `interval` up to `1`.
    ///
    /// This is a convenience for call sites that statically know the interval is
    /// sensible; use [`Schedule::every_checked`] when the interval comes from
    /// untrusted runtime data.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_scheduler::Schedule;
    /// assert_eq!(
    ///     Schedule::every(5, 10),
    ///     Schedule::Every { interval: 5, next: 10 },
    /// );
    /// // A zero interval is clamped to 1 rather than panicking.
    /// assert_eq!(
    ///     Schedule::every(0, 10),
    ///     Schedule::Every { interval: 1, next: 10 },
    /// );
    /// ```
    pub fn every(interval: u64, first: u64) -> Schedule {
        Schedule::Every {
            interval: interval.max(1),
            next: first,
        }
    }

    /// The next tick at which this schedule will fire.
    fn fire_tick(&self) -> u64 {
        match self {
            Schedule::At(t) => *t,
            Schedule::Every { next, .. } => *next,
        }
    }
}

/// A task tracked by the [`Scheduler`]: a human-readable label plus its
/// [`Schedule`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    /// The id assigned to this task.
    pub id: TaskId,
    /// A human-readable label describing the task.
    pub label: String,
    /// When the task fires.
    pub schedule: Schedule,
}

/// A deterministic scheduler over an explicit `u64` time axis.
///
/// All time enters through `now` parameters; the scheduler never reads a real
/// clock, so identical call sequences always produce identical results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scheduler {
    tasks: HashMap<TaskId, Task>,
    next_id: u64,
}

impl Scheduler {
    /// Create an empty scheduler.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_scheduler::Scheduler;
    /// let sched = Scheduler::new();
    /// assert_eq!(sched.len(), 0);
    /// assert!(sched.is_empty());
    /// ```
    pub fn new() -> Scheduler {
        Scheduler {
            tasks: HashMap::new(),
            next_id: 0,
        }
    }

    /// Add a task with the given `label` and `schedule`, returning its new id.
    ///
    /// Ids are drawn from an internal monotonic counter, so each call returns a
    /// distinct [`TaskId`].
    pub fn add(&mut self, label: String, schedule: Schedule) -> TaskId {
        let id = TaskId(self.next_id);
        self.next_id += 1;
        self.tasks.insert(
            id,
            Task {
                id,
                label,
                schedule,
            },
        );
        id
    }

    /// Remove the task with the given `id`, returning it if it existed.
    ///
    /// Returns `None` if no such task is present (already cancelled, already
    /// fired-and-expired, or never added).
    pub fn cancel(&mut self, id: TaskId) -> Option<Task> {
        self.tasks.remove(&id)
    }

    /// Look up a task by id without removing it.
    pub fn get(&self, id: TaskId) -> Option<&Task> {
        self.tasks.get(&id)
    }

    /// The number of tasks currently tracked.
    pub fn len(&self) -> usize {
        self.tasks.len()
    }

    /// Whether the scheduler currently tracks no tasks.
    pub fn is_empty(&self) -> bool {
        self.tasks.is_empty()
    }

    /// The earliest tick at which any task will fire, or `None` if there are no
    /// tasks.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_scheduler::{Scheduler, Schedule};
    /// let mut sched = Scheduler::new();
    /// assert_eq!(sched.next_wakeup(), None);
    /// sched.add("a".to_string(), Schedule::At(30));
    /// sched.add("b".to_string(), Schedule::At(10));
    /// assert_eq!(sched.next_wakeup(), Some(10));
    /// ```
    pub fn next_wakeup(&self) -> Option<u64> {
        self.tasks.values().map(|t| t.schedule.fire_tick()).min()
    }

    /// All task ids that are due at `now` (fire tick `<= now`), ordered by fire
    /// tick ascending. Ties are broken by ascending [`TaskId`] so the result is
    /// fully deterministic.
    ///
    /// This is a read-only query: it does not mutate or reschedule anything.
    pub fn due(&self, now: u64) -> Vec<TaskId> {
        let mut due: Vec<(u64, TaskId)> = self
            .tasks
            .values()
            .filter(|t| t.schedule.fire_tick() <= now)
            .map(|t| (t.schedule.fire_tick(), t.id))
            .collect();
        due.sort_unstable();
        due.into_iter().map(|(_, id)| id).collect()
    }

    /// Fire all tasks due at `now`, returning their ids in fire-tick order
    /// (ties broken by id), and reschedule recurring tasks.
    ///
    /// Side effects:
    /// - [`Schedule::At`] tasks are removed after firing (one-shot).
    /// - [`Schedule::Every`] tasks are advanced so their `next` fire tick is the
    ///   smallest multiple-step strictly greater than `now`, catching up past
    ///   any missed intervals. Each missed interval still counts as exactly one
    ///   fire in the returned list (it is not duplicated).
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_scheduler::{Scheduler, Schedule};
    /// let mut sched = Scheduler::new();
    /// let id = sched.add("tick".to_string(), Schedule::every(10, 0));
    /// // now = 25 skips fires at 0, 10, 20; reports one fire, reschedules to 30.
    /// assert_eq!(sched.run_due(25), vec![id]);
    /// assert_eq!(sched.next_wakeup(), Some(30));
    /// ```
    pub fn run_due(&mut self, now: u64) -> Vec<TaskId> {
        let fired = self.due(now);

        for id in &fired {
            // The task is guaranteed present: `due` derived it from `self.tasks`
            // and we have not mutated the map yet within this loop.
            if let Some(task) = self.tasks.get_mut(id) {
                match &mut task.schedule {
                    Schedule::At(_) => {
                        // Mark for removal below; handled after the loop to keep
                        // borrow scopes simple.
                    }
                    Schedule::Every { interval, next } => {
                        *next = advance_past(*next, *interval, now);
                    }
                }
            }
        }

        // Remove fired one-shots.
        for id in &fired {
            let remove = matches!(
                self.tasks.get(id).map(|t| &t.schedule),
                Some(Schedule::At(_))
            );
            if remove {
                self.tasks.remove(id);
            }
        }

        fired
    }
}

impl Default for Scheduler {
    fn default() -> Scheduler {
        Scheduler::new()
    }
}

/// Advance `next` by whole `interval` steps until it is strictly greater than
/// `now`. `interval` is assumed non-zero (the public constructors guarantee
/// this); a defensive guard treats a zero interval as a single `now + 1` step.
fn advance_past(next: u64, interval: u64, now: u64) -> u64 {
    if interval == 0 {
        return now.saturating_add(1);
    }
    if next > now {
        return next;
    }
    // Number of whole intervals from `next` to reach just past `now`.
    // steps = floor((now - next) / interval) + 1
    let gap = now - next;
    let steps = gap / interval + 1;
    next.saturating_add(steps.saturating_mul(interval))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_assigns_monotonic_ids() {
        let mut sched = Scheduler::new();
        let a = sched.add("a".to_string(), Schedule::At(1));
        let b = sched.add("b".to_string(), Schedule::At(2));
        let c = sched.add("c".to_string(), Schedule::At(3));
        assert_eq!(a, TaskId(0));
        assert_eq!(b, TaskId(1));
        assert_eq!(c, TaskId(2));
        assert_eq!(sched.len(), 3);
    }

    #[test]
    fn due_is_empty_before_any_fire_tick() {
        let mut sched = Scheduler::new();
        sched.add("late".to_string(), Schedule::At(100));
        assert_eq!(sched.due(0), Vec::new());
        assert_eq!(sched.due(99), Vec::new());
        // Boundary: equal tick is due.
        assert_eq!(sched.due(100), vec![TaskId(0)]);
    }

    #[test]
    fn due_orders_by_fire_tick_then_id() {
        let mut sched = Scheduler::new();
        let later = sched.add("later".to_string(), Schedule::At(30));
        let early = sched.add("early".to_string(), Schedule::At(10));
        let mid_a = sched.add("mid_a".to_string(), Schedule::At(20));
        let mid_b = sched.add("mid_b".to_string(), Schedule::At(20));
        // At tick 25 only early and the two mids are due, in time order;
        // the equal-tick mids tie-break by ascending id.
        assert_eq!(sched.due(25), vec![early, mid_a, mid_b]);
        // At tick 30 everything is due.
        assert_eq!(sched.due(30), vec![early, mid_a, mid_b, later]);
    }

    #[test]
    fn run_due_removes_one_shots() {
        let mut sched = Scheduler::new();
        let id = sched.add("once".to_string(), Schedule::At(5));
        assert_eq!(sched.run_due(5), vec![id]);
        // Gone now: not due, not present.
        assert_eq!(sched.due(100), Vec::new());
        assert_eq!(sched.get(id), None);
        assert!(sched.is_empty());
    }

    #[test]
    fn run_due_reschedules_recurring_to_next_future_tick() {
        let mut sched = Scheduler::new();
        let id = sched.add("tick".to_string(), Schedule::every(5, 5));
        assert_eq!(sched.run_due(5), vec![id]);
        // Fired at 5, next is strictly after 5 -> 10.
        match &sched.get(id).unwrap().schedule {
            Schedule::Every { interval, next } => {
                assert_eq!(*interval, 5);
                assert_eq!(*next, 10);
            }
            other => panic!("expected Every, got {other:?}"),
        }
        assert_eq!(sched.next_wakeup(), Some(10));
    }

    #[test]
    fn run_due_catches_up_past_missed_intervals_without_duplicating() {
        let mut sched = Scheduler::new();
        let id = sched.add("hb".to_string(), Schedule::every(10, 0));
        // now = 25 covers fires at 0, 10, 20 but reports the task exactly once.
        let fired = sched.run_due(25);
        assert_eq!(fired, vec![id]);
        // Next strictly-future multiple-step is 30.
        assert_eq!(sched.next_wakeup(), Some(30));
        // Running again before 30 fires nothing.
        assert_eq!(sched.run_due(29), Vec::new());
        // At 30 it fires again and reschedules to 40.
        assert_eq!(sched.run_due(30), vec![id]);
        assert_eq!(sched.next_wakeup(), Some(40));
    }

    #[test]
    fn run_due_mixes_one_shot_and_recurring_in_order() {
        let mut sched = Scheduler::new();
        let once = sched.add("boot".to_string(), Schedule::At(10));
        let tick = sched.add("hb".to_string(), Schedule::every(5, 5));
        // Recurring (5) sorts before one-shot (10).
        let fired = sched.run_due(12);
        assert_eq!(fired, vec![tick, once]);
        // One-shot removed; recurring caught up past 5 and 10 -> 15.
        assert_eq!(sched.get(once), None);
        assert_eq!(sched.next_wakeup(), Some(15));
    }

    #[test]
    fn cancel_removes_and_returns_task() {
        let mut sched = Scheduler::new();
        let id = sched.add("doomed".to_string(), Schedule::At(7));
        let removed = sched.cancel(id).unwrap();
        assert_eq!(removed.label, "doomed");
        assert_eq!(removed.schedule, Schedule::At(7));
        // Second cancel is a no-op returning None.
        assert_eq!(sched.cancel(id), None);
        assert_eq!(sched.next_wakeup(), None);
    }

    #[test]
    fn every_checked_rejects_zero_interval() {
        assert_eq!(Schedule::every_checked(0, 5), None);
        assert_eq!(
            Schedule::every_checked(3, 5),
            Some(Schedule::Every {
                interval: 3,
                next: 5
            })
        );
    }

    #[test]
    fn every_clamps_zero_interval_to_one() {
        assert_eq!(
            Schedule::every(0, 9),
            Schedule::Every {
                interval: 1,
                next: 9
            }
        );
    }

    #[test]
    fn zero_interval_does_not_loop_forever_in_run_due() {
        // Defensive: even if an Every with interval 0 is constructed directly,
        // run_due must terminate and advance past `now`.
        let mut sched = Scheduler::new();
        let id = sched.add(
            "bad".to_string(),
            Schedule::Every {
                interval: 0,
                next: 0,
            },
        );
        assert_eq!(sched.run_due(5), vec![id]);
        // Advanced to now + 1 = 6.
        assert_eq!(sched.next_wakeup(), Some(6));
    }

    #[test]
    fn next_wakeup_tracks_minimum_across_kinds() {
        let mut sched = Scheduler::new();
        assert_eq!(sched.next_wakeup(), None);
        sched.add("a".to_string(), Schedule::At(50));
        sched.add("b".to_string(), Schedule::every(4, 8));
        sched.add("c".to_string(), Schedule::At(8));
        assert_eq!(sched.next_wakeup(), Some(8));
    }

    #[test]
    fn advance_past_handles_exact_and_offset_boundaries() {
        // Exactly on a multiple: now == next.
        assert_eq!(advance_past(10, 5, 10), 15);
        // now strictly between multiples.
        assert_eq!(advance_past(0, 10, 25), 30);
        // next already in the future: unchanged.
        assert_eq!(advance_past(100, 10, 25), 100);
        // Single step when now == next and gap zero.
        assert_eq!(advance_past(0, 7, 0), 7);
    }

    #[test]
    fn run_due_is_deterministic_across_identical_runs() {
        let build = || {
            let mut s = Scheduler::new();
            s.add("x".to_string(), Schedule::every(3, 0));
            s.add("y".to_string(), Schedule::At(4));
            s.add("z".to_string(), Schedule::At(2));
            s
        };
        let mut a = build();
        let mut b = build();
        assert_eq!(a.run_due(5), b.run_due(5));
        assert_eq!(a.next_wakeup(), b.next_wakeup());
        assert_eq!(a, b);
    }
}
