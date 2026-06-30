//! A deterministic, in-memory process-table model for Nyx OS.
//!
//! This crate models a tree of processes without touching any real operating
//! system process. It is fully deterministic: it contains no wall-clock reads
//! and no randomness. All state is explicit, which makes it ideal for unit
//! testing schedulers, monitors, and `ps`-style tooling.
//!
//! The core type is [`ProcessTable`], a collection of [`ProcInfo`] records keyed
//! by [`Pid`]. It exposes parent/child navigation, a depth-first [`tree`](ProcessTable::tree)
//! walk, aggregate memory accounting, and a CPU-ordered view. Insertions that
//! would create a cycle in the parent graph are rejected.
//!
//! # Examples
//!
//! ```
//! use nyx_process::{Pid, ProcInfo, ProcState, ProcessTable};
//!
//! let mut table = ProcessTable::new();
//! let init = ProcInfo::new(Pid(1), Pid(0), "init", ProcState::Running);
//! let shell = ProcInfo::new(Pid(2), Pid(1), "sh", ProcState::Sleeping);
//! table.insert(init).unwrap();
//! table.insert(shell).unwrap();
//!
//! // The shell is a child of init.
//! let kids: Vec<Pid> = table.children(Pid(1)).iter().map(|p| p.pid).collect();
//! assert_eq!(kids, vec![Pid(2)]);
//!
//! // A depth-first tree walk yields each process with its depth.
//! let walk: Vec<(usize, Pid)> =
//!     table.tree(Pid(1)).into_iter().map(|(d, p)| (d, p.pid)).collect();
//! assert_eq!(walk, vec![(0, Pid(1)), (1, Pid(2))]);
//! ```

#![forbid(unsafe_code)]

use std::collections::HashMap;

/// A process identifier.
///
/// Wraps a `u32`. The kernel-reserved value `Pid(0)` is conventionally used as
/// the parent of a root/`init` process, indicating "no parent".
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Pid(pub u32);

/// The lifecycle state of a process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcState {
    /// Currently executing or runnable.
    Running,
    /// Blocked waiting for an event.
    Sleeping,
    /// Suspended (e.g. by a stop signal).
    Stopped,
    /// Terminated but not yet reaped by its parent.
    Zombie,
}

/// A single process-table entry.
#[derive(Debug, Clone, PartialEq)]
pub struct ProcInfo {
    /// This process's identifier.
    pub pid: Pid,
    /// The parent process's identifier (`Pid(0)` means "no parent").
    pub ppid: Pid,
    /// The process name / command.
    pub name: String,
    /// The current lifecycle state.
    pub state: ProcState,
    /// Recent CPU utilization as a percentage in the range `0.0..=100.0`.
    pub cpu_pct: f32,
    /// Resident memory in bytes.
    pub mem_bytes: u64,
}

impl ProcInfo {
    /// Creates a new process record with zeroed CPU and memory usage.
    ///
    /// Use the [`with_usage`](ProcInfo::with_usage) builder to set resource
    /// figures, or assign the public fields directly.
    ///
    /// # Examples
    ///
    /// ```
    /// use nyx_process::{Pid, ProcInfo, ProcState};
    /// let p = ProcInfo::new(Pid(7), Pid(1), "worker", ProcState::Running);
    /// assert_eq!(p.cpu_pct, 0.0);
    /// assert_eq!(p.mem_bytes, 0);
    /// ```
    pub fn new(pid: Pid, ppid: Pid, name: impl Into<String>, state: ProcState) -> Self {
        ProcInfo {
            pid,
            ppid,
            name: name.into(),
            state,
            cpu_pct: 0.0,
            mem_bytes: 0,
        }
    }

    /// Returns a copy of this record with the given CPU percentage and memory.
    ///
    /// `cpu_pct` is clamped into the range `0.0..=100.0`; non-finite values
    /// (`NaN`, infinities) are treated as `0.0`.
    ///
    /// # Examples
    ///
    /// ```
    /// use nyx_process::{Pid, ProcInfo, ProcState};
    /// let p = ProcInfo::new(Pid(7), Pid(1), "worker", ProcState::Running)
    ///     .with_usage(150.0, 4096);
    /// assert_eq!(p.cpu_pct, 100.0); // clamped
    /// assert_eq!(p.mem_bytes, 4096);
    /// ```
    pub fn with_usage(mut self, cpu_pct: f32, mem_bytes: u64) -> Self {
        self.cpu_pct = sanitize_cpu(cpu_pct);
        self.mem_bytes = mem_bytes;
        self
    }
}

/// Normalizes a CPU percentage into `0.0..=100.0`, mapping non-finite to `0.0`.
fn sanitize_cpu(cpu_pct: f32) -> f32 {
    if cpu_pct.is_finite() {
        cpu_pct.clamp(0.0, 100.0)
    } else {
        0.0
    }
}

