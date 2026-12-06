//! Checks the walks and turns of `directions`: straight segments merge into
//! one walk, and a bend becomes a turn by its angle.
//!
//! See `docs/routing.md` ("From node sequence to directions") and issue #13.
//! The tests build a small snapshot in code; x points east and y north, so a
//! turn from heading east to heading north is a left turn of +90°. Level
//! changes, landmarks and arrival, errors and the test building each have
//! their own `directions_*.rs` file.

#![allow(clippy::unwrap_used)]

mod common;

use common::directions::{
    arrive, assert_steps, change_level, corridors_along, directions_through, stairs_snapshot, turn,
    walk,
};
use common::{corridor, flat_snapshot, junction};
use core_types::{ConnectorKind, TurnDirection};

/// Checks the turn at `b` on the route a (0, 0) → b (10, 0) → c, where c
/// lies `dx`, `dy` metres from b: the incoming heading is east.
///
/// # Arguments
///
/// * `dx` - How far c lies east of b, in metres.
/// * `dy` - How far c lies north of b, in metres.
/// * `direction` - The expected turn class.
/// * `angle_deg` - The expected signed angle, in degrees.
///
/// # Panics
///
/// Panics if the directions are not a 10 m walk, that turn without a
/// landmark, a walk to c and the arrival.
fn assert_turn_at_b(dx: f64, dy: f64, direction: TurnDirection, angle_deg: f64) {
    let snapshot = flat_snapshot(
        vec![
            junction("a", "floor", 0.0, 0.0),
            junction("b", "floor", 10.0, 0.0),
            junction("c", "floor", 10.0 + dx, dy),
        ],
        corridors_along(&["a", "b", "c"]),
    );

    let steps = directions_through(&snapshot, &["a", "b", "c"]).unwrap();

    assert_steps(
        &steps,
        &[
            walk(10.0, Vec::new()),
            turn(direction, angle_deg, None),
            walk(dx.hypot(dy), Vec::new()),
            arrive(Vec::new()),
        ],
    );
}

/// Checks the route a (0, 0) → b (10, 0) → c, where c lies `dx`, `dy`
/// metres from b, is one straight walk.
///
/// # Arguments
///
/// * `dx` - How far c lies east of b, in metres.
/// * `dy` - How far c lies north of b, in metres.
///
/// # Panics
///
/// Panics if the directions are not one walk of 10 m plus b to c, and the
/// arrival.
fn assert_straight_at_b(dx: f64, dy: f64) {
    let snapshot = flat_snapshot(
        vec![
            junction("a", "floor", 0.0, 0.0),
            junction("b", "floor", 10.0, 0.0),
            junction("c", "floor", 10.0 + dx, dy),
        ],
        corridors_along(&["a", "b", "c"]),
    );

    let steps = directions_through(&snapshot, &["a", "b", "c"]).unwrap();

    assert_steps(
        &steps,
        &[walk(10.0 + dx.hypot(dy), Vec::new()), arrive(Vec::new())],
    );
}

/// Checks that a bend of atan(1/4) ≈ 14° is straight on: the two segments,
/// 3 m and √17 m, merge into one walk.
#[test]
fn directions_merges_straight_segments_into_one_walk() {
    let snapshot = flat_snapshot(
        vec![
            junction("a", "floor", 0.0, 0.0),
            junction("b", "floor", 3.0, 0.0),
            junction("c", "floor", 7.0, 1.0),
        ],
        corridors_along(&["a", "b", "c"]),
    );

    let steps = directions_through(&snapshot, &["a", "b", "c"]).unwrap();

    assert_steps(
        &steps,
        &[walk(3.0 + 17_f64.sqrt(), Vec::new()), arrive(Vec::new())],
    );
}

/// Checks that a bend left of atan(0.34) ≈ 18.8°, under `STRAIGHT_MAX_DEG`,
/// gives no turn.
#[test]
fn directions_treats_small_left_bend_as_straight_on() {
    assert_straight_at_b(10.0, 3.4);
}

/// Checks that a bend right of atan(0.34) ≈ -18.8°, under `STRAIGHT_MAX_DEG`
/// in absolute value, gives no turn.
#[test]
fn directions_treats_small_right_bend_as_straight_on() {
    assert_straight_at_b(10.0, -3.4);
}

/// Checks that atan(0.39) ≈ 21.3°, just above `STRAIGHT_MAX_DEG`, is a
/// slight left turn.
#[test]
fn directions_gives_slight_left_above_straight_max() {
    assert_turn_at_b(
        10.0,
        3.9,
        TurnDirection::SlightLeft,
        0.39_f64.atan().to_degrees(),
    );
}

/// Checks that exactly 45°, `SLIGHT_MAX_DEG`, is still a slight left turn.
#[test]
fn directions_gives_slight_left_at_slight_max() {
    assert_turn_at_b(5.0, 5.0, TurnDirection::SlightLeft, 45.0);
}

/// Checks that atan(1.04) ≈ 46.1°, just above `SLIGHT_MAX_DEG`, is a left
/// turn.
#[test]
fn directions_gives_left_above_slight_max() {
    assert_turn_at_b(5.0, 5.2, TurnDirection::Left, 1.04_f64.atan().to_degrees());
}

