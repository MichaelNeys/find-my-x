//! Checks closures in the search: which ones apply at the moment `at` and the
//! edges they take out. The order of the results `Closed` and `Unreachable`
//! is checked in `closed_outcomes.rs`, the closure `f4-works` of the test
//! building in `closures_test_building.rs`.
//!
//! See `docs/routing.md` ("Closures and temporary obstacles", "When no
//! accessible route exists", "Testing": an active closure reroutes the path,
//! from `valid_to` on it no longer does; a route that only exists through an
//! active closure gives `Closed`), `docs/data-model.md` ("Time") and
//! ADR 0009. The small snapshots are flat and walked at 1 m/s, so a cost in
//! seconds equals the metres walked. The closures below are active from
//! 09:00 up to 11:00 on 7 December 2026; every route is walked at 10:00
//! unless a test says otherwise.

#![allow(clippy::unwrap_used)]

mod common;

use common::{
    assert_cost, at, closure, corridor, edge, elevator, expect_blocked, expect_found,
    flat_snapshot, junction, level, open_profile, route_nodes, route_with_closures, snapshot,
    stairwell, stop, timestamp,
};
use core_types::{Closure, Edge, EdgeKind, Key, Point, RouteProfile, Snapshot};

/// Start of the closures of the small snapshots, in UTC.
const WORKS_FROM: &str = "2026-12-07T09:00:00Z";

/// End of the closures of the small snapshots, in UTC; not part of the window.
const WORKS_TO: &str = "2026-12-07T11:00:00Z";

/// One second before [`WORKS_FROM`].
const BEFORE_WORKS: &str = "2026-12-07T08:59:59Z";

/// Builds a flat snapshot with a direct edge from `a` to `b` and a detour.
///
/// # Arguments
///
/// * `direct` - The edge between `a` (0, 0) and `b` (10, 0).
/// * `detour_end` - The edge between `c` (5, 12) and `b`; 13 m.
///
/// # Returns
///
/// The snapshot, with the corridor `a-c` (13 m) and `detour_end`: 26 m via
/// `c`.
fn with_detour(direct: Edge, detour_end: Edge) -> Snapshot {
    flat_snapshot(
        vec![
            junction("a", "floor", 0.0, 0.0),
            junction("b", "floor", 10.0, 0.0),
            junction("c", "floor", 5.0, 12.0),
        ],
        vec![direct, corridor("a-c", "a", "c"), detour_end],
    )
}

/// Builds a flat snapshot with a 10 m corridor `a-b` and a 26 m corridor
/// detour `a-c`, `c-b`.
///
/// # Returns
///
/// The snapshot, as [`with_detour`] builds it.
fn corridor_with_detour() -> Snapshot {
    with_detour(corridor("a-b", "a", "b"), corridor("c-b", "c", "b"))
}