/// Errors that can occur when mutating a [`ProcessTable`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TableError {
    /// A process with this [`Pid`] already exists in the table.
    DuplicatePid(Pid),
    /// Inserting this process would create a cycle in the parent graph.
    ///
    /// The contained [`Pid`] is the process whose insertion was rejected.
    WouldCycle(Pid),
    /// A process is its own parent, which is never allowed.
    SelfParent(Pid),
}

impl std::fmt::Display for TableError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TableError::DuplicatePid(pid) => write!(f, "duplicate pid {}", pid.0),
            TableError::WouldCycle(pid) => {
                write!(f, "inserting pid {} would create a parent cycle", pid.0)
            }
            TableError::SelfParent(pid) => write!(f, "pid {} cannot be its own parent", pid.0),
        }
    }
}

impl std::error::Error for TableError {}

/// An in-memory table of processes keyed by [`Pid`].
///
/// The table maintains a parent graph and guarantees it stays acyclic: an
/// [`insert`](ProcessTable::insert) that would close a cycle is rejected with
/// [`TableError::WouldCycle`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProcessTable {
    procs: HashMap<Pid, ProcInfo>,
}

impl ProcessTable {
    /// Creates an empty process table.
    pub fn new() -> Self {
        ProcessTable {
            procs: HashMap::new(),
        }
    }

    /// Returns the number of processes in the table.
    pub fn len(&self) -> usize {
        self.procs.len()
    }

    /// Returns `true` if the table contains no processes.
    pub fn is_empty(&self) -> bool {
        self.procs.is_empty()
    }

    /// Inserts a process.
    ///
    /// Returns an error if the [`Pid`] already exists ([`TableError::DuplicatePid`]),
    /// if the process names itself as its own parent ([`TableError::SelfParent`]),
    /// or if the insertion would create a cycle in the parent graph
    /// ([`TableError::WouldCycle`]). A parent that is not (yet) present in the
    /// table is allowed; this models roots whose `ppid` is `Pid(0)` as well as
    /// processes inserted before their ancestors.
    ///
    /// On error the table is left unchanged.
    pub fn insert(&mut self, info: ProcInfo) -> Result<(), TableError> {
        let pid = info.pid;
        if pid == info.ppid {
            return Err(TableError::SelfParent(pid));
        }
        if self.procs.contains_key(&pid) {
            return Err(TableError::DuplicatePid(pid));
        }
        // Walk up from the proposed parent. If we ever reach `pid`, inserting
        // `info` would close a cycle.
        if self.creates_cycle(pid, info.ppid) {
            return Err(TableError::WouldCycle(pid));
        }
        self.procs.insert(pid, info);
        Ok(())
    }

    /// Returns `true` if a process with parent `start_ppid` named `pid` as a
    /// child would create a cycle, i.e. `pid` is an ancestor of `start_ppid`.
    fn creates_cycle(&self, pid: Pid, start_ppid: Pid) -> bool {
        let mut cursor = start_ppid;
        // Bound the walk by the table size to be defensive even if some
        // invariant were ever violated; a clean table can never loop here.
        for _ in 0..=self.procs.len() {
            if cursor == pid {
                return true;
            }
            match self.procs.get(&cursor) {
                Some(parent) => cursor = parent.ppid,
                None => return false,
            }
        }
        // Reached the size bound without resolving: treat as a cycle.
        true
    }

    /// Returns the process with the given [`Pid`], if present.
    pub fn get(&self, pid: Pid) -> Option<&ProcInfo> {
        self.procs.get(&pid)
    }

    /// Removes and returns the process with the given [`Pid`], if present.
    ///
    /// Children of the removed process are left in place; their `ppid` still
    /// points at the now-absent parent (mirroring how a real kernel would
    /// re-parent or orphan them — that policy is left to the caller).
    pub fn remove(&mut self, pid: Pid) -> Option<ProcInfo> {
        self.procs.remove(&pid)
    }

    /// Returns the direct children of `pid`, sorted ascending by [`Pid`].
    ///
    /// The result is deterministic regardless of internal hash ordering. If
    /// `pid` has no children (or is absent), an empty vector is returned.
    pub fn children(&self, pid: Pid) -> Vec<&ProcInfo> {
        let mut kids: Vec<&ProcInfo> =
            self.procs.values().filter(|p| p.ppid == pid).collect();
        kids.sort_by_key(|p| p.pid);
        kids
    }

