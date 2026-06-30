//! A deterministic directed graph with `usize` node ids.
//!
//! `nyx-graph` provides a small, dependency-free directed graph suitable for
//! operating-system bookkeeping (dependency resolution, scheduling, reachability).
//! Node ids are dense `usize` values handed out by [`Graph::add_node`]. All
//! traversals produce deterministic ordering: neighbors are visited in the order
//! their edges were inserted, so repeated runs over the same construction yield
//! identical results. The library contains no wall-clock or random behaviour.
//!
//! # Example
//!
//! ```
//! use nyx_graph::Graph;
//!
//! let mut g = Graph::new();
//! let a = g.add_node();
//! let b = g.add_node();
//! let c = g.add_node();
//!
//! g.add_edge(a, b).unwrap();
//! g.add_edge(b, c).unwrap();
//!
//! assert_eq!(g.bfs(a), vec![a, b, c]);
//! assert_eq!(g.shortest_path(a, c), Some(vec![a, b, c]));
//! assert_eq!(g.topological_sort().unwrap(), vec![a, b, c]);
//! assert!(!g.has_cycle());
//! ```
#![forbid(unsafe_code)]

use std::collections::VecDeque;

/// Errors produced by fallible [`Graph`] operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GraphError {
    /// A node id was supplied that does not exist in the graph.
    ///
    /// The contained value is the offending id.
    InvalidNode(usize),
    /// A topological sort was requested on a graph that contains a cycle.
    CycleDetected,
}

impl std::fmt::Display for GraphError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GraphError::InvalidNode(id) => write!(f, "invalid node id: {id}"),
            GraphError::CycleDetected => write!(f, "cycle detected"),
        }
    }
}

impl std::error::Error for GraphError {}

/// A directed graph over dense `usize` node ids.
///
/// Nodes are created with [`Graph::add_node`], which returns the new id.
/// Edges are directed: [`Graph::add_edge`] adds an edge `u -> v`. Adjacency is
/// stored in insertion order, making every traversal deterministic.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Graph {
    /// `adjacency[u]` holds the out-neighbors of node `u` in insertion order.
    adjacency: Vec<Vec<usize>>,
    /// Total number of directed edges.
    edges: usize,
}

impl Graph {
    /// Creates a new empty graph.
    ///
    /// # Example
    ///
    /// ```
    /// use nyx_graph::Graph;
    /// let g = Graph::new();
    /// assert_eq!(g.node_count(), 0);
    /// ```
    pub fn new() -> Self {
        Graph {
            adjacency: Vec::new(),
            edges: 0,
        }
    }

    /// Creates a new node and returns its id.
    ///
    /// Ids are assigned densely starting from `0`.
    pub fn add_node(&mut self) -> usize {
        let id = self.adjacency.len();
        self.adjacency.push(Vec::new());
        id
    }

    /// Returns `true` if `id` refers to an existing node.
    pub fn contains_node(&self, id: usize) -> bool {
        id < self.adjacency.len()
    }

    /// Adds a directed edge `u -> v`.
    ///
    /// Returns [`GraphError::InvalidNode`] if either endpoint does not exist.
    /// Duplicate edges are permitted and recorded; this preserves multigraph
    /// semantics and keeps the operation total over valid ids.
    pub fn add_edge(&mut self, u: usize, v: usize) -> Result<(), GraphError> {
        if !self.contains_node(u) {
            return Err(GraphError::InvalidNode(u));
        }
        if !self.contains_node(v) {
            return Err(GraphError::InvalidNode(v));
        }
        self.adjacency[u].push(v);
        self.edges += 1;
        Ok(())
    }

    /// Returns the out-neighbors of `u` in edge-insertion order.
    ///
    /// Returns an empty slice if `u` does not exist or has no out-edges.
    pub fn neighbors(&self, u: usize) -> &[usize] {
        match self.adjacency.get(u) {
            Some(list) => list,
            None => &[],
        }
    }

    /// Returns the number of nodes in the graph.
    pub fn node_count(&self) -> usize {
        self.adjacency.len()
    }

    /// Returns the number of directed edges in the graph.
    pub fn edge_count(&self) -> usize {
        self.edges
    }

