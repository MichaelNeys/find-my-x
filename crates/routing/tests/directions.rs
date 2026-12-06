//! Checks `directions`: the node sequence of a route becomes walks, turns,
//! level changes and an arrival.
//!
//! See `docs/routing.md` ("From node sequence to directions") and issue #13.
//! The rule tests build a small snapshot in code; x points east and y north,
//! so a turn from heading east to heading north is a left turn of +90°. The
//! last four tests walk routes on the test building in `fixtures/`.

#![allow(clippy::unwrap_used)]

mod common;

use common::{
    at, corridor, edge, elevator, expect_found, flat_snapshot, junction, level, node_keys,
    profile_named, route_in, snapshot, stairwell, stop, test_building, timestamp,
};
use core_types::{
    ArrivalRack, ConnectorKind, DirectionStep, Edge, EdgeKind, Key, Landmark, Node, Ordinal,
    QrCode, Rack, RackAccess, RackKind, Snapshot, TurnDirection, VerticalConnector,
};
use routing::{DirectionsError, Route, directions};

/// Tolerance for comparing distances in metres and angles in degrees.
const TOLERANCE: f64 = 1e-9;

/// Builds the route through nodes, with an edge `"<from>-<to>"` per segment.
///
/// # Arguments
///
/// * `nodes` - The keys of the nodes, in walking order.
///
/// # Returns
///
/// The route, with cost 0 s; `directions` does not read the cost.
fn route_through(nodes: &[&str]) -> Route {
    Route {
        nodes: node_keys(nodes),
        edges: nodes
            .windows(2)
            .map(|pair| Key::new(format!("{}-{}", pair[0], pair[1])))
            .collect(),
        cost_s: 0.0,
    }
}

/// Builds the corridors that [`route_through`] walks.
///
/// # Arguments
///
/// * `nodes` - The keys of the nodes, in walking order.
///
/// # Returns
///
/// One corridor `"<from>-<to>"` per pair of consecutive nodes.
fn corridors_along(nodes: &[&str]) -> Vec<Edge> {
    nodes
        .windows(2)
        .map(|pair| corridor(&format!("{}-{}", pair[0], pair[1]), pair[0], pair[1]))
        .collect()
}

/// Gives the directions of the route through nodes, walked at [`at`].
///
/// # Arguments
///
/// * `snapshot` - The building.
/// * `nodes` - The keys of the route's nodes, in walking order.
///
/// # Returns
///
/// The result of `directions`.
fn directions_through(
    snapshot: &Snapshot,
    nodes: &[&str],
) -> Result<Vec<DirectionStep>, DirectionsError> {
    directions(snapshot, &route_through(nodes), at())
}

/// Builds a node with a label.
///
/// # Arguments
///
/// * `node` - The node without a label.
/// * `label` - The label.
///
/// # Returns
///
/// The node with the label.
fn labelled(node: Node, label: &str) -> Node {
    Node {
        label: Some(label.to_owned()),
        ..node
    }
}

/// Builds a QR code in use that points to a node.
///
/// # Arguments
///
/// * `code` - The code on the sticker.
/// * `node` - The key of the node.
///
/// # Returns
///
/// The QR code, not retired.
fn qr_code(code: &str, node: &str) -> QrCode {
    QrCode {
        code: code.to_owned(),
        node: Some(Key::new(node)),
        retired_at: None,
    }
}

/// Builds a table on level `floor` with an optional time window.
///
/// # Arguments
///
/// * `key` - The key of the rack.
/// * `code` - The code the visitor sees.
/// * `valid_from` - Start of a temporary rack, a UTC time; `None` if open.
/// * `valid_to` - End of a temporary rack, a UTC time; `None` if open.
///
/// # Returns
///
/// The rack, 1 m by 1 m at the origin.
fn table(key: &str, code: &str, valid_from: Option<&str>, valid_to: Option<&str>) -> Rack {
    Rack {
        key: Key::new(key),
        level: Key::new("floor"),
        aisle: None,
        code: code.to_owned(),
        kind: RackKind::Table,
        group: None,
        x: 0.0,
        y: 0.0,
        width_m: 1.0,
        depth_m: 1.0,
        rotation_deg: 0.0,
        valid_from: valid_from.map(timestamp),
        valid_to: valid_to.map(timestamp),
    }
}