    /// Performs a depth-first walk of the subtree rooted at `root`.
    ///
    /// Returns each reachable process paired with its depth, where `root` has
    /// depth `0`, its children depth `1`, and so on. Children are visited in
    /// ascending [`Pid`] order, giving a stable, deterministic result.
    ///
    /// If `root` is not present, an empty vector is returned. The parent graph
    /// is guaranteed acyclic by [`insert`](ProcessTable::insert), but the walk
    /// additionally guards against revisiting a node so it always terminates.
    pub fn tree(&self, root: Pid) -> Vec<(usize, &ProcInfo)> {
        let mut out = Vec::new();
        if !self.procs.contains_key(&root) {
            return out;
        }
        let mut visited = std::collections::HashSet::new();
        self.walk(root, 0, &mut visited, &mut out);
        out
    }

    /// Recursive helper for [`tree`](ProcessTable::tree).
    fn walk<'a>(
        &'a self,
        pid: Pid,
        depth: usize,
        visited: &mut std::collections::HashSet<Pid>,
        out: &mut Vec<(usize, &'a ProcInfo)>,
    ) {
        if !visited.insert(pid) {
            return;
        }
        if let Some(info) = self.procs.get(&pid) {
            out.push((depth, info));
            for child in self.children(pid) {
                self.walk(child.pid, depth + 1, visited, out);
            }
        }
    }

    /// Returns the total resident memory of all processes, in bytes.
    ///
    /// The sum saturates at [`u64::MAX`] rather than overflowing.
    pub fn total_mem(&self) -> u64 {
        self.procs
            .values()
            .fold(0u64, |acc, p| acc.saturating_add(p.mem_bytes))
    }

    /// Returns all processes ordered by descending CPU usage.
    ///
    /// Ties are broken by ascending [`Pid`], so the ordering is total and
    /// deterministic. `cpu_pct` values are finite (insertion sanitizes them),
    /// so the comparison never encounters `NaN`.
    pub fn by_cpu(&self) -> Vec<&ProcInfo> {
        let mut all: Vec<&ProcInfo> = self.procs.values().collect();
        all.sort_by(|a, b| {
            b.cpu_pct
                .partial_cmp(&a.cpu_pct)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.pid.cmp(&b.pid))
        });
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proc(pid: u32, ppid: u32, name: &str) -> ProcInfo {
        ProcInfo::new(Pid(pid), Pid(ppid), name, ProcState::Running)
    }

    fn build_basic() -> ProcessTable {
        // init(1) -> sh(2) -> { editor(3), build(4) }; also daemon(5) under init.
        let mut t = ProcessTable::new();
        t.insert(proc(1, 0, "init")).unwrap();
        t.insert(proc(2, 1, "sh")).unwrap();
        t.insert(proc(3, 2, "editor")).unwrap();
        t.insert(proc(4, 2, "build")).unwrap();
        t.insert(proc(5, 1, "daemon")).unwrap();
        t
    }

    #[test]
    fn insert_get_and_remove() {
        let mut t = ProcessTable::new();
        assert!(t.is_empty());
        t.insert(proc(1, 0, "init")).unwrap();
        assert_eq!(t.len(), 1);
        assert_eq!(t.get(Pid(1)).map(|p| p.name.as_str()), Some("init"));
        assert_eq!(t.get(Pid(99)), None);

        let removed = t.remove(Pid(1)).unwrap();
        assert_eq!(removed.name, "init");
        assert!(t.is_empty());
        assert_eq!(t.remove(Pid(1)), None);
    }

    #[test]
    fn duplicate_pid_is_rejected_and_table_unchanged() {
        let mut t = ProcessTable::new();
        t.insert(proc(1, 0, "init")).unwrap();
        let err = t.insert(proc(1, 0, "other")).unwrap_err();
        assert_eq!(err, TableError::DuplicatePid(Pid(1)));
        // Original entry must survive.
        assert_eq!(t.get(Pid(1)).map(|p| p.name.as_str()), Some("init"));
        assert_eq!(t.len(), 1);
    }

    #[test]
    fn self_parent_is_rejected() {
        let mut t = ProcessTable::new();
        let err = t.insert(proc(7, 7, "loop")).unwrap_err();
        assert_eq!(err, TableError::SelfParent(Pid(7)));
        assert!(t.is_empty());
    }

    #[test]
    fn cycle_in_parent_graph_is_detected() {
        // 1 -> 2 -> 3 exist; inserting 1 again is a dup, but build a fresh
        // scenario where a new node would close a cycle back onto an ancestor.
        let mut t = ProcessTable::new();
        t.insert(proc(1, 2, "a")).unwrap(); // parent 2 not present yet: allowed
        t.insert(proc(2, 3, "b")).unwrap(); // parent 3 not present yet: allowed
        // Now insert 3 with parent 1 -> chain 3->1->2->3 would cycle.
        let err = t.insert(proc(3, 1, "c")).unwrap_err();
        assert_eq!(err, TableError::WouldCycle(Pid(3)));
        assert_eq!(t.len(), 2);
    }

