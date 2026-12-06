//! Checks the level changes of `directions`: a run of level-changing edges
//! of one kind is one `ChangeLevel`, and no walk of 0 m is given between or
//! around level changes.
//!
//! See `docs/routing.md` ("From node sequence to directions") and issue #13.
//! The tests build a small snapshot in code; x points east and y north.

#![allow(clippy::unwrap_used)]

mod common;

use common::directions::{
    arrive, assert_steps, change_level, directions_through, labelled, stairs_snapshot, walk,
};
use common::{corridor, edge, elevator, junction, level, snapshot, stairwell, stop};
use core_types::{ConnectorKind, Edge, EdgeKind, Key, Snapshot, VerticalConnector};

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