/// Builds an access point of a rack.
///
/// # Arguments
///
/// * `rack` - The key of the rack.
/// * `node` - The key of the node.
/// * `label` - The side, such as "north", if any.
///
/// # Returns
///
/// The access point.
fn access(rack: &str, node: &str, label: Option<&str>) -> RackAccess {
    RackAccess {
        rack: Key::new(rack),
        node: Key::new(node),
        label: label.map(str::to_owned),
    }
}

/// Builds the expected walk step.
///
/// # Arguments
///
/// * `distance_m` - The planar length, in metres.
/// * `passes` - The landmarks passed, in walking order.
///
/// # Returns
///
/// The step.
fn walk(distance_m: f64, passes: Vec<Landmark>) -> DirectionStep {
    DirectionStep::Walk { distance_m, passes }
}

/// Builds the expected turn step.
///
/// # Arguments
///
/// * `direction` - The turn class.
/// * `angle_deg` - The signed angle, in degrees, positive to the left.
/// * `at` - The landmark at the turn, if any.
///
/// # Returns
///
/// The step.
fn turn(direction: TurnDirection, angle_deg: f64, at: Option<Landmark>) -> DirectionStep {
    DirectionStep::Turn {
        direction,
        angle_deg,
        at,
    }
}

/// Builds the expected level change step.
///
/// # Arguments
///
/// * `connector` - Stairs, elevator or ramp.
/// * `level` - The key of the level arrived on.
/// * `ordinal` - Its ordinal.
/// * `level_name` - Its name.
///
/// # Returns
///
/// The step.
fn change_level(
    connector: ConnectorKind,
    level: &str,
    ordinal: f64,
    level_name: &str,
) -> DirectionStep {
    DirectionStep::ChangeLevel {
        connector,
        level: Key::new(level),
        ordinal: Ordinal::new(ordinal).unwrap(),
        level_name: level_name.to_owned(),
    }
}

/// Builds the expected arrival step.
///
/// # Arguments
///
/// * `racks` - The racks at the goal, in snapshot order.
///
/// # Returns
///
/// The step.
fn arrive(racks: Vec<ArrivalRack>) -> DirectionStep {
    DirectionStep::Arrive { racks }
}

/// Builds an expected landmark.
///
/// # Arguments
///
/// * `node` - The key of the node.
/// * `label` - Its label, if any.
/// * `qr_codes` - The codes in use that point to it.
///
/// # Returns
///
/// The landmark.
fn landmark(node: &str, label: Option<&str>, qr_codes: &[&str]) -> Landmark {
    Landmark {
        node: Key::new(node),
        label: label.map(str::to_owned),
        qr_codes: qr_codes.iter().map(|code| (*code).to_owned()).collect(),
    }
}

/// Builds an expected rack at the goal.
///
/// # Arguments
///
/// * `rack` - The key of the rack.
/// * `code` - Its code.
/// * `side` - The label of the access point, if any.
///
/// # Returns
///
/// The arrival rack.
fn arrival_rack(rack: &str, code: &str, side: Option<&str>) -> ArrivalRack {
    ArrivalRack {
        rack: Key::new(rack),
        code: code.to_owned(),
        side: side.map(str::to_owned),
    }
}

/// Checks that two step lists are equal, distances and angles within
/// [`TOLERANCE`].
///
/// # Arguments
///
/// * `actual` - The steps `directions` gave.
/// * `expected` - The steps worked out by hand.
///
/// # Panics
///
/// Panics, showing both lists, if they differ.
fn assert_steps(actual: &[DirectionStep], expected: &[DirectionStep]) {
    let message = format!("steps {actual:#?}\nexpected {expected:#?}");
    assert_eq!(actual.len(), expected.len(), "{message}");
    for (actual_step, expected_step) in actual.iter().zip(expected) {
        match (actual_step, expected_step) {
            (
                DirectionStep::Walk { distance_m, passes },
                DirectionStep::Walk {
                    distance_m: expected_distance_m,
                    passes: expected_passes,
                },
            ) => {
                assert!(
                    (distance_m - expected_distance_m).abs() < TOLERANCE,
                    "{message}"
                );
                assert_eq!(passes, expected_passes, "{message}");
            }
            (
                DirectionStep::Turn {
                    direction,
                    angle_deg,
                    at,
                },
                DirectionStep::Turn {
                    direction: expected_direction,
                    angle_deg: expected_angle_deg,
                    at: expected_at,
                },
            ) => {
                assert_eq!(direction, expected_direction, "{message}");
                assert!(
                    (angle_deg - expected_angle_deg).abs() < TOLERANCE,
                    "{message}"
                );
                assert_eq!(at, expected_at, "{message}");
            }
            _ => assert_eq!(actual_step, expected_step, "{message}"),
        }
    }
}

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