/// Returns a closure of the given edges, active from 09:00 up to 11:00.
///
/// # Arguments
///
/// * `key` - The key of the closure.
/// * `edges` - The keys of the edges it lists.
///
/// # Returns
///
/// The closure.
fn works(key: &str, edges: &[&str]) -> Closure {
    closure(key, edges, WORKS_FROM, WORKS_TO)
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

/// Checks that an edge listed by an active closure is skipped: the route
/// takes the 26 m detour instead of the 10 m corridor.
#[test]
fn find_route_skips_edge_of_active_closure() {
    let snapshot = corridor_with_detour();
    let closures = [works("works", &["a-b"])];

    let route = expect_found(route_with_closures(
        &snapshot,
        &["a"],
        &["b"],
        &open_profile(),
        &closures,
        at(),
    ));

    assert_eq!(route_nodes(&route), ["a", "c", "b"]);
    assert_cost(route.cost_s, 26.0);
}

/// Checks that a closure is already active at its `valid_from` (half-open
/// window): the route takes the detour.
#[test]
fn find_route_skips_edge_of_closure_at_valid_from() {
    let snapshot = corridor_with_detour();
    let closures = [works("works", &["a-b"])];

    let route = expect_found(route_with_closures(
        &snapshot,
        &["a"],
        &["b"],
        &open_profile(),
        &closures,
        timestamp(WORKS_FROM),
    ));

    assert_eq!(route_nodes(&route), ["a", "c", "b"]);
}

/// Checks that a closure is no longer active at its `valid_to` (half-open
/// window): the route takes the 10 m corridor again.
#[test]
fn find_route_uses_edge_of_closure_at_valid_to() {
    let snapshot = corridor_with_detour();
    let closures = [works("works", &["a-b"])];

    let route = expect_found(route_with_closures(
        &snapshot,
        &["a"],
        &["b"],
        &open_profile(),
        &closures,
        timestamp(WORKS_TO),
    ));

    assert_eq!(route_nodes(&route), ["a", "b"]);
    assert_cost(route.cost_s, 10.0);
}

/// Checks that a closure is not active before its `valid_from`: the route
/// takes the 10 m corridor.
#[test]
fn find_route_uses_edge_of_closure_before_valid_from() {
    let snapshot = corridor_with_detour();
    let closures = [works("works", &["a-b"])];

    let route = expect_found(route_with_closures(
        &snapshot,
        &["a"],
        &["b"],
        &open_profile(),
        &closures,
        timestamp(BEFORE_WORKS),
    ));

    assert_eq!(route_nodes(&route), ["a", "b"]);
}

/// Checks that an active closure with only a polygon and no edges blocks
/// nothing, even when its polygon covers the corridor.
#[test]
fn find_route_ignores_closure_with_only_polygon() {
    let snapshot = corridor_with_detour();
    let exhibition = Closure {
        polygon: Some(vec![
            Point { x: -1.0, y: -1.0 },
            Point { x: 11.0, y: -1.0 },
            Point { x: 11.0, y: 1.0 },
            Point { x: -1.0, y: 1.0 },
        ]),
        ..works("exhibition", &[])
    };

    let route = expect_found(route_with_closures(
        &snapshot,
        &["a"],
        &["b"],
        &open_profile(),
        &[exhibition],
        at(),
    ));

    assert_eq!(route_nodes(&route), ["a", "b"]);
}

/// Checks that an elevator ride is not used when an active closure lists one
/// of the elevator edges it passes, here the edge between its upper stops.
///
/// Elevator: 1 s/m, 10 s wait, no penalty; stairwell: 5 s/m. Levels at 0, 4
/// and 8 m. By lift: 3 m + (10 s + 1 s/m × 8 m) + 3 m = 24 s. By stairs:
/// 4 m + 5 s/m × 8 m + 4 m = 48 s. With `lift-1-2` closed, the stairs.
#[test]
fn find_route_skips_elevator_ride_through_edge_of_active_closure() {
    let snapshot = snapshot(
        vec![
            level("level-0", 0.0, 0.0),
            level("level-1", 1.0, 4.0),
            level("level-2", 2.0, 8.0),
        ],
        vec![elevator("lift", 1.0, 10.0), stairwell("stairs", 5.0)],
        vec![
            junction("start", "level-0", 0.0, 0.0),
            stop("lift-0", "level-0", 3.0, 0.0, "lift"),
            stop("lift-1", "level-1", 3.0, 0.0, "lift"),
            stop("lift-2", "level-2", 3.0, 0.0, "lift"),
            stop("stairs-0", "level-0", 0.0, 4.0, "stairs"),
            stop("stairs-2", "level-2", 0.0, 4.0, "stairs"),
            junction("goal", "level-2", 0.0, 0.0),
        ],
        vec![
            corridor("start-lift", "start", "lift-0"),
            corridor("start-stairs", "start", "stairs-0"),
            edge("lift-0-1", EdgeKind::Elevator, "lift-0", "lift-1"),
            edge("lift-1-2", EdgeKind::Elevator, "lift-1", "lift-2"),
            edge("stairs-0-2", EdgeKind::Stairs, "stairs-0", "stairs-2"),
            corridor("lift-goal", "lift-2", "goal"),
            corridor("stairs-goal", "stairs-2", "goal"),
        ],
    );
    let closures = [Closure {
        level: Key::new("level-1"),
        ..works("lift-works", &["lift-1-2"])
    }];

    let route = expect_found(route_with_closures(
        &snapshot,
        &["start"],
        &["goal"],
        &open_profile(),
        &closures,
        at(),
    ));

    assert_eq!(
        route_nodes(&route),
        ["start", "stairs-0", "stairs-2", "goal"]
    );
    assert_cost(route.cost_s, 48.0);
}

/// Checks that an edge a closure lists but the graph does not have is
/// skipped without a panic, while the closure's other edge still applies:
/// the route takes the 26 m detour.
#[test]
fn find_route_skips_unknown_edge_of_closure_and_applies_the_others() {
    let snapshot = corridor_with_detour();
    let closures = [works("works", &["no-such-edge", "a-b"])];

    let route = expect_found(route_with_closures(
        &snapshot,
        &["a"],
        &["b"],
        &open_profile(),
        &closures,
        at(),
    ));

    assert_eq!(route_nodes(&route), ["a", "c", "b"]);
    assert_cost(route.cost_s, 26.0);
}

/// Checks that a closure that only lists an edge the graph does not have
/// blocks nothing and causes no panic.
#[test]
fn find_route_ignores_closure_of_only_unknown_edge() {
    let snapshot = corridor_with_detour();
    let closures = [works("works", &["no-such-edge"])];

    let route = expect_found(route_with_closures(
        &snapshot,
        &["a"],
        &["b"],
        &open_profile(),
        &closures,
        at(),
    ));

    assert_eq!(route_nodes(&route), ["a", "b"]);
}

/// Checks that a closure's level plays no part: a closure on a level that
/// is not in the snapshot still takes out the edge it lists.
#[test]
fn find_route_ignores_level_of_closure() {
    let snapshot = corridor_with_detour();
    let closures = [Closure {
        level: Key::new("no-such-level"),
        ..works("works", &["a-b"])
    }];

    let route = expect_found(route_with_closures(
        &snapshot,
        &["a"],
        &["b"],
        &open_profile(),
        &closures,
        at(),
    ));

    assert_eq!(route_nodes(&route), ["a", "c", "b"]);
}

/// Checks that the profile fallback still applies active closures, and that
/// it comes before `Closed`.
///
/// No steps allowed. The 10 m corridor `a-b` is under an active closure; the
/// 26 m detour ends with the step `c-b`. The fallback is the detour,
/// blocked by `c-b`, not the closed corridor.
#[test]
fn find_route_applies_active_closures_in_profile_fallback() {
    let snapshot = with_detour(
        corridor("a-b", "a", "b"),
        edge("c-b", EdgeKind::Step, "c", "b"),
    );
    let closures = [works("works", &["a-b"])];

    let (fallback, blocking) = expect_blocked(route_with_closures(
        &snapshot,
        &["a"],
        &["b"],
        &no_steps(),
        &closures,
        at(),
    ));

    assert_eq!(
        (route_nodes(&fallback), blocking),
        (vec!["a", "c", "b"], vec!["c-b".to_owned()])
    );
    assert_cost(fallback.cost_s, 26.0);
}
