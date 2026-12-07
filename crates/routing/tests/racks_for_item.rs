//! Checks `racks_for_item`: the racks that hold an item at a moment, the
//! rule `goals_for_item` and the server's item search share.
//!
//! See `docs/routing.md` ("Start and destination") and ADR 0009, point 5.
//! The full rule (time windows, temporary placements) is covered through
//! `goals_for_item` in `goals.rs`; these cases check what this function
//! returns itself: the racks, each once, in snapshot order. In the test
//! building, "The Snow Queen" (`snow-queen`) stands permanently on rack
//! `f3-k03` and, at `at()`, temporarily on table `f2-t01`.

#![allow(clippy::unwrap_used)]

mod common;

use common::{at, test_building};
use core_types::{Key, Placement, Snapshot};
use routing::racks_for_item;

/// Returns the keys of the racks that hold an item, in the returned order.
///
/// # Arguments
///
/// * `snapshot` - The building.
/// * `item` - The key of the item, as text.
///
/// # Returns
///
/// The texts of the rack keys at `at()`.
fn rack_keys<'a>(snapshot: &'a Snapshot, item: &str) -> Vec<&'a str> {
    racks_for_item(snapshot, Key::new(item), at())
        .into_iter()
        .map(|rack| rack.key.as_str())
        .collect()
}

/// Checks that copies in several racks give every rack, in snapshot order:
/// `hobbit` on `f3-l03` and `f4-m01`.
#[test]
fn racks_for_item_gives_racks_in_snapshot_order() {
    let snapshot = test_building();
    let expected: Vec<&str> = snapshot
        .racks
        .iter()
        .map(|rack| rack.key.as_str())
        .filter(|key| ["f3-l03", "f4-m01"].contains(key))
        .collect();

    let racks = rack_keys(&snapshot, "hobbit");

    assert_eq!(racks, expected);
}

/// Checks that an active temporary placement replaces the permanent one:
/// `snow-queen` is only on table `f2-t01`.
#[test]
fn racks_for_item_replaces_permanent_rack_by_temporary_one() {
    let snapshot = test_building();

    let racks = rack_keys(&snapshot, "snow-queen");

    assert_eq!(racks, ["f2-t01"]);
}

/// Checks that two placements of an item on the same rack give the rack
/// once: a second permanent placement of `dune` on `f3-k01`.
#[test]
fn racks_for_item_lists_each_rack_once() {
    let mut snapshot = test_building();
    snapshot.placements.push(Placement {
        item: Key::new("dune"),
        rack: Key::new("f3-k01"),
        copies: 1,
        valid_from: None,
        valid_to: None,
    });

    let racks = rack_keys(&snapshot, "dune");

    assert_eq!(racks, ["f3-k01"]);
}

/// Checks that an item that is not in the snapshot gives no racks.
#[test]
fn racks_for_item_gives_nothing_for_unknown_item() {
    let snapshot = test_building();

    let racks = rack_keys(&snapshot, "no-such-item");

    assert!(racks.is_empty(), "expected no racks, got {racks:?}");
}
