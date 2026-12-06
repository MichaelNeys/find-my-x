//! Checks closures on the test building: the closure `f4-works` reroutes the
//! routes to aisle M on floor 4 while it is active, and no longer does after.
//!
//! See `docs/routing.md` ("Closures and temporary obstacles", "Testing") and
//! ADR 0009. The test building is read from `fixtures/test-building.json`;
//! one test changes it in memory.

#![allow(clippy::unwrap_used)]

mod common;

use common::{
    assert_cost, expect_blocked, expect_closed, expect_found, profile_named, route_edges,
    route_nodes, route_with_closures, test_building, timestamp,
};
use core_types::Key;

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
