//! Checks a few routes on the hand-made test building in `fixtures/`, with
//! its own route profiles.
//!
//! See `docs/routing.md` ("Testing": a step in a corridor blocks the
//! wheelchair profile, a parallel ramp lifts that), `docs/data-model.md`
//! ("Vertical connections") and `docs/development.md` ("Test data": the ramp
//! next to the step, the mezzanine without its ramp, the elevator stop on the
//! mezzanine). Goals, closures and the heuristic on the test building are
//! checked in `test_building_goals.rs`, `closures_test_building.rs` and
//! `heuristic_test_building.rs`.

#![allow(clippy::unwrap_used)]

mod common;

use common::{
    assert_cost, corridor, edge, expect_blocked, expect_found, profile_named, route_edges,
    route_in, route_nodes, stop, test_building,
};
use core_types::{Edge, EdgeKind, Snapshot};

/// Reads the test building without the ramp `f3-mezzanine-ramp`, the only
/// step-free way onto the mezzanine.
///
/// # Returns
///
/// The validated variant.
fn mezzanine_without_ramp() -> Snapshot {
    let mut snapshot = test_building();
    snapshot
        .edges
        .retain(|edge| edge.key.as_str() != "f3-mezzanine-ramp");
    snapshot.validate().unwrap();
    snapshot
}

/// Checks that a wheelchair reaches the mezzanine stacks by the lift to
/// floor 3 and the ramp, and what that costs at 1.0 m/s.
#[test]
fn find_route_takes_wheelchair_to_mezzanine_over_ramp() {
    let snapshot = test_building();
    let wheelchair = profile_named(&snapshot, "wheelchair");

    let route = expect_found(route_in(
        &snapshot,
        &["f2-entrance"],
        &["m-stacks"],
        &wheelchair,
    ));

    assert_eq!(
        route_nodes(&route),
        [
            "f2-entrance",
            "f2-lobby",
            "f2-west",
            "f2-lift",
            "f3-lift",
            "f3-ramp",
            "m-ramp",
            "m-stacks",
        ]
    );
}

/// Checks the cost of the wheelchair route to the mezzanine stacks.
///
/// Automatic door 3 m + 2 s; corridors 10 m and 6 m; lift from floor 2
/// (7.0 m) to floor 3 (10.5 m): 20 s + 2.3 s/m × 3.5 m + 0 s; corridor 1 m;
/// ramp √325 m; corridor √65 m; all at 1.0 m/s.
#[test]
fn find_route_costs_wheelchair_route_to_mezzanine() {
    let snapshot = test_building();
    let wheelchair = profile_named(&snapshot, "wheelchair");
    let expected_s =
        (3.0 + 2.0) + 10.0 + 6.0 + (20.0 + 2.3 * 3.5) + 1.0 + 325_f64.sqrt() + 65_f64.sqrt();

    let route = expect_found(route_in(
        &snapshot,
        &["f2-entrance"],
        &["m-stacks"],
        &wheelchair,
    ));

    assert_cost(route.cost_s, expected_s);
}

/// Checks that the default profile takes the main stairs to the mezzanine:
/// faster than the lift with its 20 s wait and 30 s penalty.
#[test]
fn find_route_takes_default_profile_to_mezzanine_over_stairs() {
    let snapshot = test_building();
    let default = profile_named(&snapshot, "default");

    let route = expect_found(route_in(
        &snapshot,
        &["f2-entrance"],
        &["m-stacks"],
        &default,
    ));

    assert_eq!(
        route_edges(&route),
        [
            "f2-entrance-door",
            "f2-lobby-step",
            "f2-step",
            "f2-step-east-display",
            "f2-display-east",
            "f2-east-stairs",
            "stairs-2-3",
            "stairs-3-m",
            "m-stairs-ramp",
            "m-ramp-stacks",
        ]
    );
}

/// Checks the cost of the default route to the mezzanine stacks.
///
/// Walking 3 + 4 + 1 + 2.5 + 2.5 + 7 m on floor 2 and √5 + √65 m on the
/// mezzanine at 1.3 m/s; the automatic door 2 s; stairs at 4.3 s/m from
/// 7.0 m to 10.5 m and from 10.5 m to 11.3 m.
#[test]
fn find_route_costs_default_route_to_mezzanine() {
    let snapshot = test_building();
    let default = profile_named(&snapshot, "default");
    let walking_m = 20.0 + 5_f64.sqrt() + 65_f64.sqrt();
    let expected_s = walking_m / 1.3 + 2.0 + 4.3 * 3.5 + 4.3 * 0.8;

    let route = expect_found(route_in(
        &snapshot,
        &["f2-entrance"],
        &["m-stacks"],
        &default,
    ));

    assert_cost(route.cost_s, expected_s);
}

/// Checks that the step on floor 2 blocks the wheelchair route to the
/// display case behind it, and that the step is the edge reported.
#[test]
fn find_route_reports_step_blocking_wheelchair_to_display() {
    let snapshot = test_building();
    let wheelchair = profile_named(&snapshot, "wheelchair");

    let (fallback, blocking) = expect_blocked(route_in(
        &snapshot,
        &["f2-entrance"],
        &["f2-display"],
        &wheelchair,
    ));

    assert_eq!(
        (route_nodes(&fallback), blocking),
        (
            vec![
                "f2-entrance",
                "f2-lobby",
                "f2-step-west",
                "f2-step-east",
                "f2-display",
            ],
            vec!["f2-step".to_owned()]
        )
    );
}

