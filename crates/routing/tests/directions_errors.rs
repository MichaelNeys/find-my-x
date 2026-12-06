//! Checks the errors of `directions`: a route that does not fit the snapshot
//! gives a `DirectionsError`, not a panic.
//!
//! See `docs/routing.md` ("From node sequence to directions") and issue #13.

#![allow(clippy::unwrap_used)]

mod common;

use common::directions::{corridors_along, directions_through, stairs_snapshot};
use common::{corridor, flat_snapshot, junction, level, snapshot};
use core_types::Key;
use routing::DirectionsError;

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
