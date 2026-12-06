//! Which edges a search may use: closed edges, the profile's exclusions and
//! the active closures.
//!
//! See `docs/routing.md` ("Route profiles", "Closures and temporary
//! obstacles", "When no accessible route exists"). The graph is never
//! changed; these checks run at search time.

use core_types::{Edge, EdgeKind, EdgeStatus, Key, RouteProfile};

use crate::closures::ActiveClosures;
use crate::graph::Graph;

/// Whether a search follows the route profile's exclusions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Exclusions {
    /// Edges the profile excludes are not used.
    Apply,
    /// Edges the profile excludes are used, for a fallback route.
    Ignore,
}

/// The rules one search follows to decide which edges it may use.
///
/// Edges with `status = closed` are never used, whatever the rules say.
#[derive(Debug, Clone, Copy)]
pub(crate) struct EdgeRules<'a> {
    /// The route profile that weights edges, and excludes them unless
    /// `exclusions` is [`Exclusions::Ignore`].
    pub(crate) profile: &'a RouteProfile,
    /// Whether the profile's exclusions apply.
    pub(crate) exclusions: Exclusions,
    /// The active closures whose edges are not used; `None` when the search
    /// ignores them.
    pub(crate) closures: Option<&'a ActiveClosures<'a>>,
}

impl EdgeRules<'_> {
    /// Returns whether a search with these rules may use an edge.
    ///
    /// # Arguments
    ///
    /// * `graph` - The walking graph that holds the edge, the one the active
    ///   closures were made for.
    /// * `edge` - The number of the edge.
    ///
    /// # Returns
    ///
    /// `true` when the edge is not closed, the profile does not exclude it
    /// (when the exclusions apply) and no active closure lists it (when the
    /// closures apply).
    ///
    /// # Panics
    ///
    /// Panics if `edge` is not the number of an edge of `graph`.
    pub(crate) fn allows(&self, graph: &Graph, edge: usize) -> bool {
        let graph_edge = &graph.edge(edge).edge;
        let is_excluded_here =
            self.exclusions == Exclusions::Apply && is_excluded(graph_edge, self.profile);
        let is_under_closure = self.closures.is_some_and(|closures| closures.blocks(edge));
        !is_closed(graph_edge) && !is_excluded_here && !is_under_closure
    }
}

/// Returns whether an edge is closed, so no search may use it.
///
/// # Arguments
///
/// * `edge` - The edge.
///
/// # Returns
///
/// `true` when its `status` is `closed`.
fn is_closed(edge: &Edge) -> bool {
    edge.status == EdgeStatus::Closed
}

/// Returns whether a route profile excludes an edge.
///
/// A profile excludes `step` edges unless `allow_steps`, `stairs` edges
/// unless `allow_stairs`, edges of any kind whose `slope_pct` is above
/// `max_slope_pct` and edges whose `width_m` is below `min_width_m`. The
/// thresholds are inclusive, and a profile without one excludes nothing on
/// that property. Whether the edge is closed is not part of it.
///
/// # Arguments
///
/// * `edge` - The edge.
/// * `profile` - The route profile.
///
/// # Returns
///
/// `true` when the profile excludes the edge.
pub(crate) fn is_excluded(edge: &Edge, profile: &RouteProfile) -> bool {
    let is_excluded_kind = match edge.kind {
        EdgeKind::Step => !profile.allow_steps,
        EdgeKind::Stairs => !profile.allow_stairs,
        EdgeKind::Corridor | EdgeKind::Door | EdgeKind::Ramp | EdgeKind::Elevator => false,
    };
    let is_too_steep = profile
        .max_slope_pct
        .is_some_and(|max_slope_pct| edge.slope_pct > max_slope_pct);
    let is_too_narrow = profile
        .min_width_m
        .is_some_and(|min_width_m| edge.width_m < min_width_m);
    is_excluded_kind || is_too_steep || is_too_narrow
}

/// Returns the edges of a route that a route profile excludes.
///
/// # Arguments
///
/// * `graph` - The walking graph the route was found in.
/// * `profile` - The route profile.
/// * `edge_numbers` - The numbers of the route's edges, in walking order.
///
/// # Returns
///
/// The keys of the edges `profile` excludes, in walking order, each once.
///
/// # Panics
///
/// Panics if a number in `edge_numbers` is not an edge of `graph`.
pub(crate) fn blocking_edges(
    graph: &Graph,
    profile: &RouteProfile,
    edge_numbers: &[usize],
) -> Vec<Key<Edge>> {
    let mut blocking = Vec::new();
    for &number in edge_numbers {
        let edge = &graph.edge(number).edge;
        if is_excluded(edge, profile) && !blocking.contains(&edge.key) {
            blocking.push(edge.key.clone());
        }
    }
    blocking
}