/// Checks that a ramp next to the step lifts the block: the wheelchair route
/// to the display case takes it, 3 m + 2 s + 4 m + 1 m + 2.5 m at 1.0 m/s.
#[test]
fn find_route_takes_wheelchair_over_ramp_next_to_step() {
    let mut snapshot = test_building();
    snapshot.edges.push(Edge {
        slope_pct: 4.0,
        ..edge(
            "f2-step-ramp",
            EdgeKind::Ramp,
            "f2-step-west",
            "f2-step-east",
        )
    });
    snapshot.validate().unwrap();
    let wheelchair = profile_named(&snapshot, "wheelchair");

    let route = expect_found(route_in(
        &snapshot,
        &["f2-entrance"],
        &["f2-display"],
        &wheelchair,
    ));

    assert_eq!(
        route_edges(&route),
        [
            "f2-entrance-door",
            "f2-lobby-step",
            "f2-step-ramp",
            "f2-step-east-display",
        ]
    );
    assert_cost(route.cost_s, 12.5);
}

/// Checks that without its ramp the mezzanine stacks are `Blocked` for a
/// wheelchair from the lift on floor 3: the elevator skips 3.5, and the
/// stairs from floor 3 to the mezzanine are the edge reported.
///
/// The fallback walks at 1.0 m/s: corridors 1 m, 5 m, 6 m, 1 m, 1 m, 12 m and
/// 7 m on floor 3; stairs 4.3 s/m from 10.5 m to 11.3 m; corridors √5 m and
/// √65 m on the mezzanine. Down the lift to the stairs on floor 2 or up to
/// those on floor 4 costs a 28.05 s ride before any stairs.
#[test]
fn find_route_blocks_wheelchair_to_mezzanine_without_ramp() {
    let snapshot = mezzanine_without_ramp();
    let wheelchair = profile_named(&snapshot, "wheelchair");
    let expected_s = 33.0 + 4.3 * 0.8 + 5_f64.sqrt() + 65_f64.sqrt();

    let (fallback, blocking) = expect_blocked(route_in(
        &snapshot,
        &["f3-lift"],
        &["m-stacks"],
        &wheelchair,
    ));

    assert_eq!(
        (route_nodes(&fallback), blocking),
        (
            vec![
                "f3-lift",
                "f3-ramp",
                "f3-west",
                "f3-k-head",
                "f3-head",
                "f3-l-head",
                "f3-east",
                "f3-stairs",
                "m-stairs",
                "m-ramp",
                "m-stacks",
            ],
            vec!["stairs-3-m".to_owned()]
        )
    );
    assert_cost(fallback.cost_s, expected_s);
}

/// Checks that an elevator stop on the mezzanine gives a wheelchair a route
/// to the stacks again, without the ramp: one ride from floor 2 that passes
/// the stop on floor 3.
///
/// The lift gets a stop `m-lift` at (2, 9) on the mezzanine, between its
/// stops on floors 3 and 4, so `lift-3-4` becomes `lift-3-m` and `lift-m-4`
/// (one chain of elevator edges), and a corridor to the stacks. At 1.0 m/s,
/// no elevator penalty: automatic door 3 m + 2 s; corridors 10 m and 6 m;
/// ride from floor 2 (7.0 m) to the mezzanine (11.3 m): 20 s + 2.3 s/m ×
/// 4.3 m; corridor √101 m.
#[test]
fn find_route_takes_wheelchair_to_mezzanine_over_lift_stop() {
    let mut snapshot = mezzanine_without_ramp();
    snapshot
        .edges
        .retain(|edge| edge.key.as_str() != "lift-3-4");
    snapshot
        .nodes
        .push(stop("m-lift", "mezzanine", 2.0, 9.0, "lift"));
    for (key, from_node, to_node) in [
        ("lift-3-m", "f3-lift", "m-lift"),
        ("lift-m-4", "m-lift", "f4-lift"),
    ] {
        snapshot.edges.push(Edge {
            width_m: 1.1,
            ..edge(key, EdgeKind::Elevator, from_node, to_node)
        });
    }
    snapshot
        .edges
        .push(corridor("m-lift-stacks", "m-lift", "m-stacks"));
    snapshot.validate().unwrap();
    let wheelchair = profile_named(&snapshot, "wheelchair");
    let expected_s = (3.0 + 2.0) + 10.0 + 6.0 + (20.0 + 2.3 * 4.3) + 101_f64.sqrt();

    let route = expect_found(route_in(
        &snapshot,
        &["f2-entrance"],
        &["m-stacks"],
        &wheelchair,
    ));

    assert_eq!(
        route_nodes(&route),
        [
            "f2-entrance",
            "f2-lobby",
            "f2-west",
            "f2-lift",
            "f3-lift",
            "m-lift",
            "m-stacks",
        ]
    );
    assert_cost(route.cost_s, expected_s);
}