/// Builds two levels joined by a stairwell `stairs`: a (0, 0) and stop s0
/// (10, 0) on `ground`, stop s1 (10, 0) on `first`.
///
/// # Returns
///
/// The snapshot, validated.
fn stairs_snapshot() -> Snapshot {
    snapshot(
        vec![level("ground", 0.0, 0.0), level("first", 1.0, 3.5)],
        vec![stairwell("stairs", 4.0)],
        vec![
            junction("a", "ground", 0.0, 0.0),
            stop("s0", "ground", 10.0, 0.0, "stairs"),
            stop("s1", "first", 10.0, 0.0, "stairs"),
        ],
        vec![
            corridor("a-s0", "a", "s0"),
            edge("s0-s1", EdgeKind::Stairs, "s0", "s1"),
        ],
    )
}

// --- Walks and turns -------------------------------------------------------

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

// --- Level changes ---------------------------------------------------------

/// Checks that stairs passing a landing are one level change, to the level
/// of the last stop; the labelled landing is not listed as a landmark.
#[test]
fn directions_gives_one_change_level_for_a_run_of_levels() {
    let snapshot = snapshot(
        vec![
            level("ground", 0.0, 0.0),
            level("first", 1.0, 3.5),
            level("second", 2.0, 7.0),
        ],
        vec![stairwell("stairs", 4.0)],
        vec![
            junction("a", "ground", 0.0, 0.0),
            stop("s0", "ground", 10.0, 0.0, "stairs"),
            labelled(stop("s1", "first", 10.0, 0.0, "stairs"), "Landing"),
            stop("s2", "second", 10.0, 0.0, "stairs"),
            junction("b", "second", 20.0, 0.0),
        ],
        vec![
            corridor("a-s0", "a", "s0"),
            edge("s0-s1", EdgeKind::Stairs, "s0", "s1"),
            edge("s1-s2", EdgeKind::Stairs, "s1", "s2"),
            corridor("s2-b", "s2", "b"),
        ],
    );

    let steps = directions_through(&snapshot, &["a", "s0", "s1", "s2", "b"]).unwrap();

    assert_steps(
        &steps,
        &[
            walk(10.0, Vec::new()),
            change_level(ConnectorKind::Stairs, "second", 2.0, "second"),
            walk(10.0, Vec::new()),
            arrive(Vec::new()),
        ],
    );
}

/// Checks that a run of level changes is split by edge kind: stairs from
/// `ground` to `first` directly followed by an elevator to `second`, with no
/// walk in between, give two level changes, each to the level at the end of
/// its part.
///
/// Publish would reject an elevator edge from a stairs stop, but
/// `Snapshot::validate` accepts it, and the rule reads only the edge kinds.
#[test]
fn directions_splits_level_change_run_by_edge_kind() {
    let snapshot = snapshot(
        vec![
            level("ground", 0.0, 0.0),
            level("first", 1.0, 3.5),
            level("second", 2.0, 7.0),
        ],
        vec![stairwell("stairs", 4.0), elevator("lift", 2.0, 20.0)],
        vec![
            junction("a", "ground", 0.0, 0.0),
            stop("s0", "ground", 10.0, 0.0, "stairs"),
            stop("s1", "first", 10.0, 0.0, "stairs"),
            stop("e2", "second", 10.0, 0.0, "lift"),
            junction("b", "second", 10.0, 6.0),
        ],
        vec![
            corridor("a-s0", "a", "s0"),
            edge("s0-s1", EdgeKind::Stairs, "s0", "s1"),
            edge("s1-e2", EdgeKind::Elevator, "s1", "e2"),
            corridor("e2-b", "e2", "b"),
        ],
    );

    let steps = directions_through(&snapshot, &["a", "s0", "s1", "e2", "b"]).unwrap();

    assert_steps(
        &steps,
        &[
            walk(10.0, Vec::new()),
            change_level(ConnectorKind::Stairs, "first", 1.0, "first"),
            change_level(ConnectorKind::Elevator, "second", 2.0, "second"),
            walk(6.0, Vec::new()),
            arrive(Vec::new()),
        ],
    );
}

