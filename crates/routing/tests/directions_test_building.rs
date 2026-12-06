//! Checks `directions` on routes found on the test building in `fixtures/`.
//!
//! See `docs/routing.md` ("From node sequence to directions") and issue #13.

#![allow(clippy::unwrap_used)]

mod common;

use common::directions::{arrival_rack, arrive, assert_steps, change_level, landmark, turn, walk};
use common::{at, expect_found, profile_named, route_in, test_building};
use core_types::{ConnectorKind, TurnDirection};
use routing::directions;

/// Checks the directions from the main entrance to the lift on floor 2:
/// north 3 m, left at the lobby (north to west, +90°), west 10 m, right
/// at the west junction (west to north, -90°), north 6 m.
#[test]
fn directions_on_test_building_turn_left_and_right_on_one_floor() {
    let snapshot = test_building();
    let default = profile_named(&snapshot, "default");
    let route = expect_found(route_in(
        &snapshot,
        &["f2-entrance"],
        &["f2-lift"],
        &default,
    ));

    let steps = directions(&snapshot, &route, at()).unwrap();

    assert_steps(
        &steps,
        &[
            walk(3.0, Vec::new()),
            turn(
                TurnDirection::Left,
                90.0,
                Some(landmark("f2-lobby", Some("Lobby"), &[])),
            ),
            walk(10.0, Vec::new()),
            turn(TurnDirection::Right, -90.0, None),
            walk(6.0, Vec::new()),
            arrive(Vec::new()),
        ],
    );
}

/// Checks the directions of the default route from the main entrance to the
/// mezzanine stacks, over the main stairs past floor 3.
///
/// Floor 2: north 3 m, right at the lobby, east 4 + 1 + 2.5 + 2.5 m, left
/// at the east junction, north 7 m. One level change by the stairs to the
/// mezzanine. There: √5 m to the ramp, where the heading turns from
/// (-2, -1) to (-8, 1): cross -10, dot 15, so -atan(2/3) ≈ -33.7°, a slight
/// right; then √65 m to the stacks, where rack Z01 is.
#[test]
fn directions_on_test_building_take_stairs_to_mezzanine() {
    let snapshot = test_building();
    let default = profile_named(&snapshot, "default");
    let route = expect_found(route_in(
        &snapshot,
        &["f2-entrance"],
        &["m-stacks"],
        &default,
    ));

    let steps = directions(&snapshot, &route, at()).unwrap();

    assert_steps(
        &steps,
        &[
            walk(3.0, Vec::new()),
            turn(
                TurnDirection::Right,
                -90.0,
                Some(landmark("f2-lobby", Some("Lobby"), &[])),
            ),
            walk(10.0, Vec::new()),
            turn(TurnDirection::Left, 90.0, None),
            walk(7.0, Vec::new()),
            change_level(ConnectorKind::Stairs, "mezzanine", 3.5, "Mezzanine 3½"),
            walk(5_f64.sqrt(), Vec::new()),
            turn(
                TurnDirection::SlightRight,
                -(2.0_f64 / 3.0).atan().to_degrees(),
                Some(landmark("m-ramp", Some("Ramp to floor 3"), &[])),
            ),
            walk(65_f64.sqrt(), Vec::new()),
            arrive(vec![arrival_rack("m-z01", "Z01", None)]),
        ],
    );
}

/// Checks the directions of the wheelchair route from the main entrance to
/// aisle M on floor 4, by the lift past floor 3.
///
/// Floor 2 as to the lift: north 3 m, left at the lobby, west 10 m, right,
/// north 6 m. One level change by the lift to floor 4; the QR code on the
/// floor 3 stop is not listed. Floor 4: south 6 m, left (+90°) at the west
/// junction, east 6 m, left at aisle M, north 2 m to racks M01 and M02.
#[test]
fn directions_on_test_building_take_lift_to_floor_4() {
    let snapshot = test_building();
    let wheelchair = profile_named(&snapshot, "wheelchair");
    let route = expect_found(route_in(
        &snapshot,
        &["f2-entrance"],
        &["f4-m-near"],
        &wheelchair,
    ));

    let steps = directions(&snapshot, &route, at()).unwrap();

    assert_steps(
        &steps,
        &[
            walk(3.0, Vec::new()),
            turn(
                TurnDirection::Left,
                90.0,
                Some(landmark("f2-lobby", Some("Lobby"), &[])),
            ),
            walk(10.0, Vec::new()),
            turn(TurnDirection::Right, -90.0, None),
            walk(6.0, Vec::new()),
            change_level(ConnectorKind::Elevator, "floor-4", 4.0, "Floor 4"),
            walk(6.0, Vec::new()),
            turn(TurnDirection::Left, 90.0, None),
            walk(6.0, Vec::new()),
            turn(
                TurnDirection::Left,
                90.0,
                Some(landmark("f4-m-head", Some("Aisle M"), &[])),
            ),
            walk(2.0, Vec::new()),
            arrive(vec![
                arrival_rack("f4-m01", "M01", None),
                arrival_rack("f4-m02", "M02", None),
            ]),
        ],
    );
}

/// Checks the directions of the wheelchair route from the main entrance to
/// the mezzanine stacks: the lift to floor 3, then the ramp to the
/// mezzanine, each its own level change.
///
/// Floor 2 as to the lift: north 3 m, left at the lobby, west 10 m, right,
/// north 6 m. The lift to floor 3. Floor 3: south 1 m from the lift to the
/// ramp's entry node; no turn after the lift, none onto the ramp. The ramp
/// edge to the mezzanine ((2, 8) to (20, 9)) is a level change of kind
/// `ramp`, and its √325 m are in no walk. Mezzanine: √65 m to the stacks,
/// with no turn off the ramp, where rack Z01 is.
#[test]
fn directions_on_test_building_take_lift_and_ramp_to_mezzanine() {
    let snapshot = test_building();
    let wheelchair = profile_named(&snapshot, "wheelchair");
    let route = expect_found(route_in(
        &snapshot,
        &["f2-entrance"],
        &["m-stacks"],
        &wheelchair,
    ));

    let steps = directions(&snapshot, &route, at()).unwrap();

    assert_steps(
        &steps,
        &[
            walk(3.0, Vec::new()),
            turn(
                TurnDirection::Left,
                90.0,
                Some(landmark("f2-lobby", Some("Lobby"), &[])),
            ),
            walk(10.0, Vec::new()),
            turn(TurnDirection::Right, -90.0, None),
            walk(6.0, Vec::new()),
            change_level(ConnectorKind::Elevator, "floor-3", 3.0, "Floor 3"),
            walk(1.0, Vec::new()),
            change_level(ConnectorKind::Ramp, "mezzanine", 3.5, "Mezzanine 3½"),
            walk(65_f64.sqrt(), Vec::new()),
            arrive(vec![arrival_rack("m-z01", "Z01", None)]),
        ],
    );
}
