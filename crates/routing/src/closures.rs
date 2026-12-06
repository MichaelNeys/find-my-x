//! The closures that are active when a route is walked.
//!
//! See `docs/routing.md` ("Closures and temporary obstacles", "When no
//! accessible route exists") and ADR 0009, points 2 to 4. Closures come with
//! each request and are not part of the `Graph`.

use std::collections::HashSet;

use core_types::{Closure, Edge, Key, Timestamp};

use crate::graph::Graph;
use crate::window::is_active;

/// The closures of a request that are active at its moment, and the edges of
/// the graph they take out.
#[derive(Debug, Clone)]
pub(crate) struct ActiveClosures<'a> {
    /// The active closures, in the order of the request.
    closures: Vec<&'a Closure>,
    /// For each edge number, whether an active closure lists the edge.
    is_blocked: Vec<bool>,
}

impl<'a> ActiveClosures<'a> {
    /// Keeps the closures that are active at a moment.
    ///
    /// A closure's level and polygon play no part; an edge it lists that is
    /// not in `graph` is skipped, while its other edges still apply.
    ///
    /// # Arguments
    ///
    /// * `graph` - The walking graph.
    /// * `closures` - The closures of the request.
    /// * `at` - The moment the route is walked, in UTC.
    ///
    /// # Returns
    ///
    /// The closures with `valid_from <= at < valid_to`, and the edges of
    /// `graph` they list.
    pub(crate) fn new(graph: &Graph, closures: &'a [Closure], at: Timestamp) -> Self {
        let closures: Vec<&Closure> = closures
            .iter()
            .filter(|closure| is_active(Some(closure.valid_from), Some(closure.valid_to), at))
            .collect();
        let listed: HashSet<&Key<Edge>> = closures
            .iter()
            .flat_map(|closure| closure.edges.iter())
            .collect();
        let is_blocked = (0..graph.edge_count())
            .map(|number| listed.contains(&graph.edge(number).edge.key))
            .collect();
        Self {
            closures,
            is_blocked,
        }
    }

    /// Returns whether no closure is active.
    ///
    /// # Returns
    ///
    /// `true` when none of the request's closures is active at its moment.
    pub(crate) fn is_empty(&self) -> bool {
        self.closures.is_empty()
    }

    /// Returns whether an active closure takes an edge out.
    ///
    /// # Arguments
    ///
    /// * `edge` - The number of the edge in the graph given to
    ///   [`ActiveClosures::new`].
    ///
    /// # Returns
    ///
    /// `true` when an active closure lists the edge.
    ///
    /// # Panics
    ///
    /// Panics if `edge` is not the number of an edge of that graph.
    pub(crate) fn blocks(&self, edge: usize) -> bool {
        self.is_blocked[edge]
    }

    /// Returns the active closures whose edges a route passes.
    ///
    /// # Arguments
    ///
    /// * `graph` - The graph given to [`ActiveClosures::new`].
    /// * `edge_numbers` - The numbers of the route's edges, in walking order.
    ///
    /// # Returns
    ///
    /// The keys of those closures in walking order, each once; closures that
    /// first appear on the same edge keep the order of the request.
    ///
    /// # Panics
    ///
    /// Panics if a number in `edge_numbers` is not an edge of `graph`.
    pub(crate) fn on_route(&self, graph: &Graph, edge_numbers: &[usize]) -> Vec<Key<Closure>> {
        let mut passed: Vec<Key<Closure>> = Vec::new();
        for &number in edge_numbers {
            let key = &graph.edge(number).edge.key;
            for closure in &self.closures {
                if closure.edges.contains(key) && !passed.contains(&closure.key) {
                    passed.push(closure.key.clone());
                }
            }
        }
        passed
    }
}