/// Checks that headings do not carry across a level change: walking east
/// into the elevator and north out of it gives no turn.
#[test]
fn directions_gives_no_turn_directly_after_level_change() {
    let snapshot = snapshot(
        vec![level("ground", 0.0, 0.0), level("first", 1.0, 3.5)],
        vec![elevator("lift", 2.0, 20.0)],
        vec![
            junction("a", "ground", 0.0, 0.0),
            stop("e0", "ground", 10.0, 0.0, "lift"),
            stop("e1", "first", 10.0, 0.0, "lift"),
            junction("b", "first", 10.0, 8.0),
        ],
        vec![
            corridor("a-e0", "a", "e0"),
            edge("e0-e1", EdgeKind::Elevator, "e0", "e1"),
            corridor("e1-b", "e1", "b"),
        ],
    );

    let steps = directions_through(&snapshot, &["a", "e0", "e1", "b"]).unwrap();

    assert_steps(
        &steps,
        &[
            walk(10.0, Vec::new()),
            change_level(ConnectorKind::Elevator, "first", 1.0, "first"),
            walk(8.0, Vec::new()),
            arrive(Vec::new()),
        ],
    );
}

/// Checks that a level-changing edge belongs to the level change: its
/// planar length (5 m from s0 (10, 0) to s1 (14, 3)) is in no walk, and no
/// turn is computed onto or off it, although the heading goes east, then
/// north-east, then north.
#[test]
fn directions_leaves_level_changing_edge_out_of_walks_and_turns() {
    let snapshot = snapshot(
        vec![level("ground", 0.0, 0.0), level("first", 1.0, 3.5)],
        vec![stairwell("stairs", 4.0)],
        vec![
            junction("a", "ground", 0.0, 0.0),
            stop("s0", "ground", 10.0, 0.0, "stairs"),
            stop("s1", "first", 14.0, 3.0, "stairs"),
            junction("b", "first", 14.0, 8.0),
        ],
        vec![
            corridor("a-s0", "a", "s0"),
            edge("s0-s1", EdgeKind::Stairs, "s0", "s1"),
            corridor("s1-b", "s1", "b"),
        ],
    );

    let steps = directions_through(&snapshot, &["a", "s0", "s1", "b"]).unwrap();

    assert_steps(
        &steps,
        &[
            walk(10.0, Vec::new()),
            change_level(ConnectorKind::Stairs, "first", 1.0, "first"),
            walk(5.0, Vec::new()),
            arrive(Vec::new()),
        ],
    );
}

/// Checks that a ramp with both ends on one level is walking, even between
/// two stops of a ramp connector.
#[test]
fn directions_treats_ramp_on_one_level_as_walking() {
    let ramp = VerticalConnector {
        key: Key::new("ramp"),
        kind: ConnectorKind::Ramp,
        name: "Ramp".to_owned(),
        time_per_m_s: None,
        wait_time_s: None,
    };
    let snapshot = snapshot(
        vec![level("floor", 0.0, 0.0)],
        vec![ramp],
        vec![
            junction("a", "floor", 0.0, 0.0),
            stop("r0", "floor", 5.0, 0.0, "ramp"),
            stop("r1", "floor", 12.0, 0.0, "ramp"),
        ],
        vec![
            corridor("a-r0", "a", "r0"),
            Edge {
                slope_pct: 4.0,
                ..edge("r0-r1", EdgeKind::Ramp, "r0", "r1")
            },
        ],
    );

    let steps = directions_through(&snapshot, &["a", "r0", "r1"]).unwrap();

    assert_steps(&steps, &[walk(12.0, Vec::new()), arrive(Vec::new())]);
}

/// Builds three levels where stairwell `stairs` goes from `ground` to
/// `first` and connector `upper` from `first` to `second`, with a corridor
/// on `first` between their stops: a (0, 0) and s0 (10, 0) on `ground`,
/// s1 (10, 0) and t1 (`t_x`, 0) on `first`, t2 (`t_x`, 0) and b (`t_x`, 6)
/// on `second`.
///
/// # Arguments
///
/// * `t_x` - The x of the `upper` stops t1 and t2; at 10 the corridor
///   s1-t1 has no planar length.
/// * `upper` - The connector with key `upper` between t1 and t2.
/// * `upper_edge` - The kind of the edge t1-t2.
///
/// # Returns
///
/// The snapshot, validated.
fn two_connectors_snapshot(t_x: f64, upper: VerticalConnector, upper_edge: EdgeKind) -> Snapshot {
    snapshot(
        vec![
            level("ground", 0.0, 0.0),
            level("first", 1.0, 3.5),
            level("second", 2.0, 7.0),
        ],
        vec![stairwell("stairs", 4.0), upper],
        vec![
            junction("a", "ground", 0.0, 0.0),
            stop("s0", "ground", 10.0, 0.0, "stairs"),
            stop("s1", "first", 10.0, 0.0, "stairs"),
            stop("t1", "first", t_x, 0.0, "upper"),
            stop("t2", "second", t_x, 0.0, "upper"),
            junction("b", "second", t_x, 6.0),
        ],
        vec![
            corridor("a-s0", "a", "s0"),
            edge("s0-s1", EdgeKind::Stairs, "s0", "s1"),
            corridor("s1-t1", "s1", "t1"),
            edge("t1-t2", upper_edge, "t1", "t2"),
            corridor("t2-b", "t2", "b"),
        ],
    )
}