    /// Returns nodes reachable from `start` in breadth-first order.
    ///
    /// `start` is always the first element. Returns an empty vector if `start`
    /// does not exist. Neighbors are explored in insertion order.
    pub fn bfs(&self, start: usize) -> Vec<usize> {
        if !self.contains_node(start) {
            return Vec::new();
        }
        let mut visited = vec![false; self.adjacency.len()];
        let mut order = Vec::new();
        let mut queue = VecDeque::new();

        visited[start] = true;
        queue.push_back(start);

        while let Some(node) = queue.pop_front() {
            order.push(node);
            for &next in &self.adjacency[node] {
                if !visited[next] {
                    visited[next] = true;
                    queue.push_back(next);
                }
            }
        }
        order
    }

    /// Returns nodes reachable from `start` in depth-first (pre-order).
    ///
    /// `start` is always the first element. Returns an empty vector if `start`
    /// does not exist. Neighbors are explored in insertion order. The traversal
    /// is iterative, so deep graphs do not overflow the call stack.
    pub fn dfs(&self, start: usize) -> Vec<usize> {
        if !self.contains_node(start) {
            return Vec::new();
        }
        let mut visited = vec![false; self.adjacency.len()];
        let mut order = Vec::new();
        let mut stack = vec![start];

        while let Some(node) = stack.pop() {
            if visited[node] {
                continue;
            }
            visited[node] = true;
            order.push(node);
            // Push neighbors in reverse so insertion order is honored on pop.
            for &next in self.adjacency[node].iter().rev() {
                if !visited[next] {
                    stack.push(next);
                }
            }
        }
        order
    }

    /// Returns a shortest unweighted path from `from` to `to`, if one exists.
    ///
    /// The path includes both endpoints. Returns `Some(vec![from])` when
    /// `from == to` (and the node exists). Returns `None` if either endpoint is
    /// invalid or `to` is unreachable. Ties are broken by edge-insertion order.
    pub fn shortest_path(&self, from: usize, to: usize) -> Option<Vec<usize>> {
        if !self.contains_node(from) || !self.contains_node(to) {
            return None;
        }
        if from == to {
            return Some(vec![from]);
        }

        let mut visited = vec![false; self.adjacency.len()];
        // `None` means no predecessor recorded yet.
        let mut predecessor: Vec<Option<usize>> = vec![None; self.adjacency.len()];
        let mut queue = VecDeque::new();

        visited[from] = true;
        queue.push_back(from);

        while let Some(node) = queue.pop_front() {
            for &next in &self.adjacency[node] {
                if !visited[next] {
                    visited[next] = true;
                    predecessor[next] = Some(node);
                    if next == to {
                        return Some(reconstruct_path(&predecessor, from, to));
                    }
                    queue.push_back(next);
                }
            }
        }
        None
    }

    /// Returns a topological ordering of all nodes.
    ///
    /// Uses Kahn's algorithm with deterministic tie-breaking: among nodes whose
    /// in-degree has reached zero, the one with the smallest id is emitted first.
    /// Returns [`GraphError::CycleDetected`] if the graph is not acyclic.
    pub fn topological_sort(&self) -> Result<Vec<usize>, GraphError> {
        let n = self.adjacency.len();
        let mut in_degree = vec![0usize; n];
        for neighbors in &self.adjacency {
            for &v in neighbors {
                in_degree[v] += 1;
            }
        }

        // Seed with all zero-in-degree nodes in ascending id order.
        let mut ready: VecDeque<usize> = (0..n).filter(|&i| in_degree[i] == 0).collect();
        let mut order = Vec::with_capacity(n);

        while let Some(node) = pop_smallest(&mut ready) {
            order.push(node);
            for &next in &self.adjacency[node] {
                in_degree[next] -= 1;
                if in_degree[next] == 0 {
                    ready.push_back(next);
                }
            }
        }

        if order.len() == n {
            Ok(order)
        } else {
            Err(GraphError::CycleDetected)
        }
    }

    /// Returns `true` if the graph contains a directed cycle.
    ///
    /// A self-loop counts as a cycle.
    pub fn has_cycle(&self) -> bool {
        self.topological_sort().is_err()
    }
}

