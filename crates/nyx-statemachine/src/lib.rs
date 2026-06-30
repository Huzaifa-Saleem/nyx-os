//! A deterministic, generic finite state machine (FSM) built on `std` only.
//!
//! A [`Machine`] is created from an initial state, then populated with
//! transitions. Each transition maps a `(from-state, event)` pair to a
//! `to-state`. Firing an event looks up the transition that matches the
//! current state and the event, advances to the target state, and records the
//! visited state in the machine's history.
//!
//! The machine is fully deterministic: it reads no wall-clock time and uses no
//! randomness. Identical sequences of operations always yield identical
//! results. Invalid input (an event with no matching transition) returns an
//! [`FsmError`] instead of panicking.
//!
//! # Example
//!
//! ```
//! use nyx_statemachine::{Machine, FsmError};
//!
//! // A tiny turnstile: Locked --coin--> Unlocked --push--> Locked.
//! #[derive(Clone, PartialEq, Eq, Debug)]
//! enum State { Locked, Unlocked }
//! #[derive(Clone, PartialEq, Eq, Debug)]
//! enum Event { Coin, Push }
//!
//! let mut m = Machine::new(State::Locked);
//! m.add_transition(State::Locked, Event::Coin, State::Unlocked);
//! m.add_transition(State::Unlocked, Event::Push, State::Locked);
//!
//! assert!(m.can_fire(&Event::Coin));
//! assert_eq!(m.fire(&Event::Coin), Ok(&State::Unlocked));
//! assert_eq!(m.fire(&Event::Coin), Err(FsmError::NoTransition));
//! assert_eq!(m.fire(&Event::Push), Ok(&State::Locked));
//!
//! // History records the initial state plus every state entered via `fire`.
//! assert_eq!(m.history(), &[State::Locked, State::Unlocked, State::Locked]);
//! ```

#![forbid(unsafe_code)]

/// Errors that can occur while operating a [`Machine`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FsmError {
    /// No transition is defined for the current state and the supplied event.
    NoTransition,
}

impl std::fmt::Display for FsmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FsmError::NoTransition => {
                write!(f, "no transition matches the current state and event")
            }
        }
    }
}

impl std::error::Error for FsmError {}

/// A single transition rule: from `from` on `event`, move to `to`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Transition<S, E> {
    from: S,
    event: E,
    to: S,
}

/// A deterministic, generic finite state machine.
///
/// `S` is the state type and `E` is the event type. Both must be [`Eq`] (to
/// match transitions) and [`Clone`] (so the machine can store and return owned
/// states).
///
/// The first matching transition (in insertion order) is used when firing an
/// event, so adding the same `(from, event)` pair twice keeps the earlier
/// target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Machine<S, E>
where
    S: Eq + Clone,
    E: Eq + Clone,
{
    initial: S,
    current: S,
    transitions: Vec<Transition<S, E>>,
    history: Vec<S>,
}