/// Checks that a walk of 0 m directly between two level changes of the
/// same kind is left out and the two merge: stairs to `first`, a corridor
/// of no planar length to the stop of another stairwell, and stairs to
/// `second` are one level change by stairs to `second`.
#[test]
fn directions_merges_same_kind_level_changes_around_zero_length_walk() {
    let snapshot = two_connectors_snapshot(10.0, stairwell("upper", 4.0), EdgeKind::Stairs);

    let steps = directions_through(&snapshot, &["a", "s0", "s1", "t1", "t2", "b"]).unwrap();

    assert_steps(
        &steps,
        &[
            walk(10.0, Vec::new()),
            change_level(ConnectorKind::Stairs, "second", 2.0, "second"),
            walk(6.0, Vec::new()),
            arrive(Vec::new()),
        ],
    );
}

/// Checks that a walk of 0 m directly between two level changes of
/// different kinds is left out, but the changes stay apart: stairs to
/// `first`, a corridor of no planar length, and an elevator to `second` are
/// two adjacent level changes, each to the level at the end of its part.
#[test]
fn directions_drops_zero_length_walk_between_different_kind_level_changes() {
    let snapshot = two_connectors_snapshot(10.0, elevator("upper", 2.0, 20.0), EdgeKind::Elevator);

    let steps = directions_through(&snapshot, &["a", "s0", "s1", "t1", "t2", "b"]).unwrap();

    assert_steps(
        &steps,
        &[
            walk(10.0, Vec::new()),
            change_level(ConnectorKind::Stairs, "first", 1.0, "first"),
            change_level(ConnectorKind::Elevator, "second", 2.0, "second"),
            walk(6.0, Vec::new()),
            arrive(Vec::new()),
        ],
    );
}

/// Checks that a walk of more than 0 m between two level changes of the
/// same kind is kept and the changes do not merge: the 1 m corridor from
/// s1 (10, 0) to t1 (11, 0) on `first` stays a walk between two stairs
/// steps.
#[test]
fn directions_keeps_walk_between_same_kind_level_changes() {
    let snapshot = two_connectors_snapshot(11.0, stairwell("upper", 4.0), EdgeKind::Stairs);

    let steps = directions_through(&snapshot, &["a", "s0", "s1", "t1", "t2", "b"]).unwrap();

    assert_steps(
        &steps,
        &[
            walk(10.0, Vec::new()),
            change_level(ConnectorKind::Stairs, "first", 1.0, "first"),
            walk(1.0, Vec::new()),
            change_level(ConnectorKind::Stairs, "second", 2.0, "second"),
            walk(6.0, Vec::new()),
            arrive(Vec::new()),
        ],
    );
}

/// Checks that a walk of 0 m at the start is left out: from `start` on the
/// spot of stairs stop s0 (10, 0), the first step is the level change, then
/// the 6 m walk on `first` to b (10, 6).
#[test]
fn directions_drops_zero_length_walk_before_first_level_change() {
    let mut snapshot = stairs_snapshot();
    snapshot.nodes.push(junction("start", "ground", 10.0, 0.0));
    snapshot.nodes.push(junction("b", "first", 10.0, 6.0));
    snapshot.edges.push(corridor("start-s0", "start", "s0"));
    snapshot.edges.push(corridor("s1-b", "s1", "b"));
    snapshot.validate().unwrap();

    let steps = directions_through(&snapshot, &["start", "s0", "s1", "b"]).unwrap();

    assert_steps(
        &steps,
        &[
            change_level(ConnectorKind::Stairs, "first", 1.0, "first"),
            walk(6.0, Vec::new()),
            arrive(Vec::new()),
        ],
    );
}

