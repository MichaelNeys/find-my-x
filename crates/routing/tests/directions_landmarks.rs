//! Checks the landmarks and the arrival of `directions`: the labelled nodes
//! and QR codes a walk passes, the landmark at a turn, and the racks listed
//! on arrival.
//!
//! See `docs/routing.md` ("From node sequence to directions") and issue #13.
//! The tests build a small snapshot in code; x points east and y north.

#![allow(clippy::unwrap_used)]

mod common;

use common::directions::{
    access, arrival_rack, arrive, assert_steps, corridors_along, directions_through, labelled,
    landmark, qr_code, table, turn, walk,
};
use common::{flat_snapshot, junction, timestamp};
use core_types::{QrCode, TurnDirection};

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
