//! Checks closures in the search: which ones apply at the moment `at`, the
//! edges they take out, and the order of the results `Found`, `Blocked`,
//! `Closed` and `Unreachable`.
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
    assert_cost, at, closure, corridor, edge, elevator, expect_blocked, expect_closed,
    expect_found, flat_snapshot, junction, level, open_profile, profile_named, route_edges,
    route_nodes, route_with_closures, snapshot, stairwell, stop, test_building, timestamp,
};
use core_types::{Closure, Edge, EdgeKind, EdgeStatus, Key, Point, RouteProfile, Snapshot};
use routing::RouteResult;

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

/// Checks that a route that only exists through an active closure gives
/// `Closed` with that closure.
#[test]
fn find_route_gives_closed_when_only_route_crosses_active_closure() {
    let snapshot = single_edge(corridor("a-b", "a", "b"));
    let closures = [works("works", &["a-b"])];

    let result = route_with_closures(&snapshot, &["a"], &["b"], &open_profile(), &closures, at());

    assert_eq!(expect_closed(result), ["works"]);
}

/// Checks that `Closed` lists the closures in walking order, each once.
///
/// The route `a`, `m`, `n`, `b` passes `a-m` (listed by `works`), `m-n`
/// (none) and `n-b` (listed by `exhibition` and again by `works`). The
/// request gives `exhibition` first, but `works` comes first on the way.
#[test]
fn find_route_lists_closures_in_walking_order_once() {
    let snapshot = flat_snapshot(
        vec![
            junction("a", "floor", 0.0, 0.0),
            junction("m", "floor", 4.0, 0.0),
            junction("n", "floor", 6.0, 0.0),
            junction("b", "floor", 10.0, 0.0),
        ],
        vec![
            corridor("a-m", "a", "m"),
            corridor("m-n", "m", "n"),
            corridor("n-b", "n", "b"),
        ],
    );
    let closures = [
        works("exhibition", &["n-b"]),
        works("works", &["a-m", "n-b"]),
    ];

    let result = route_with_closures(&snapshot, &["a"], &["b"], &open_profile(), &closures, at());

    assert_eq!(expect_closed(result), ["works", "exhibition"]);
}

