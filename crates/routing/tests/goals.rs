//! Checks `goals_for_item`: from an item, through its active placements and
//! racks, to the `rack_access` nodes the router searches towards.
//!
//! See `docs/routing.md` ("Start and destination", "Closures and temporary
//! obstacles", "Testing": a temporary placement overrides the permanent one
//! while it is active), `docs/data-model.md` ("Time", "Racks, head racks and
//! tables": temporary displays) and ADR 0009, points 1 and 5. The cases use
//! the test building in `fixtures/`, changed in memory where needed. In the
//! test building, "The Snow Queen" (`snow-queen`) stands permanently on rack
//! `f3-k03` (access node `f3-k-far`) and temporarily, from 1 December 2026
//! 08:00 up to 6 January 2027 18:00, on table `f2-t01` (access nodes
//! `f2-table-south` and `f2-table-north`).

#![allow(clippy::unwrap_used)]

mod common;

use common::{at, sorted_nodes, test_building, timestamp};
use core_types::{Key, Placement, Rack, Snapshot, Timestamp};
use routing::goals_for_item;

/// Start of the display of `snow-queen` on table `f2-t01`, in UTC.
const DISPLAY_FROM: &str = "2026-12-01T08:00:00Z";

/// End of the display of `snow-queen` on table `f2-t01`, in UTC; not part of
/// the window.
const DISPLAY_TO: &str = "2027-01-06T18:00:00Z";

/// The access nodes of table `f2-t01`, sorted.
const TABLE_NODES: [&str; 2] = ["f2-table-north", "f2-table-south"];

/// Returns the goals of an item as sorted text.
///
/// # Arguments
///
/// * `snapshot` - The building.
/// * `item` - The key of the item, as text.
/// * `at` - The moment the route is walked.
///
/// # Returns
///
/// The texts of the goal node keys, sorted, duplicates kept.
fn goals(snapshot: &Snapshot, item: &str, at: Timestamp) -> Vec<String> {
    let goals = goals_for_item(snapshot, Key::new(item), at);
    sorted_nodes(&goals)
        .into_iter()
        .map(str::to_owned)
        .collect()
}

/// Returns a rack of a snapshot to change it.
///
/// # Arguments
///
/// * `snapshot` - The building.
/// * `key` - The key of the rack, as text.
///
/// # Returns
///
/// The rack.
///
/// # Panics
///
/// Panics if the snapshot has no rack with that key.
fn rack_mut<'a>(snapshot: &'a mut Snapshot, key: &str) -> &'a mut Rack {
    snapshot
        .racks
        .iter_mut()
        .find(|rack| rack.key.as_str() == key)
        .unwrap()
}

/// Returns the placement of an item on a rack, to change it.
///
/// # Arguments
///
/// * `snapshot` - The building.
/// * `item` - The key of the item, as text.
/// * `rack` - The key of the rack, as text.
///
/// # Returns
///
/// The placement.
///
/// # Panics
///
/// Panics if the snapshot has no such placement.
fn placement_mut<'a>(snapshot: &'a mut Snapshot, item: &str, rack: &str) -> &'a mut Placement {
    snapshot
        .placements
        .iter_mut()
        .find(|placement| placement.item.as_str() == item && placement.rack.as_str() == rack)
        .unwrap()
}

/// Builds a placement of one copy.
///
/// # Arguments
///
/// * `item` - The key of the item, as text.
/// * `rack` - The key of the rack, as text.
/// * `valid_from` - Its start, if any.
/// * `valid_to` - Its end, if any.
///
/// # Returns
///
/// The placement.
fn placement(
    item: &str,
    rack: &str,
    valid_from: Option<Timestamp>,
    valid_to: Option<Timestamp>,
) -> Placement {
    Placement {
        item: Key::new(item),
        rack: Key::new(rack),
        copies: 1,
        valid_from,
        valid_to,
    }
}

/// Checks that a permanent placement gives the access node of its rack:
/// `dune` on `f3-k01`.
#[test]
fn goals_for_item_gives_access_node_of_permanent_rack() {
    let snapshot = test_building();

    let goals = goals(&snapshot, "dune", at());

    assert_eq!(goals, ["f3-k-near"]);
}

/// Checks that copies in several racks join one goal set: `hobbit` on
/// `f3-l03` and `f4-m01`.
#[test]
fn goals_for_item_joins_copies_in_several_racks() {
    let snapshot = test_building();

    let goals = goals(&snapshot, "hobbit", at());

    assert_eq!(goals, ["f3-l-far", "f4-m-near"]);
}

