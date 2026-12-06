//! Helpers that run a search and read its outcome, shared by the router tests.

use core_types::{Closure, Key, Node, RouteProfile, Snapshot, Timestamp};
use routing::{Graph, Route, RouteRequest, RouteResult, find_route};

use super::at;

/// Tolerance for comparing costs, in seconds.
pub const TOLERANCE_S: f64 = 1e-9;

/// Turns texts into node keys.
///
/// # Arguments
///
/// * `keys` - The texts of the keys.
///
/// # Returns
///
/// The keys, in the same order.
pub fn node_keys(keys: &[&str]) -> Vec<Key<Node>> {
    keys.iter().map(|key| Key::new(*key)).collect()
}

/// Builds the graph of a snapshot and searches it.
///
/// # Arguments
///
/// * `snapshot` - The building.
/// * `starts` - The keys of the start nodes.
/// * `goals` - The keys of the goal nodes.
/// * `profile` - The route profile.
///
/// # Returns
///
/// The result of `find_route`.
///
/// # Panics
///
/// Panics if the graph cannot be built from the snapshot.
pub fn route_in(
    snapshot: &Snapshot,
    starts: &[&str],
    goals: &[&str],
    profile: &RouteProfile,
) -> RouteResult {
    let graph = Graph::from_snapshot(snapshot).unwrap();
    route_on(&graph, starts, goals, profile)
}

/// Searches a graph that was already built.
///
/// # Arguments
///
/// * `graph` - The walking graph.
/// * `starts` - The keys of the start nodes.
/// * `goals` - The keys of the goal nodes.
/// * `profile` - The route profile.
///
/// # Returns
///
/// The result of `find_route`.
pub fn route_on(
    graph: &Graph,
    starts: &[&str],
    goals: &[&str],
    profile: &RouteProfile,
) -> RouteResult {
    let starts = node_keys(starts);
    let goals = node_keys(goals);
    let request = RouteRequest {
        starts: &starts,
        goals: &goals,
        profile,
        closures: &[],
        at: at(),
    };
    find_route(graph, &request)
}

/// Builds the graph of a snapshot and searches it with closures at a moment.
///
/// # Arguments
///
/// * `snapshot` - The building.
/// * `starts` - The keys of the start nodes.
/// * `goals` - The keys of the goal nodes.
/// * `profile` - The route profile.
/// * `closures` - The closures passed with the request.
/// * `at` - The moment the route is walked, in UTC.
///
/// # Returns
///
/// The result of `find_route`.
///
/// # Panics
///
/// Panics if the graph cannot be built from the snapshot.
pub fn route_with_closures(
    snapshot: &Snapshot,
    starts: &[&str],
    goals: &[&str],
    profile: &RouteProfile,
    closures: &[Closure],
    at: Timestamp,
) -> RouteResult {
    let graph = Graph::from_snapshot(snapshot).unwrap();
    let starts = node_keys(starts);
    let goals = node_keys(goals);
    let request = RouteRequest {
        starts: &starts,
        goals: &goals,
        profile,
        closures,
        at,
    };
    find_route(&graph, &request)
}

/// Returns the route of a [`RouteResult::Found`].
///
/// # Arguments
///
/// * `result` - The result of a search.
///
/// # Returns
///
/// The route.
///
/// # Panics
///
/// Panics if `result` is not `Found`.
pub fn expect_found(result: RouteResult) -> Route {
    let RouteResult::Found(route) = result else {
        panic!("expected a route, got {result:?}");
    };
    route
}

/// Returns the fallback route and the blocking edges of a
/// [`RouteResult::Blocked`].
///
/// # Arguments
///
/// * `result` - The result of a search.
///
/// # Returns
///
/// The fallback route and the texts of the blocking edge keys, in the order
/// the router gave them (walking order).
///
/// # Panics
///
/// Panics if `result` is not `Blocked`.
pub fn expect_blocked(result: RouteResult) -> (Route, Vec<String>) {
    let RouteResult::Blocked { fallback, blocking } = result else {
        panic!("expected a blocked route, got {result:?}");
    };
    let blocking = blocking.iter().map(ToString::to_string).collect();
    (fallback, blocking)
}

/// Returns the closures of a [`RouteResult::Closed`].
///
/// # Arguments
///
/// * `result` - The result of a search.
///
/// # Returns
///
/// The texts of the closure keys, in the order the router gave them
/// (walking order).
///
/// # Panics
///
/// Panics if `result` is not `Closed`.
pub fn expect_closed(result: RouteResult) -> Vec<String> {
    let RouteResult::Closed { closures } = result else {
        panic!("expected a closed route, got {result:?}");
    };
    closures.iter().map(ToString::to_string).collect()
}

/// Returns node keys as sorted text, to compare sets of nodes.
///
/// # Arguments
///
/// * `nodes` - The node keys, in any order.
///
/// # Returns
///
/// The texts of the keys, sorted, duplicates kept.
pub fn sorted_nodes(nodes: &[Key<Node>]) -> Vec<&str> {
    let mut texts: Vec<&str> = nodes.iter().map(Key::as_str).collect();
    texts.sort_unstable();
    texts
}

/// Returns the node keys of a route as text.
///
/// # Arguments
///
/// * `route` - The route.
///
/// # Returns
///
/// The texts of the node keys, in walking order.
pub fn route_nodes(route: &Route) -> Vec<&str> {
    route.nodes.iter().map(Key::as_str).collect()
}

/// Returns the edge keys of a route as text.
///
/// # Arguments
///
/// * `route` - The route.
///
/// # Returns
///
/// The texts of the edge keys, in walking order.
pub fn route_edges(route: &Route) -> Vec<&str> {
    route.edges.iter().map(Key::as_str).collect()
}

/// Checks that a cost equals the expected one within [`TOLERANCE_S`].
///
/// # Arguments
///
/// * `cost_s` - The cost the router returned, in seconds.
/// * `expected_s` - The cost worked out by hand, in seconds.
///
/// # Panics
///
/// Panics if the two differ by more than the tolerance.
pub fn assert_cost(cost_s: f64, expected_s: f64) {
    assert!(
        (cost_s - expected_s).abs() < TOLERANCE_S,
        "cost {cost_s} s, expected {expected_s} s"
    );
}