/// Checks that turning from east to north is a left turn of +90°.
#[test]
fn directions_gives_left_for_quarter_turn_counter_clockwise() {
    assert_turn_at_b(0.0, 5.0, TurnDirection::Left, 90.0);
}

/// Checks that 180° - atan(1.04) ≈ 133.9°, just below `SHARP_MIN_DEG`, is
/// still a left turn.
#[test]
fn directions_gives_left_below_sharp_min() {
    assert_turn_at_b(
        -5.0,
        5.2,
        TurnDirection::Left,
        180.0 - 1.04_f64.atan().to_degrees(),
    );
}

/// Checks that exactly 135°, `SHARP_MIN_DEG`, is a sharp left turn.
#[test]
fn directions_gives_sharp_left_at_sharp_min() {
    assert_turn_at_b(-5.0, 5.0, TurnDirection::SharpLeft, 135.0);
}

/// Checks that turning back is +180°, the top of (-180, 180], so a sharp
/// left turn.
#[test]
fn directions_gives_u_turn_as_sharp_left_of_180_deg() {
    assert_turn_at_b(-5.0, 0.0, TurnDirection::SharpLeft, 180.0);
}

/// Checks that atan(-0.39) ≈ -21.3° is a slight right turn.
#[test]
fn directions_gives_slight_right_above_straight_max() {
    assert_turn_at_b(
        10.0,
        -3.9,
        TurnDirection::SlightRight,
        -0.39_f64.atan().to_degrees(),
    );
}

/// Checks that exactly -45° is still a slight right turn.
#[test]
fn directions_gives_slight_right_at_slight_max() {
    assert_turn_at_b(5.0, -5.0, TurnDirection::SlightRight, -45.0);
}

/// Checks that -atan(1.04) ≈ -46.1° is a right turn.
#[test]
fn directions_gives_right_above_slight_max() {
    assert_turn_at_b(
        5.0,
        -5.2,
        TurnDirection::Right,
        -1.04_f64.atan().to_degrees(),
    );
}

/// Checks that turning from east to south is a right turn of -90°.
#[test]
fn directions_gives_right_for_quarter_turn_clockwise() {
    assert_turn_at_b(0.0, -5.0, TurnDirection::Right, -90.0);
}

/// Checks that -(180° - atan(1.04)) ≈ -133.9° is still a right turn.
#[test]
fn directions_gives_right_below_sharp_min() {
    assert_turn_at_b(
        -5.0,
        -5.2,
        TurnDirection::Right,
        -(180.0 - 1.04_f64.atan().to_degrees()),
    );
}

/// Checks that exactly -135° is a sharp right turn.
#[test]
fn directions_gives_sharp_right_at_sharp_min() {
    assert_turn_at_b(-5.0, -5.0, TurnDirection::SharpRight, -135.0);
}

/// Checks that a segment of zero planar length adds 0 m and counts as
/// straight on: a → b → b′ → c along one line is one 10 m walk.
#[test]
fn directions_counts_zero_length_segment_as_straight_on() {
    let snapshot = flat_snapshot(
        vec![
            junction("a", "floor", 0.0, 0.0),
            junction("b", "floor", 5.0, 0.0),
            junction("b-twin", "floor", 5.0, 0.0),
            junction("c", "floor", 10.0, 0.0),
        ],
        corridors_along(&["a", "b", "b-twin", "c"]),
    );

    let steps = directions_through(&snapshot, &["a", "b", "b-twin", "c"]).unwrap();

    assert_steps(&steps, &[walk(10.0, Vec::new()), arrive(Vec::new())]);
}

/// Checks that the heading carries over a segment of zero planar length: on
/// a (0, 0) → b (10, 0) → b′ (10, 0) → c (10, 5), the turn from east to
/// north is still a left turn of +90°. Neither b nor b′ is a landmark.
#[test]
fn directions_finds_turn_right_after_zero_length_segment() {
    let snapshot = flat_snapshot(
        vec![
            junction("a", "floor", 0.0, 0.0),
            junction("b", "floor", 10.0, 0.0),
            junction("b-twin", "floor", 10.0, 0.0),
            junction("c", "floor", 10.0, 5.0),
        ],
        corridors_along(&["a", "b", "b-twin", "c"]),
    );

    let steps = directions_through(&snapshot, &["a", "b", "b-twin", "c"]).unwrap();

    assert_steps(
        &steps,
        &[
            walk(10.0, Vec::new()),
            turn(TurnDirection::Left, 90.0, None),
            walk(5.0, Vec::new()),
            arrive(Vec::new()),
        ],
    );
}

/// Checks that walk distances are planar and ignore `length_override_m`,
/// which only stairs and elevator edges have: the vertical stairs edge adds
/// nothing to the walks on either side.
#[test]
fn directions_measures_walks_in_the_plane() {
    let mut snapshot = stairs_snapshot();
    snapshot.edges[1].length_override_m = Some(12.0);
    snapshot.nodes.push(junction("b", "first", 10.0, 4.0));
    snapshot.edges.push(corridor("s1-b", "s1", "b"));
    snapshot.validate().unwrap();

    let steps = directions_through(&snapshot, &["a", "s0", "s1", "b"]).unwrap();

    assert_steps(
        &steps,
        &[
            walk(10.0, Vec::new()),
            change_level(ConnectorKind::Stairs, "first", 1.0, "first"),
            walk(4.0, Vec::new()),
            arrive(Vec::new()),
        ],
    );
}