/// Checks that closures that first appear on the same edge are listed in
/// the order of the request: `beta` before `alpha`, not sorted by key.
#[test]
fn find_route_lists_closures_on_same_edge_in_request_order() {
    let snapshot = single_edge(corridor("a-b", "a", "b"));
    let closures = [works("beta", &["a-b"]), works("alpha", &["a-b"])];

    let result = route_with_closures(&snapshot, &["a"], &["b"], &open_profile(), &closures, at());

    assert_eq!(expect_closed(result), ["beta", "alpha"]);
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

/// Checks that `Closed` leaves out a closure on the same edge that is not
/// active at `at`.
#[test]
fn find_route_lists_only_active_closures_when_closed() {
    let snapshot = single_edge(corridor("a-b", "a", "b"));
    let closures = [
        closure(
            "old-works",
            &["a-b"],
            "2026-11-01T09:00:00Z",
            "2026-11-02T09:00:00Z",
        ),
        works("works", &["a-b"]),
    ];

    let result = route_with_closures(&snapshot, &["a"], &["b"], &open_profile(), &closures, at());

    assert_eq!(expect_closed(result), ["works"]);
}

/// Checks that `Closed` only lists the closures on the cheapest route that
/// ignores them: the 10 m corridor under `near`, not the 26 m detour under
/// `far`.
#[test]
fn find_route_lists_only_closures_on_cheapest_route_when_closed() {
    let snapshot = corridor_with_detour();
    let closures = [works("far", &["c-b"]), works("near", &["a-b"])];

    let result = route_with_closures(&snapshot, &["a"], &["b"], &open_profile(), &closures, at());

    assert_eq!(expect_closed(result), ["near"]);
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

/// Checks that a route that needs both an excluded edge and an edge of an
/// active closure gives `Closed`: the closure fallback ignores the profile's
/// exclusions too.
#[test]
fn find_route_gives_closed_when_route_needs_excluded_edge_and_closure() {
    let snapshot = flat_snapshot(
        vec![
            junction("a", "floor", 0.0, 0.0),
            junction("m", "floor", 4.0, 0.0),
            junction("b", "floor", 10.0, 0.0),
        ],
        vec![
            edge("a-m", EdgeKind::Step, "a", "m"),
            corridor("m-b", "m", "b"),
        ],
    );
    let closures = [works("works", &["m-b"])];

    let result = route_with_closures(&snapshot, &["a"], &["b"], &no_steps(), &closures, at());

    assert_eq!(expect_closed(result), ["works"]);
}

/// Checks that a closure plus edges with `status = closed` and no way round
/// give `Unreachable`, not `Closed`: `a-b` and `c-b` have `status = closed`
/// and `a-c` is under an active closure. The closure fallback ignores the
/// closure but never uses an edge with `status = closed`, so it finds no
/// path either.
#[test]
fn find_route_gives_unreachable_when_closed_edge_and_closure_block() {
    let snapshot = with_detour(
        Edge {
            status: EdgeStatus::Closed,
            ..corridor("a-b", "a", "b")
        },
        Edge {
            status: EdgeStatus::Closed,
            ..corridor("c-b", "c", "b")
        },
    );
    let closures = [works("works", &["a-c"])];

    let result = route_with_closures(&snapshot, &["a"], &["b"], &open_profile(), &closures, at());

    assert_eq!(result, RouteResult::Unreachable);
}

/// Start of `f4-works` in the test building, in UTC.
const F4_WORKS_FROM: &str = "2027-01-04T07:00:00Z";

/// End of `f4-works` in the test building, in UTC; not part of the window.
const F4_WORKS_TO: &str = "2027-01-15T17:00:00Z";

/// Checks that the default route from the floor 4 stairs to aisle M avoids
/// `f4-m-east` during `f4-works`: down the stairs to the mezzanine, down the
/// ramp, and up by lift from floor 3.
///
/// At 1.3 m/s: stairs from the mezzanine (11.3 m) to floor 4 (14.0 m),
/// 4.3 s/m × 2.7 m; corridor √5 m, ramp √325 m, corridor 1 m; lift from
/// floor 3 (10.5 m) to floor 4: 20 s + 2.3 s/m × 3.5 m + 30 s; corridors
/// 6 m, 6 m and 2 m. Over the stairs to floor 3 instead would add 3.44 s of
/// stairs and 33 m of corridor, more than the ramp way.
#[test]
fn find_route_avoids_f4_works_in_test_building() {
    let snapshot = test_building();
    let default = profile_named(&snapshot, "default");
    let expected_s = 4.3 * 2.7
        + (5_f64.sqrt() + 325_f64.sqrt() + 1.0) / 1.3
        + (20.0 + 2.3 * 3.5 + 30.0)
        + 14.0 / 1.3;

    let route = expect_found(route_with_closures(
        &snapshot,
        &["f4-stairs"],
        &["f4-m-near"],
        &default,
        &snapshot.closures,
        timestamp(F4_WORKS_FROM),
    ));

    assert_eq!(
        route_nodes(&route),
        [
            "f4-stairs",
            "m-stairs",
            "m-ramp",
            "f3-ramp",
            "f3-lift",
            "f4-lift",
            "f4-west",
            "f4-m-head",
            "f4-m-near",
        ]
    );
    assert_cost(route.cost_s, expected_s);
}

/// Checks that from the `valid_to` of `f4-works` on, the default route from
/// the floor 4 stairs to aisle M crosses `f4-m-east` again: 7 m, 14 m and
/// 2 m at 1.3 m/s.
#[test]
fn find_route_crosses_f4_m_east_after_f4_works() {
    let snapshot = test_building();
    let default = profile_named(&snapshot, "default");

    let route = expect_found(route_with_closures(
        &snapshot,
        &["f4-stairs"],
        &["f4-m-near"],
        &default,
        &snapshot.closures,
        timestamp(F4_WORKS_TO),
    ));

    assert_eq!(
        route_edges(&route),
        ["f4-east-stairs", "f4-m-east", "f4-m-in"]
    );
    assert_cost(route.cost_s, 23.0 / 1.3);
}

/// Checks that during `f4-works` a wheelchair route from `f4-east` to aisle
/// M is `Blocked` by the stairs to the mezzanine: the only way round
/// `f4-m-east`, which the fallback still avoids.
///
/// At 1.0 m/s, no elevator penalty: corridor 7 m; stairs 4.3 s/m × 2.7 m;
/// corridor √5 m, ramp √325 m, corridor 1 m; lift 20 s + 2.3 s/m × 3.5 m;
/// corridors 6 m, 6 m and 2 m.
#[test]
fn find_route_blocks_wheelchair_round_f4_works_in_test_building() {
    let snapshot = test_building();
    let wheelchair = profile_named(&snapshot, "wheelchair");
    let expected_s =
        7.0 + 4.3 * 2.7 + 5_f64.sqrt() + 325_f64.sqrt() + 1.0 + (20.0 + 2.3 * 3.5) + 14.0;

    let (fallback, blocking) = expect_blocked(route_with_closures(
        &snapshot,
        &["f4-east"],
        &["f4-m-near"],
        &wheelchair,
        &snapshot.closures,
        timestamp(F4_WORKS_FROM),
    ));

    assert_eq!(
        (route_nodes(&fallback), blocking),
        (
            vec![
                "f4-east",
                "f4-stairs",
                "m-stairs",
                "m-ramp",
                "f3-ramp",
                "f3-lift",
                "f4-lift",
                "f4-west",
                "f4-m-head",
                "f4-m-near",
            ],
            vec!["stairs-m-4".to_owned()]
        )
    );
    assert_cost(fallback.cost_s, expected_s);
}

/// Checks that when `f4-works` also closes the corridor to the floor 4
/// stairs, the route from `f4-east` to aisle M gives `Closed` with
/// `f4-works`: `f4-east` has no other edge.
#[test]
fn find_route_gives_closed_for_f4_works_in_test_building_variant() {
    let mut snapshot = test_building();
    let f4_works = snapshot
        .closures
        .iter_mut()
        .find(|closure| closure.key.as_str() == "f4-works")
        .unwrap();
    f4_works.edges.push(Key::new("f4-east-stairs"));
    snapshot.validate().unwrap();
    let default = profile_named(&snapshot, "default");

    let result = route_with_closures(
        &snapshot,
        &["f4-east"],
        &["f4-m-near"],
        &default,
        &snapshot.closures,
        timestamp(F4_WORKS_FROM),
    );

    assert_eq!(expect_closed(result), ["f4-works"]);
}