/// Reconstructs a path from `from` to `to` using the predecessor table.
fn reconstruct_path(predecessor: &[Option<usize>], from: usize, to: usize) -> Vec<usize> {
    let mut path = vec![to];
    let mut current = to;
    while current != from {
        match predecessor[current] {
            Some(prev) => {
                path.push(prev);
                current = prev;
            }
            // Unreachable in practice: callers only invoke this once `to` is
            // confirmed reached. Guarded to avoid any panic on bad input.
            None => break,
        }
    }
    path.reverse();
    path
}

/// Removes and returns the smallest id from `ready`, or `None` if empty.
///
/// This gives Kahn's algorithm a stable, id-ordered tie-break so output is
/// fully deterministic regardless of insertion order into `ready`.
fn pop_smallest(ready: &mut VecDeque<usize>) -> Option<usize> {
    let min_pos = ready
        .iter()
        .enumerate()
        .min_by_key(|&(_, &id)| id)
        .map(|(pos, _)| pos)?;
    ready.remove(min_pos)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn linear_chain(len: usize) -> (Graph, Vec<usize>) {
        let mut g = Graph::new();
        let ids: Vec<usize> = (0..len).map(|_| g.add_node()).collect();
        for window in ids.windows(2) {
            g.add_edge(window[0], window[1]).unwrap();
        }
        (g, ids)
    }

    #[test]
    fn add_node_assigns_dense_ids_and_counts() {
        let mut g = Graph::new();
        let a = g.add_node();
        let b = g.add_node();
        let c = g.add_node();
        assert_eq!((a, b, c), (0, 1, 2));
        assert_eq!(g.node_count(), 3);
        assert_eq!(g.edge_count(), 0);
    }

    #[test]
    fn add_edge_validates_endpoints() {
        let mut g = Graph::new();
        let a = g.add_node();
        assert_eq!(g.add_edge(a, 5), Err(GraphError::InvalidNode(5)));
        assert_eq!(g.add_edge(9, a), Err(GraphError::InvalidNode(9)));
        assert_eq!(g.edge_count(), 0);
        // Valid edge succeeds and is counted.
        let b = g.add_node();
        assert_eq!(g.add_edge(a, b), Ok(()));
        assert_eq!(g.edge_count(), 1);
    }

    #[test]
    fn neighbors_preserve_insertion_order_and_handle_missing() {
        let mut g = Graph::new();
        let a = g.add_node();
        let b = g.add_node();
        let c = g.add_node();
        g.add_edge(a, c).unwrap();
        g.add_edge(a, b).unwrap();
        assert_eq!(g.neighbors(a), &[c, b]);
        assert_eq!(g.neighbors(b), &[] as &[usize]);
        // Out-of-range node yields an empty slice, never a panic.
        assert_eq!(g.neighbors(999), &[] as &[usize]);
    }

    #[test]
    fn bfs_visits_in_breadth_order() {
        let mut g = Graph::new();
        let nodes: Vec<usize> = (0..6).map(|_| g.add_node()).collect();
        // 0 -> 1, 0 -> 2, 1 -> 3, 2 -> 4, 4 -> 5
        g.add_edge(nodes[0], nodes[1]).unwrap();
        g.add_edge(nodes[0], nodes[2]).unwrap();
        g.add_edge(nodes[1], nodes[3]).unwrap();
        g.add_edge(nodes[2], nodes[4]).unwrap();
        g.add_edge(nodes[4], nodes[5]).unwrap();
        assert_eq!(g.bfs(nodes[0]), vec![0, 1, 2, 3, 4, 5]);
        // BFS from an invalid start is empty, not a panic.
        assert_eq!(g.bfs(42), Vec::<usize>::new());
    }

    #[test]
    fn dfs_visits_in_depth_order_iteratively() {
        let mut g = Graph::new();
        let nodes: Vec<usize> = (0..6).map(|_| g.add_node()).collect();
        // 0 -> 1, 0 -> 2, 1 -> 3, 2 -> 4, 4 -> 5
        g.add_edge(nodes[0], nodes[1]).unwrap();
        g.add_edge(nodes[0], nodes[2]).unwrap();
        g.add_edge(nodes[1], nodes[3]).unwrap();
        g.add_edge(nodes[2], nodes[4]).unwrap();
        g.add_edge(nodes[4], nodes[5]).unwrap();
        // Depth-first honoring insertion order: down the 1-branch first.
        assert_eq!(g.dfs(nodes[0]), vec![0, 1, 3, 2, 4, 5]);
        assert_eq!(g.dfs(7), Vec::<usize>::new());
    }

    #[test]
    fn dfs_and_bfs_terminate_on_cyclic_graph() {
        let mut g = Graph::new();
        let a = g.add_node();
        let b = g.add_node();
        let c = g.add_node();
        g.add_edge(a, b).unwrap();
        g.add_edge(b, c).unwrap();
        g.add_edge(c, a).unwrap();
        assert_eq!(g.bfs(a), vec![a, b, c]);
        assert_eq!(g.dfs(a), vec![a, b, c]);
    }

    #[test]
    fn shortest_path_finds_minimal_unweighted_route() {
        let mut g = Graph::new();
        let nodes: Vec<usize> = (0..5).map(|_| g.add_node()).collect();
        // Long route 0->1->2->4 and short route 0->3->4.
        g.add_edge(nodes[0], nodes[1]).unwrap();
        g.add_edge(nodes[1], nodes[2]).unwrap();
        g.add_edge(nodes[2], nodes[4]).unwrap();
        g.add_edge(nodes[0], nodes[3]).unwrap();
        g.add_edge(nodes[3], nodes[4]).unwrap();
        assert_eq!(g.shortest_path(nodes[0], nodes[4]), Some(vec![0, 3, 4]));
    }

    #[test]
    fn shortest_path_edge_cases() {
        let (g, ids) = linear_chain(3);
        // Same node yields a single-element path.
        assert_eq!(g.shortest_path(ids[1], ids[1]), Some(vec![ids[1]]));
        // Invalid endpoints yield None.
        assert_eq!(g.shortest_path(0, 99), None);
        assert_eq!(g.shortest_path(99, 0), None);
        // Unreachable (wrong direction) yields None.
        assert_eq!(g.shortest_path(ids[2], ids[0]), None);
    }

    #[test]
    fn topological_sort_orders_dag_deterministically() {
        let mut g = Graph::new();
        let nodes: Vec<usize> = (0..4).map(|_| g.add_node()).collect();
        // 0 -> 2, 1 -> 2, 2 -> 3
        g.add_edge(nodes[0], nodes[2]).unwrap();
        g.add_edge(nodes[1], nodes[2]).unwrap();
        g.add_edge(nodes[2], nodes[3]).unwrap();
        // Smallest-id tie-break: 0 before 1 among the zero-in-degree roots.
        assert_eq!(g.topological_sort().unwrap(), vec![0, 1, 2, 3]);
        assert!(!g.has_cycle());
    }

    #[test]
    fn topological_sort_detects_cycle() {
        let mut g = Graph::new();
        let a = g.add_node();
        let b = g.add_node();
        g.add_edge(a, b).unwrap();
        g.add_edge(b, a).unwrap();
        assert_eq!(g.topological_sort(), Err(GraphError::CycleDetected));
        assert!(g.has_cycle());
    }

    #[test]
    fn self_loop_is_a_cycle() {
        let mut g = Graph::new();
        let a = g.add_node();
        g.add_edge(a, a).unwrap();
        assert!(g.has_cycle());
        assert_eq!(g.topological_sort(), Err(GraphError::CycleDetected));
    }

    #[test]
    fn empty_graph_is_acyclic_and_sorts_to_empty() {
        let g = Graph::new();
        assert!(!g.has_cycle());
        assert_eq!(g.topological_sort().unwrap(), Vec::<usize>::new());
        assert_eq!(g.bfs(0), Vec::<usize>::new());
    }

    #[test]
    fn graph_error_displays_messages() {
        assert_eq!(GraphError::InvalidNode(7).to_string(), "invalid node id: 7");
        assert_eq!(GraphError::CycleDetected.to_string(), "cycle detected");
    }
}