/// Checks that an access node shared by two racks that both hold the item
/// appears once: `dune` also on `f3-k04`, which shares `f3-k-near` with
/// `f3-k01`.
#[test]
fn goals_for_item_lists_shared_access_node_once() {
    let mut snapshot = test_building();
    snapshot
        .placements
        .push(placement("dune", "f3-k04", None, None));
    snapshot.validate().unwrap();

    let goals = goals(&snapshot, "dune", at());

    assert_eq!(goals, ["f3-k-near"]);
}

/// Checks that an active temporary placement replaces the permanent one:
/// during the display, `snow-queen` is found at both sides of the table.
#[test]
fn goals_for_item_replaces_permanent_placement_by_active_temporary_one() {
    let snapshot = test_building();

    let goals = goals(&snapshot, "snow-queen", at());

    assert_eq!(goals, TABLE_NODES);
}

/// Checks that a temporary placement is already active at its `valid_from`.
#[test]
fn goals_for_item_uses_temporary_placement_at_valid_from() {
    let snapshot = test_building();

    let goals = goals(&snapshot, "snow-queen", timestamp(DISPLAY_FROM));

    assert_eq!(goals, TABLE_NODES);
}

/// Checks that the permanent placement applies before a temporary
/// placement's `valid_from`.
#[test]
fn goals_for_item_uses_permanent_placement_before_valid_from() {
    let snapshot = test_building();

    let goals = goals(&snapshot, "snow-queen", timestamp("2026-12-01T07:59:59Z"));

    assert_eq!(goals, ["f3-k-far"]);
}

/// Checks that from a temporary placement's `valid_to` on, the permanent
/// placement applies again: `snow-queen` is back on `f3-k03`.
#[test]
fn goals_for_item_returns_to_permanent_placement_at_valid_to() {
    let snapshot = test_building();

    let goals = goals(&snapshot, "snow-queen", timestamp(DISPLAY_TO));

    assert_eq!(goals, ["f3-k-far"]);
}

/// Checks that every active temporary placement on an active rack joins the
/// goal set, together replacing the permanent one: `snow-queen` also on
/// display `f2-d01` for the same window.
#[test]
fn goals_for_item_joins_several_active_temporary_placements() {
    let mut snapshot = test_building();
    snapshot.placements.push(placement(
        "snow-queen",
        "f2-d01",
        Some(timestamp(DISPLAY_FROM)),
        Some(timestamp(DISPLAY_TO)),
    ));
    snapshot.validate().unwrap();

    let goals = goals(&snapshot, "snow-queen", at());

    assert_eq!(goals, ["f2-display", "f2-table-north", "f2-table-south"]);
}

/// Checks that a temporary placement on a rack outside its own window does
/// not count: with table `f2-t01` gone on 5 December, the permanent
/// placement applies.
#[test]
fn goals_for_item_ignores_temporary_placement_on_inactive_rack() {
    let mut snapshot = test_building();
    let table = rack_mut(&mut snapshot, "f2-t01");
    table.valid_from = Some(timestamp(DISPLAY_FROM));
    table.valid_to = Some(timestamp("2026-12-05T00:00:00Z"));
    snapshot.validate().unwrap();

    let goals = goals(&snapshot, "snow-queen", at());

    assert_eq!(goals, ["f3-k-far"]);
}

/// Checks that a temporary placement on an inactive rack does not count
/// next to one on an active rack: only the active table is a goal, and the
/// permanent placement stays replaced.
#[test]
fn goals_for_item_keeps_only_temporary_placements_on_active_racks() {
    let mut snapshot = test_building();
    let display = rack_mut(&mut snapshot, "f2-d01");
    display.valid_to = Some(timestamp("2026-12-05T00:00:00Z"));
    snapshot.placements.push(placement(
        "snow-queen",
        "f2-d01",
        Some(timestamp(DISPLAY_FROM)),
        Some(timestamp(DISPLAY_TO)),
    ));
    snapshot.validate().unwrap();

    let goals = goals(&snapshot, "snow-queen", at());

    assert_eq!(goals, TABLE_NODES);
}

/// Checks that a temporary placement on a temporary table counts while both
/// windows are active.
#[test]
fn goals_for_item_uses_temporary_placement_on_active_temporary_rack() {
    let mut snapshot = test_building();
    let table = rack_mut(&mut snapshot, "f2-t01");
    table.valid_from = Some(timestamp(DISPLAY_FROM));
    table.valid_to = Some(timestamp(DISPLAY_TO));
    snapshot.validate().unwrap();

    let goals = goals(&snapshot, "snow-queen", at());

    assert_eq!(goals, TABLE_NODES);
}

/// Checks that a rack outside its own window is never a goal, even for a
/// permanent placement: `hobbit`'s rack `f4-m01` only stands from 2027 on.
#[test]
fn goals_for_item_skips_rack_before_its_window() {
    let mut snapshot = test_building();
    rack_mut(&mut snapshot, "f4-m01").valid_from = Some(timestamp("2027-01-01T00:00:00Z"));
    snapshot.validate().unwrap();

    let goals = goals(&snapshot, "hobbit", at());

    assert_eq!(goals, ["f3-l-far"]);
}