impl<S, E> Machine<S, E>
where
    S: Eq + Clone,
    E: Eq + Clone,
{
    /// Creates a new machine in `initial`, with that state recorded as the
    /// first entry of its history.
    pub fn new(initial: S) -> Self {
        Machine {
            current: initial.clone(),
            history: vec![initial.clone()],
            initial,
            transitions: Vec::new(),
        }
    }

    /// Adds a transition: when in `from` and `event` is fired, move to `to`.
    ///
    /// Transitions are matched in insertion order; the first match wins.
    pub fn add_transition(&mut self, from: S, event: E, to: S) {
        self.transitions.push(Transition { from, event, to });
    }

    /// Returns the current state.
    pub fn state(&self) -> &S {
        &self.current
    }

    /// Returns the transition that matches the current state and `event`, if
    /// any.
    fn matching(&self, event: &E) -> Option<&Transition<S, E>> {
        self.transitions
            .iter()
            .find(|t| t.from == self.current && &t.event == event)
    }

    /// Returns `true` if `event` would trigger a transition from the current
    /// state.
    pub fn can_fire(&self, event: &E) -> bool {
        self.matching(event).is_some()
    }

    /// Fires `event`, advancing to the target state and appending it to the
    /// history.
    ///
    /// Returns a reference to the new current state on success, or
    /// [`FsmError::NoTransition`] if no transition matches. On error the
    /// machine is left unchanged.
    pub fn fire(&mut self, event: &E) -> Result<&S, FsmError> {
        let next = self.matching(event).map(|t| t.to.clone());
        match next {
            Some(to) => {
                self.current = to.clone();
                self.history.push(to);
                Ok(&self.current)
            }
            None => Err(FsmError::NoTransition),
        }
    }

    /// Returns the full history of states, starting with the initial state and
    /// followed by every state entered via [`fire`](Machine::fire).
    pub fn history(&self) -> &[S] {
        &self.history
    }

    /// Resets the machine to its initial state and clears the history back to
    /// just that initial state. Transitions are preserved.
    pub fn reset(&mut self) {
        self.current = self.initial.clone();
        self.history.clear();
        self.history.push(self.initial.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, PartialEq, Eq, Debug)]
    enum State {
        Locked,
        Unlocked,
    }

    #[derive(Clone, PartialEq, Eq, Debug)]
    enum Event {
        Coin,
        Push,
    }

    fn turnstile() -> Machine<State, Event> {
        let mut m = Machine::new(State::Locked);
        m.add_transition(State::Locked, Event::Coin, State::Unlocked);
        m.add_transition(State::Unlocked, Event::Push, State::Locked);
        m
    }

    #[test]
    fn starts_in_initial_state_with_history() {
        let m = turnstile();
        assert_eq!(m.state(), &State::Locked);
        assert_eq!(m.history(), &[State::Locked]);
    }

    #[test]
    fn can_fire_reflects_available_transitions() {
        let m = turnstile();
        assert!(m.can_fire(&Event::Coin));
        assert!(!m.can_fire(&Event::Push));
    }

    #[test]
    fn fire_advances_and_returns_new_state() {
        let mut m = turnstile();
        assert_eq!(m.fire(&Event::Coin), Ok(&State::Unlocked));
        assert_eq!(m.state(), &State::Unlocked);
    }

    #[test]
    fn fire_records_history_in_order() {
        let mut m = turnstile();
        m.fire(&Event::Coin).unwrap();
        m.fire(&Event::Push).unwrap();
        m.fire(&Event::Coin).unwrap();
        assert_eq!(
            m.history(),
            &[State::Locked, State::Unlocked, State::Locked, State::Unlocked]
        );
    }

    #[test]
    fn fire_without_transition_errors_and_leaves_state_unchanged() {
        let mut m = turnstile();
        // Push is not valid while Locked.
        assert_eq!(m.fire(&Event::Push), Err(FsmError::NoTransition));
        assert_eq!(m.state(), &State::Locked);
        // History is unchanged on error.
        assert_eq!(m.history(), &[State::Locked]);
    }

    #[test]
    fn reset_returns_to_initial_and_clears_history() {
        let mut m = turnstile();
        m.fire(&Event::Coin).unwrap();
        m.fire(&Event::Push).unwrap();
        assert_eq!(m.history().len(), 3);
        m.reset();
        assert_eq!(m.state(), &State::Locked);
        assert_eq!(m.history(), &[State::Locked]);
        // Transitions are preserved after reset.
        assert!(m.can_fire(&Event::Coin));
    }

    #[test]
    fn first_matching_transition_wins() {
        let mut m = Machine::new(0u8);
        m.add_transition(0u8, 'a', 1u8);
        // Duplicate (from, event) pair should be ignored in favour of the first.
        m.add_transition(0u8, 'a', 2u8);
        assert_eq!(m.fire(&'a'), Ok(&1u8));
    }

    #[test]
    fn unknown_event_is_rejected() {
        let mut m = turnstile();
        // No transitions on a third, never-registered event variant: emulate by
        // exhausting a state with no outgoing edge for the given event.
        m.fire(&Event::Coin).unwrap(); // now Unlocked
        assert_eq!(m.fire(&Event::Coin), Err(FsmError::NoTransition));
        assert_eq!(m.state(), &State::Unlocked);
    }

    #[test]
    fn deterministic_repeated_runs_match() {
        let run = || {
            let mut m = turnstile();
            let _ = m.fire(&Event::Coin);
            let _ = m.fire(&Event::Push);
            m.history().to_vec()
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn error_display_is_human_readable() {
        let e = FsmError::NoTransition;
        assert_eq!(
            e.to_string(),
            "no transition matches the current state and event"
        );
    }

    #[test]
    fn works_with_string_states_and_events() {
        let mut m = Machine::new(String::from("idle"));
        m.add_transition(
            String::from("idle"),
            String::from("start"),
            String::from("running"),
        );
        m.add_transition(
            String::from("running"),
            String::from("stop"),
            String::from("idle"),
        );
        assert_eq!(m.fire(&String::from("start")), Ok(&String::from("running")));
        assert_eq!(m.fire(&String::from("stop")), Ok(&String::from("idle")));
        assert_eq!(m.history().len(), 3);
    }
}
