//! Checks the results `Closed` and `Unreachable` that closures lead to: which
//! closures a `Closed` result lists and in what order, and when a closure
//! together with a profile or a closed edge gives `Closed` or `Unreachable`.
//!
//! See `docs/routing.md` ("Closures and temporary obstacles", "When no
//! accessible route exists": a route that only exists through an active
//! closure gives `Closed`) and ADR 0009. The snapshots are flat and walked at
//! 1 m/s, so a cost in seconds equals the metres walked. The closures below
//! are active from 09:00 up to 11:00 on 7 December 2026; every route is
//! walked at 10:00 unless a test says otherwise.

#![allow(clippy::unwrap_used)]

mod common;

use common::{
    at, closure, corridor, edge, expect_closed, flat_snapshot, junction, open_profile,
    route_with_closures,
};
use core_types::{Closure, Edge, EdgeKind, EdgeStatus, RouteProfile, Snapshot};
use routing::RouteResult;

/// Start of the closures of the small snapshots, in UTC.
const WORKS_FROM: &str = "2026-12-07T09:00:00Z";

/// End of the closures of the small snapshots, in UTC; not part of the window.
const WORKS_TO: &str = "2026-12-07T11:00:00Z";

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