/// Checks that a rack with only a `valid_to` in the past is not a goal:
/// `hobbit`'s rack `f4-m01` was removed on 1 December.
#[test]
fn goals_for_item_skips_rack_after_its_valid_to() {
    let mut snapshot = test_building();
    rack_mut(&mut snapshot, "f4-m01").valid_to = Some(timestamp("2026-12-01T00:00:00Z"));
    snapshot.validate().unwrap();

    let goals = goals(&snapshot, "hobbit", at());

    assert_eq!(goals, ["f3-l-far"]);
}

/// Checks that an item whose only rack is outside its window gives no
/// goals: `little-prince` on display `f2-d01`, which only stands from 2027
/// on.
#[test]
fn goals_for_item_gives_nothing_when_only_rack_is_inactive() {
    let mut snapshot = test_building();
    rack_mut(&mut snapshot, "f2-d01").valid_from = Some(timestamp("2027-01-01T00:00:00Z"));
    snapshot.validate().unwrap();

    let goals = goals(&snapshot, "little-prince", at());

    assert!(goals.is_empty(), "expected no goals, got {goals:?}");
}

/// Checks that a placement with only `valid_from` is temporary and open
/// towards the future: it still replaces the permanent one in 2030.
#[test]
fn goals_for_item_treats_placement_with_only_valid_from_as_temporary() {
    let mut snapshot = test_building();
    placement_mut(&mut snapshot, "snow-queen", "f2-t01").valid_to = None;
    snapshot.validate().unwrap();

    let goals = goals(&snapshot, "snow-queen", timestamp("2030-01-01T00:00:00Z"));

    assert_eq!(goals, TABLE_NODES);
}

/// Checks that a placement with only `valid_from` is not active before it.
#[test]
fn goals_for_item_ignores_placement_with_only_valid_from_before_it() {
    let mut snapshot = test_building();
    placement_mut(&mut snapshot, "snow-queen", "f2-t01").valid_to = None;
    snapshot.validate().unwrap();

    let goals = goals(&snapshot, "snow-queen", timestamp("2026-11-30T00:00:00Z"));

    assert_eq!(goals, ["f3-k-far"]);
}

/// Checks that a placement with only `valid_to` is temporary and open
/// towards the past: it replaces the permanent one in 2020.
#[test]
fn goals_for_item_treats_placement_with_only_valid_to_as_temporary() {
    let mut snapshot = test_building();
    placement_mut(&mut snapshot, "snow-queen", "f2-t01").valid_from = None;
    snapshot.validate().unwrap();

    let goals = goals(&snapshot, "snow-queen", timestamp("2020-01-01T00:00:00Z"));

    assert_eq!(goals, TABLE_NODES);
}

/// Checks that a placement with only `valid_to` is no longer active at it.
#[test]
fn goals_for_item_ignores_placement_with_only_valid_to_at_it() {
    let mut snapshot = test_building();
    placement_mut(&mut snapshot, "snow-queen", "f2-t01").valid_from = None;
    snapshot.validate().unwrap();

    let goals = goals(&snapshot, "snow-queen", timestamp(DISPLAY_TO));

    assert_eq!(goals, ["f3-k-far"]);
}

/// Checks that an item that is not in the snapshot gives no goals, not a
/// panic.
#[test]
fn goals_for_item_gives_nothing_for_unknown_item() {
    let snapshot = test_building();

    let goals = goals(&snapshot, "no-such-item", at());

    assert!(goals.is_empty(), "expected no goals, got {goals:?}");
}

/// Checks that an item without placements gives no goals.
#[test]
fn goals_for_item_gives_nothing_for_item_without_placements() {
    let mut snapshot = test_building();
    snapshot
        .placements
        .retain(|placement| placement.item.as_str() != "dune");
    snapshot.validate().unwrap();

    let goals = goals(&snapshot, "dune", at());

    assert!(goals.is_empty(), "expected no goals, got {goals:?}");
}

/// Checks that an item whose only placement is temporary gives no goals
/// once that placement has ended.
#[test]
fn goals_for_item_gives_nothing_after_only_temporary_placement() {
    let mut snapshot = test_building();
    snapshot.placements.retain(|placement| {
        !(placement.item.as_str() == "snow-queen" && placement.rack.as_str() == "f3-k03")
    });
    snapshot.validate().unwrap();

    let goals = goals(&snapshot, "snow-queen", timestamp(DISPLAY_TO));

    assert!(goals.is_empty(), "expected no goals, got {goals:?}");
}