/// Checks that a walk of 0 m before the arrival is left out: after the
/// stairs to `first`, the goal b lies on the spot of stop s1 (10, 0), so
/// the level change is directly followed by the arrival.
#[test]
fn directions_drops_zero_length_walk_after_last_level_change() {
    let mut snapshot = stairs_snapshot();
    snapshot.nodes.push(junction("b", "first", 10.0, 0.0));
    snapshot.edges.push(corridor("s1-b", "s1", "b"));
    snapshot.validate().unwrap();

    let steps = directions_through(&snapshot, &["a", "s0", "s1", "b"]).unwrap();

    assert_steps(
        &steps,
        &[
            walk(10.0, Vec::new()),
            change_level(ConnectorKind::Stairs, "first", 1.0, "first"),
            arrive(Vec::new()),
        ],
    );
}

// --- Landmarks -------------------------------------------------------------

/// Checks that nodes with a label or a QR code inside a walk are its
/// `passes`, in walking order.
#[test]
fn directions_lists_passed_landmarks_in_walking_order() {
    let mut snapshot = flat_snapshot(
        vec![
            junction("a", "floor", 0.0, 0.0),
            labelled(junction("b", "floor", 5.0, 0.0), "Help desk"),
            junction("c", "floor", 10.0, 0.0),
            junction("d", "floor", 15.0, 0.0),
        ],
        corridors_along(&["a", "b", "c", "d"]),
    );
    snapshot.qr_codes.push(qr_code("qr-c", "c"));
    snapshot.validate().unwrap();

    let steps = directions_through(&snapshot, &["a", "b", "c", "d"]).unwrap();

    assert_steps(
        &steps,
        &[
            walk(
                15.0,
                vec![
                    landmark("b", Some("Help desk"), &[]),
                    landmark("c", None, &["qr-c"]),
                ],
            ),
            arrive(Vec::new()),
        ],
    );
}

/// Checks that a QR code retired before the route is walked does not make
/// its node a landmark.
///
/// A valid snapshot never has a retired code that points to a node; the
/// rule must hold anyway, so the code is added after validation.
#[test]
fn directions_ignores_retired_qr_code() {
    let mut snapshot = flat_snapshot(
        vec![
            junction("a", "floor", 0.0, 0.0),
            junction("b", "floor", 5.0, 0.0),
            junction("c", "floor", 10.0, 0.0),
        ],
        corridors_along(&["a", "b", "c"]),
    );
    snapshot.qr_codes.push(QrCode {
        retired_at: Some(timestamp("2026-10-01T08:00:00Z")),
        ..qr_code("qr-old", "b")
    });

    let steps = directions_through(&snapshot, &["a", "b", "c"]).unwrap();

    assert_steps(&steps, &[walk(10.0, Vec::new()), arrive(Vec::new())]);
}

/// Checks that the node of a turn with a QR code is the turn's landmark.
#[test]
fn directions_names_landmark_at_turn() {
    let mut snapshot = flat_snapshot(
        vec![
            junction("a", "floor", 0.0, 0.0),
            junction("b", "floor", 10.0, 0.0),
            junction("c", "floor", 10.0, 5.0),
        ],
        corridors_along(&["a", "b", "c"]),
    );
    snapshot.qr_codes.push(qr_code("qr-b", "b"));
    snapshot.validate().unwrap();

    let steps = directions_through(&snapshot, &["a", "b", "c"]).unwrap();

    assert_steps(
        &steps,
        &[
            walk(10.0, Vec::new()),
            turn(
                TurnDirection::Left,
                90.0,
                Some(landmark("b", None, &["qr-b"])),
            ),
            walk(5.0, Vec::new()),
            arrive(Vec::new()),
        ],
    );
}

/// Checks that the start and the goal are not listed as landmarks, even
/// with a label and a QR code.
#[test]
fn directions_does_not_list_start_and_goal_as_landmarks() {
    let mut snapshot = flat_snapshot(
        vec![
            labelled(junction("a", "floor", 0.0, 0.0), "Entrance"),
            junction("b", "floor", 5.0, 0.0),
            labelled(junction("c", "floor", 10.0, 0.0), "Desk"),
        ],
        corridors_along(&["a", "b", "c"]),
    );
    snapshot.qr_codes.push(qr_code("qr-a", "a"));
    snapshot.qr_codes.push(qr_code("qr-c", "c"));
    snapshot.validate().unwrap();

    let steps = directions_through(&snapshot, &["a", "b", "c"]).unwrap();

    assert_steps(&steps, &[walk(10.0, Vec::new()), arrive(Vec::new())]);
}