    #[test]
    fn children_are_sorted_and_filtered() {
        let t = build_basic();
        let kids: Vec<Pid> = t.children(Pid(2)).iter().map(|p| p.pid).collect();
        assert_eq!(kids, vec![Pid(3), Pid(4)]);

        let init_kids: Vec<Pid> = t.children(Pid(1)).iter().map(|p| p.pid).collect();
        assert_eq!(init_kids, vec![Pid(2), Pid(5)]);

        // Leaf and absent pids yield nothing.
        assert!(t.children(Pid(3)).is_empty());
        assert!(t.children(Pid(123)).is_empty());
    }

    #[test]
    fn tree_is_depth_first_with_depths() {
        let t = build_basic();
        let walk: Vec<(usize, Pid)> =
            t.tree(Pid(1)).into_iter().map(|(d, p)| (d, p.pid)).collect();
        assert_eq!(
            walk,
            vec![
                (0, Pid(1)),
                (1, Pid(2)),
                (2, Pid(3)),
                (2, Pid(4)),
                (1, Pid(5)),
            ]
        );

        // Subtree from an interior node.
        let sub: Vec<(usize, Pid)> =
            t.tree(Pid(2)).into_iter().map(|(d, p)| (d, p.pid)).collect();
        assert_eq!(sub, vec![(0, Pid(2)), (1, Pid(3)), (1, Pid(4))]);

        // Absent root yields empty.
        assert!(t.tree(Pid(999)).is_empty());
    }

    #[test]
    fn total_mem_sums_and_saturates() {
        let mut t = ProcessTable::new();
        t.insert(proc(1, 0, "a").with_usage(0.0, 1000)).unwrap();
        t.insert(proc(2, 1, "b").with_usage(0.0, 2500)).unwrap();
        assert_eq!(t.total_mem(), 3500);

        // Saturating behavior: two near-max values do not overflow.
        let mut big = ProcessTable::new();
        big.insert(proc(1, 0, "x").with_usage(0.0, u64::MAX)).unwrap();
        big.insert(proc(2, 1, "y").with_usage(0.0, 10)).unwrap();
        assert_eq!(big.total_mem(), u64::MAX);
    }

    #[test]
    fn by_cpu_sorts_desc_with_pid_tiebreak() {
        let mut t = ProcessTable::new();
        t.insert(proc(1, 0, "a").with_usage(10.0, 0)).unwrap();
        t.insert(proc(2, 1, "b").with_usage(90.0, 0)).unwrap();
        t.insert(proc(3, 1, "c").with_usage(50.0, 0)).unwrap();
        t.insert(proc(4, 1, "d").with_usage(50.0, 0)).unwrap(); // tie with 3
        let order: Vec<Pid> = t.by_cpu().iter().map(|p| p.pid).collect();
        // 90 first, then the 50 tie broken by pid (3 before 4), then 10.
        assert_eq!(order, vec![Pid(2), Pid(3), Pid(4), Pid(1)]);
    }

    #[test]
    fn with_usage_clamps_and_sanitizes_cpu() {
        let over = proc(1, 0, "a").with_usage(250.0, 0);
        assert_eq!(over.cpu_pct, 100.0);

        let under = proc(2, 1, "b").with_usage(-5.0, 0);
        assert_eq!(under.cpu_pct, 0.0);

        let nan = proc(3, 1, "c").with_usage(f32::NAN, 0);
        assert_eq!(nan.cpu_pct, 0.0);

        let inf = proc(4, 1, "d").with_usage(f32::INFINITY, 0);
        assert_eq!(inf.cpu_pct, 0.0);
    }

    #[test]
    fn error_display_messages() {
        assert_eq!(
            TableError::DuplicatePid(Pid(3)).to_string(),
            "duplicate pid 3"
        );
        assert_eq!(
            TableError::WouldCycle(Pid(4)).to_string(),
            "inserting pid 4 would create a parent cycle"
        );
        assert_eq!(
            TableError::SelfParent(Pid(5)).to_string(),
            "pid 5 cannot be its own parent"
        );
    }

    #[test]
    fn states_and_records_compare_by_value() {
        let a = ProcInfo::new(Pid(1), Pid(0), "init", ProcState::Sleeping);
        let b = ProcInfo::new(Pid(1), Pid(0), "init", ProcState::Sleeping);
        assert_eq!(a, b);
        assert_ne!(ProcState::Running, ProcState::Zombie);

        // Clone equality for the whole table.
        let t = build_basic();
        assert_eq!(t.clone(), t);
    }
}
