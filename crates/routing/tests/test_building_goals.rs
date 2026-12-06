//! Checks where routes on the test building end: at the nearest access point
//! of a table, and at the rack of an item's active placement.
//!
//! See `docs/routing.md` ("Start and destination": the nearest access point
//! wins, a temporary placement replaces the permanent ones while it is
//! active; "Closures and temporary obstacles": half-open time windows;
//! "Testing") and issue #14. The test building is read from
//! `fixtures/test-building.json`. In it, table `f2-t01` (T01) has the access
//! points `f2-table-south` (12, 4) and `f2-table-north` (12, 6), and "The
//! Snow Queen" (`snow-queen`) stands permanently on rack `f3-k03` (access
//! node `f3-k-far`) and temporarily on T01 up to 6 January 2027 18:00.

#![allow(clippy::unwrap_used)]

mod common;

use common::{
    assert_cost, at, expect_found, profile_named, route_in, route_nodes, route_with_closures,
    test_building, timestamp,
};
use core_types::{Key, RouteProfile, Snapshot, Timestamp};
use routing::{RouteResult, goals_for_item};

/// End of the display of `snow-queen` on table `f2-t01`, in UTC; not part of
/// the window.
const DISPLAY_TO: &str = "2027-01-06T18:00:00Z";

/// Routes from a node to the goals of an item at a moment, without closures.
///
/// # Arguments
///
/// * `snapshot` - The building.
/// * `start` - The key of the start node, as text.
/// * `item` - The key of the item, as text.
/// * `profile` - The route profile.
/// * `at` - The moment the route is walked.
///
/// # Returns
///
/// The result of `find_route`.
fn route_to_item(
    snapshot: &Snapshot,
    start: &str,
    item: &str,
    profile: &RouteProfile,
    at: Timestamp,
) -> RouteResult {
    let goals = goals_for_item(snapshot, Key::new(item), at);
    let goals: Vec<&str> = goals.iter().map(Key::as_str).collect();
    route_with_closures(snapshot, &[start], &goals, profile, &[], at)
}

/// Checks that a route to table T01 ends at its nearest access point, the
/// south side, even though the north side is listed first.
///
/// At 1.3 m/s: automatic door 3 m + 2 s, corridor 1 m. The north side lies
/// behind the south side, 2 × √3.25 m further round the table.
#[test]
fn find_route_ends_at_nearest_access_point_of_table() {
    let snapshot = test_building();
    let default = profile_named(&snapshot, "default");

    let route = expect_found(route_in(
        &snapshot,
        &["f2-entrance"],
        &["f2-table-north", "f2-table-south"],
        &default,
    ));

    assert_eq!(route_nodes(&route).last(), Some(&"f2-table-south"));
    assert_cost(route.cost_s, 4.0 / 1.3 + 2.0);
}

/// Checks that while the display of `snow-queen` on table T01 is active, the
/// route to that item ends at the table, not at its permanent rack K03.
///
/// At 1.3 m/s: automatic door 3 m + 2 s, corridor 1 m.
#[test]
fn find_route_ends_at_temporary_placement_while_active() {
    let snapshot = test_building();
    let default = profile_named(&snapshot, "default");

    let route = expect_found(route_to_item(
        &snapshot,
        "f2-entrance",
        "snow-queen",
        &default,
        at(),
    ));

    assert_eq!(route_nodes(&route).last(), Some(&"f2-table-south"));
    assert_cost(route.cost_s, 4.0 / 1.3 + 2.0);
}

/// Checks that from the `valid_to` of the display on, the route to
/// `snow-queen` ends at its permanent rack K03 on floor 3 again.
///
/// At 1.3 m/s: walking 3 + 4 + 1 + 2.5 + 2.5 + 7 m on floor 2 and
/// 7 + 12 + 1 + 1 + 2 + 2 m on floor 3; the automatic door 2 s; stairs
/// 4.3 s/m from 7.0 m to 10.5 m. The lift instead costs a 58.05 s ride.
#[test]
fn find_route_ends_at_permanent_placement_after_temporary_one() {
    let snapshot = test_building();
    let default = profile_named(&snapshot, "default");
    let expected_s = 45.0 / 1.3 + 2.0 + 4.3 * 3.5;

    let route = expect_found(route_to_item(
        &snapshot,
        "f2-entrance",
        "snow-queen",
        &default,
        timestamp(DISPLAY_TO),
    ));

    assert_eq!(route_nodes(&route).last(), Some(&"f3-k-far"));
    assert_cost(route.cost_s, expected_s);
}