// --- Arrival ---------------------------------------------------------------

/// Checks that the arrival names the rack at the goal with the access
/// point's label as its side.
#[test]
fn directions_lists_rack_with_side_on_arrival() {
    let mut snapshot = flat_snapshot(
        vec![
            junction("a", "floor", 0.0, 0.0),
            junction("b", "floor", 5.0, 0.0),
        ],
        corridors_along(&["a", "b"]),
    );
    snapshot.racks.push(table("t01", "T01", None, None));
    snapshot
        .rack_accesses
        .push(access("t01", "b", Some("north")));
    snapshot.validate().unwrap();

    let steps = directions_through(&snapshot, &["a", "b"]).unwrap();

    assert_steps(
        &steps,
        &[
            walk(5.0, Vec::new()),
            arrive(vec![arrival_rack("t01", "T01", Some("north"))]),
        ],
    );
}

/// Checks that the arrival lists every rack reached from the goal, in
/// snapshot order (here not the order of the codes).
#[test]
fn directions_lists_every_rack_of_goal_in_snapshot_order() {
    let mut snapshot = flat_snapshot(
        vec![
            junction("a", "floor", 0.0, 0.0),
            junction("b", "floor", 5.0, 0.0),
        ],
        corridors_along(&["a", "b"]),
    );
    snapshot.racks.push(table("k02", "K02", None, None));
    snapshot.racks.push(table("k01", "K01", None, None));
    snapshot.rack_accesses.push(access("k02", "b", None));
    snapshot.rack_accesses.push(access("k01", "b", None));
    snapshot.validate().unwrap();

    let steps = directions_through(&snapshot, &["a", "b"]).unwrap();

    assert_steps(
        &steps,
        &[
            walk(5.0, Vec::new()),
            arrive(vec![
                arrival_rack("k02", "K02", None),
                arrival_rack("k01", "K01", None),
            ]),
        ],
    );
}

/// Checks that temporary racks outside their window at [`at`] (10:00) are
/// left out of the arrival: windows are half-open, so a rack that ends at
/// 10:00 is gone and one that starts at 10:00 is there.
#[test]
fn directions_leaves_out_temporary_rack_outside_its_window() {
    let mut snapshot = flat_snapshot(
        vec![
            junction("a", "floor", 0.0, 0.0),
            junction("b", "floor", 5.0, 0.0),
        ],
        corridors_along(&["a", "b"]),
    );
    snapshot.racks.push(table(
        "ended",
        "E01",
        Some("2026-12-01T10:00:00Z"),
        Some("2026-12-07T10:00:00Z"),
    ));
    snapshot.racks.push(table(
        "started",
        "S01",
        Some("2026-12-07T10:00:00Z"),
        Some("2026-12-14T10:00:00Z"),
    ));
    snapshot
        .racks
        .push(table("later", "L01", Some("2026-12-08T10:00:00Z"), None));
    snapshot.rack_accesses.push(access("ended", "b", None));
    snapshot.rack_accesses.push(access("started", "b", None));
    snapshot.rack_accesses.push(access("later", "b", None));
    snapshot.validate().unwrap();

    let steps = directions_through(&snapshot, &["a", "b"]).unwrap();

    assert_steps(
        &steps,
        &[
            walk(5.0, Vec::new()),
            arrive(vec![arrival_rack("started", "S01", None)]),
        ],
    );
}

/// Checks that a route of one node gives only the arrival, with the racks
/// of that node.
#[test]
fn directions_gives_only_arrive_for_one_node_route() {
    let mut snapshot = flat_snapshot(vec![junction("a", "floor", 0.0, 0.0)], Vec::new());
    snapshot.racks.push(table("t01", "T01", None, None));
    snapshot
        .rack_accesses
        .push(access("t01", "a", Some("south")));
    snapshot.validate().unwrap();

    let steps = directions_through(&snapshot, &["a"]).unwrap();

    assert_steps(
        &steps,
        &[arrive(vec![arrival_rack("t01", "T01", Some("south"))])],
    );
}

/// Checks that a route whose only walking is 0 m gives only the arrival:
/// a and b lie on one spot of one level.
#[test]
fn directions_gives_only_arrive_for_zero_length_route() {
    let snapshot = flat_snapshot(
        vec![
            junction("a", "floor", 0.0, 0.0),
            junction("b", "floor", 0.0, 0.0),
        ],
        corridors_along(&["a", "b"]),
    );

    let steps = directions_through(&snapshot, &["a", "b"]).unwrap();

    assert_steps(&steps, &[arrive(Vec::new())]);
}

