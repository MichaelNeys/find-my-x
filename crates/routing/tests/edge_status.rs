//! Checks how the search treats the direction and status of an edge: a
//! one-way edge is only walked forwards, and a closed edge drops out, also
//! from the fallback and from an elevator ride that passes it.
//!
//! See `docs/routing.md` ("Closures and temporary obstacles": an edge with
//! `status = closed` drops out) and `docs/data-model.md` (`one_way`). All
//! snapshots are flat and walked at 1 m/s, so a cost in seconds equals the
//! metres walked.

#![allow(clippy::unwrap_used)]

mod common;

use common::{
    corridor, edge, elevator, expect_blocked, expect_found, flat_snapshot, junction, level,
    open_profile, route_edges, route_in, route_nodes, snapshot, stop,
};
use core_types::{Edge, EdgeKind, EdgeStatus, RouteProfile, Snapshot};
use routing::RouteResult;

/// Builds a flat snapshot with a direct edge from `a` to `b` and a detour.
///
/// # Arguments
///
/// * `direct` - The edge between `a` (0, 0) and `b` (10, 0).
///
/// # Returns
///
/// The snapshot, with the corridors `a-c` and `c-b` via `c` (5, 12): 26 m.
fn with_detour(direct: Edge) -> Snapshot {
    flat_snapshot(
        vec![
            junction("a", "floor", 0.0, 0.0),
            junction("b", "floor", 10.0, 0.0),
            junction("c", "floor", 5.0, 12.0),
        ],
        vec![direct, corridor("a-c", "a", "c"), corridor("c-b", "c", "b")],
    )
}

/// Builds a flat snapshot with only one edge, from `a` (0, 0) to `b` (10, 0).
///
/// # Arguments
///
/// * `only` - The edge between `a` and `b`.
///
/// # Returns
///
/// The snapshot.
fn single_edge(only: Edge) -> Snapshot {
    flat_snapshot(
        vec![
            junction("a", "floor", 0.0, 0.0),
            junction("b", "floor", 10.0, 0.0),
        ],
        vec![only],
    )
}

/// Returns a profile that excludes steps.
///
/// # Returns
///
/// [`open_profile`] without `allow_steps`.
fn no_steps() -> RouteProfile {
    RouteProfile {
        allow_steps: false,
        ..open_profile()
    }
}

/// Checks that a one-way edge is followed from `from_node` to `to_node`.
#[test]
fn find_route_follows_one_way_edge_forwards() {
    let snapshot = single_edge(Edge {
        one_way: true,
        ..corridor("a-b", "a", "b")
    });

    let route = expect_found(route_in(&snapshot, &["a"], &["b"], &open_profile()));

    assert_eq!(route_edges(&route), ["a-b"]);
}

/// Checks that a one-way edge is not followed backwards: from `b` to `a` the
/// route takes the 26 m detour.
#[test]
fn find_route_skips_one_way_edge_backwards() {
    let snapshot = with_detour(Edge {
        one_way: true,
        ..corridor("a-b", "a", "b")
    });

    let route = expect_found(route_in(&snapshot, &["b"], &["a"], &open_profile()));

    assert_eq!(route_nodes(&route), ["b", "c", "a"]);
}

/// Checks that a goal behind a one-way edge the wrong way round cannot be
/// reached.
#[test]
fn find_route_finds_nothing_against_only_one_way_edge() {
    let snapshot = single_edge(Edge {
        one_way: true,
        ..corridor("a-b", "a", "b")
    });

    let result = route_in(&snapshot, &["b"], &["a"], &open_profile());

    assert_eq!(result, RouteResult::Unreachable);
}

/// Checks that an ordinary edge is followed both ways.
#[test]
fn find_route_follows_two_way_edge_backwards() {
    let snapshot = single_edge(corridor("a-b", "a", "b"));

    let route = expect_found(route_in(&snapshot, &["b"], &["a"], &open_profile()));

    assert_eq!(route_nodes(&route), ["b", "a"]);
}

/// Checks that a closed edge is never used: the route takes the detour.
#[test]
fn find_route_avoids_closed_edge() {
    let snapshot = with_detour(Edge {
        status: EdgeStatus::Closed,
        ..corridor("a-b", "a", "b")
    });

    let route = expect_found(route_in(&snapshot, &["a"], &["b"], &open_profile()));

    assert_eq!(route_nodes(&route), ["a", "c", "b"]);
}

/// Checks that a goal behind a closed edge is unreachable, not blocked: a
/// closed edge is not an exclusion of the profile.
#[test]
fn find_route_finds_nothing_behind_closed_edge() {
    let snapshot = single_edge(Edge {
        status: EdgeStatus::Closed,
        ..corridor("a-b", "a", "b")
    });

    let result = route_in(&snapshot, &["a"], &["b"], &no_steps());

    assert_eq!(result, RouteResult::Unreachable);
}

/// Checks that the fallback route of a blocked result never uses a closed
/// edge: with the corridor `a-b` closed, it goes over the step `a-c`.
#[test]
fn find_route_never_uses_closed_edge_in_fallback() {
    let snapshot = flat_snapshot(
        vec![
            junction("a", "floor", 0.0, 0.0),
            junction("b", "floor", 10.0, 0.0),
            junction("c", "floor", 5.0, 12.0),
        ],
        vec![
            Edge {
                status: EdgeStatus::Closed,
                ..corridor("a-b", "a", "b")
            },
            edge("a-c", EdgeKind::Step, "a", "c"),
            corridor("c-b", "c", "b"),
        ],
    );

    let (fallback, blocking) = expect_blocked(route_in(&snapshot, &["a"], &["b"], &no_steps()));

    assert_eq!(
        (route_nodes(&fallback), blocking),
        (vec!["a", "c", "b"], vec!["a-c".to_owned()])
    );
}

/// Checks that an elevator ride over a closed elevator edge is unusable:
/// with `lift-1-2` closed, the top stop cannot be reached.
#[test]
fn find_route_skips_elevator_ride_over_closed_edge() {
    let snapshot = snapshot(
        vec![
            level("level-0", 0.0, 0.0),
            level("level-1", 1.0, 4.0),
            level("level-2", 2.0, 8.0),
        ],
        vec![elevator("lift", 2.0, 10.0)],
        vec![
            stop("lift-0", "level-0", 0.0, 0.0, "lift"),
            stop("lift-1", "level-1", 0.0, 0.0, "lift"),
            stop("lift-2", "level-2", 0.0, 0.0, "lift"),
        ],
        vec![
            edge("lift-0-1", EdgeKind::Elevator, "lift-0", "lift-1"),
            Edge {
                status: EdgeStatus::Closed,
                ..edge("lift-1-2", EdgeKind::Elevator, "lift-1", "lift-2")
            },
        ],
    );

    let result = route_in(&snapshot, &["lift-0"], &["lift-2"], &open_profile());

    assert_eq!(result, RouteResult::Unreachable);
}
