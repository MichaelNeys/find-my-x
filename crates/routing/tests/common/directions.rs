//! Builders and checks shared by the `directions` tests.

use core_types::{
    ArrivalRack, ConnectorKind, DirectionStep, Edge, EdgeKind, Key, Landmark, Node, Ordinal,
    QrCode, Rack, RackAccess, RackKind, Snapshot, TurnDirection,
};
use routing::{DirectionsError, Route, directions};

use super::{at, corridor, edge, junction, level, node_keys, snapshot, stairwell, stop, timestamp};

/// Tolerance for comparing distances in metres and angles in degrees.
pub const TOLERANCE: f64 = 1e-9;

/// Builds the route through nodes, with an edge `"<from>-<to>"` per segment.
///
/// # Arguments
///
/// * `nodes` - The keys of the nodes, in walking order.
///
/// # Returns
///
/// The route, with cost 0 s; `directions` does not read the cost.
pub fn route_through(nodes: &[&str]) -> Route {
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
pub fn corridors_along(nodes: &[&str]) -> Vec<Edge> {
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
pub fn directions_through(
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
pub fn labelled(node: Node, label: &str) -> Node {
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
pub fn qr_code(code: &str, node: &str) -> QrCode {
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
pub fn table(key: &str, code: &str, valid_from: Option<&str>, valid_to: Option<&str>) -> Rack {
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
pub fn access(rack: &str, node: &str, label: Option<&str>) -> RackAccess {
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
pub fn walk(distance_m: f64, passes: Vec<Landmark>) -> DirectionStep {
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
pub fn turn(direction: TurnDirection, angle_deg: f64, at: Option<Landmark>) -> DirectionStep {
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
pub fn change_level(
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
pub fn arrive(racks: Vec<ArrivalRack>) -> DirectionStep {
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
pub fn landmark(node: &str, label: Option<&str>, qr_codes: &[&str]) -> Landmark {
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
pub fn arrival_rack(rack: &str, code: &str, side: Option<&str>) -> ArrivalRack {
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
pub fn assert_steps(actual: &[DirectionStep], expected: &[DirectionStep]) {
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

/// Builds two levels joined by a stairwell `stairs`: a (0, 0) and stop s0
/// (10, 0) on `ground`, stop s1 (10, 0) on `first`.
///
/// # Returns
///
/// The snapshot, validated.
pub fn stairs_snapshot() -> Snapshot {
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