/// Checks that the landmarks a 0 m walk would pass are dropped with it:
/// the labelled node m lies on the spot of a and b, so the route gives only
/// the arrival.
#[test]
fn directions_drops_landmarks_of_zero_length_walk() {
    let snapshot = flat_snapshot(
        vec![
            junction("a", "floor", 0.0, 0.0),
            labelled(junction("m", "floor", 0.0, 0.0), "Pillar"),
            junction("b", "floor", 0.0, 0.0),
        ],
        corridors_along(&["a", "m", "b"]),
    );

    let steps = directions_through(&snapshot, &["a", "m", "b"]).unwrap();

    assert_steps(&steps, &[arrive(Vec::new())]);
}

// --- Errors ----------------------------------------------------------------

/// Checks that route nodes missing from the snapshot give
/// `DirectionsError::UnknownNode` with the first of them in walking order,
/// not a panic.
///
/// The edges to the missing nodes are added after validation, so only the
/// nodes are missing.
#[test]
fn directions_rejects_first_unknown_route_node() {
    let mut snapshot = flat_snapshot(vec![junction("a", "floor", 0.0, 0.0)], Vec::new());
    snapshot
        .edges
        .extend(corridors_along(&["a", "ghost-1", "ghost-2"]));

    let result = directions_through(&snapshot, &["a", "ghost-1", "ghost-2"]);

    assert_eq!(
        result,
        Err(DirectionsError::UnknownNode {
            node: Key::new("ghost-1"),
        })
    );
}

/// Checks that a level change to a level missing from the snapshot gives
/// `DirectionsError::UnknownLevel` with the first node on that level: the
/// stop `s1`, not `b` after it.
#[test]
fn directions_rejects_first_node_on_unknown_level() {
    let mut snapshot = stairs_snapshot();
    snapshot.nodes.push(junction("b", "first", 10.0, 4.0));
    snapshot.edges.push(corridor("s1-b", "s1", "b"));
    snapshot.validate().unwrap();
    snapshot
        .levels
        .retain(|level| level.key.as_str() != "first");

    let result = directions_through(&snapshot, &["a", "s0", "s1", "b"]);

    assert_eq!(
        result,
        Err(DirectionsError::UnknownLevel {
            node: Key::new("s1"),
            level: Key::new("first"),
        })
    );
}

/// Checks that the start's level is looked up too: with level `ground`
/// missing, the start `a` is the first node that fails.
#[test]
fn directions_rejects_start_on_unknown_level() {
    let mut snapshot = stairs_snapshot();
    snapshot
        .levels
        .retain(|level| level.key.as_str() != "ground");

    let result = directions_through(&snapshot, &["a", "s0", "s1"]);

    assert_eq!(
        result,
        Err(DirectionsError::UnknownLevel {
            node: Key::new("a"),
            level: Key::new("ground"),
        })
    );
}

/// Checks that a level-changing route edge missing from the snapshot gives
/// `DirectionsError::UnknownEdge`, not a panic.
#[test]
fn directions_rejects_unknown_route_edge() {
    let mut snapshot = stairs_snapshot();
    snapshot.edges.retain(|edge| edge.key.as_str() != "s0-s1");

    let result = directions_through(&snapshot, &["a", "s0", "s1"]);

    assert_eq!(
        result,
        Err(DirectionsError::UnknownEdge {
            edge: Key::new("s0-s1"),
        })
    );
}

/// Checks that a corridor between two levels gives
/// `DirectionsError::NotVerticalEdge`: it says nothing about how to change
/// level. `Snapshot::validate` accepts it; only publish rejects it.
#[test]
fn directions_rejects_level_change_over_corridor() {
    let snapshot = snapshot(
        vec![level("ground", 0.0, 0.0), level("first", 1.0, 3.5)],
        Vec::new(),
        vec![
            junction("a", "ground", 0.0, 0.0),
            junction("j0", "ground", 10.0, 0.0),
            junction("j1", "first", 10.0, 0.0),
        ],
        corridors_along(&["a", "j0", "j1"]),
    );

    let result = directions_through(&snapshot, &["a", "j0", "j1"]);

    assert_eq!(
        result,
        Err(DirectionsError::NotVerticalEdge {
            edge: Key::new("j0-j1"),
        })
    );
}

// --- The test building -----------------------------------------------------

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
