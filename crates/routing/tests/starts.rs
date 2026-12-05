//! Checks `starts_for_rack`: a manual entry, the floor plus the code of the
//! rack the visitor stands at, gives that rack's access nodes as start
//! nodes.
//!
//! See `docs/routing.md` ("Start and destination": manual entry, "Closures
//! and temporary obstacles": half-open windows, "Crate interface":
//! `StartError`) and ADR 0009, points 1 and 7. The cases use the test
//! building in `fixtures/`, changed in memory where needed.

#![allow(clippy::unwrap_used)]

mod common;

use common::{at, sorted_nodes, test_building, timestamp};
use core_types::{Key, Rack, Snapshot, Timestamp};
use routing::{StartError, starts_for_rack};

/// Returns the start nodes of a manual entry as sorted text.
///
/// # Arguments
///
/// * `snapshot` - The building.
/// * `level` - The key of the level, as text.
/// * `code` - The rack code as typed.
/// * `at` - The moment of the entry.
///
/// # Returns
///
/// The texts of the start node keys, sorted, or the error.
fn starts(
    snapshot: &Snapshot,
    level: &str,
    code: &str,
    at: Timestamp,
) -> Result<Vec<String>, StartError> {
    let starts = starts_for_rack(snapshot, Key::new(level), code, at)?;
    Ok(sorted_nodes(&starts)
        .into_iter()
        .map(str::to_owned)
        .collect())
}

/// Returns the error a manual entry gives for an unknown rack.
///
/// # Arguments
///
/// * `level` - The key of the level, as text.
/// * `code` - The rack code as typed.
///
/// # Returns
///
/// [`StartError::UnknownRack`] with that level and code.
fn unknown_rack(level: &str, code: &str) -> StartError {
    StartError::UnknownRack {
        level: Key::new(level),
        code: code.to_owned(),
    }
}

/// Returns display case `D01` on floor 2 of a snapshot, to change it.
///
/// # Arguments
///
/// * `snapshot` - The building.
///
/// # Returns
///
/// The rack `f2-d01`.
///
/// # Panics
///
/// Panics if the snapshot has no rack `f2-d01`.
fn display_mut(snapshot: &mut Snapshot) -> &mut Rack {
    snapshot
        .racks
        .iter_mut()
        .find(|rack| rack.key.as_str() == "f2-d01")
        .unwrap()
}

/// Checks that an ordinary rack gives its one access node: "Floor 3, K01".
#[test]
fn starts_for_rack_gives_access_node_of_rack() {
    let snapshot = test_building();

    let starts = starts(&snapshot, "floor-3", "K01", at());

    assert_eq!(starts, Ok(vec!["f3-k-near".to_owned()]));
}

/// Checks that a table gives the access node of each free side: "Floor 2,
/// T01".
#[test]
fn starts_for_rack_gives_every_access_node_of_table() {
    let snapshot = test_building();

    let starts = starts(&snapshot, "floor-2", "T01", at());

    assert_eq!(
        starts,
        Ok(vec![
            "f2-table-north".to_owned(),
            "f2-table-south".to_owned()
        ])
    );
}

/// Checks that a code that no rack on the level has gives
/// `StartError::UnknownRack`, not a panic.
#[test]
fn starts_for_rack_rejects_unknown_code() {
    let snapshot = test_building();

    let starts = starts(&snapshot, "floor-3", "K99", at());

    assert_eq!(starts, Err(unknown_rack("floor-3", "K99")));
}

/// Checks that the code of a rack on another level gives
/// `StartError::UnknownRack`: `K01` is on floor 3, not on floor 4.
#[test]
fn starts_for_rack_rejects_code_of_other_level() {
    let snapshot = test_building();

    let starts = starts(&snapshot, "floor-4", "K01", at());

    assert_eq!(starts, Err(unknown_rack("floor-4", "K01")));
}

/// Checks that a level that is not in the snapshot gives
/// `StartError::UnknownRack`, not a panic.
#[test]
fn starts_for_rack_rejects_unknown_level() {
    let snapshot = test_building();

    let starts = starts(&snapshot, "floor-9", "K01", at());

    assert_eq!(starts, Err(unknown_rack("floor-9", "K01")));
}

/// Checks that a temporary rack gives its access node from its
/// `valid_from` on (half-open window).
#[test]
fn starts_for_rack_gives_access_node_of_temporary_rack_at_valid_from() {
    let mut snapshot = test_building();
    let display = display_mut(&mut snapshot);
    display.valid_from = Some(timestamp("2026-12-01T08:00:00Z"));
    display.valid_to = Some(timestamp("2027-01-06T18:00:00Z"));
    snapshot.validate().unwrap();

    let starts = starts(
        &snapshot,
        "floor-2",
        "D01",
        timestamp("2026-12-01T08:00:00Z"),
    );

    assert_eq!(starts, Ok(vec!["f2-display".to_owned()]));
}

/// Checks that a temporary rack gives `StartError::UnknownRack` from its
/// `valid_to` on (half-open window).
#[test]
fn starts_for_rack_rejects_temporary_rack_at_valid_to() {
    let mut snapshot = test_building();
    let display = display_mut(&mut snapshot);
    display.valid_from = Some(timestamp("2026-12-01T08:00:00Z"));
    display.valid_to = Some(timestamp("2027-01-06T18:00:00Z"));
    snapshot.validate().unwrap();

    let starts = starts(
        &snapshot,
        "floor-2",
        "D01",
        timestamp("2027-01-06T18:00:00Z"),
    );

    assert_eq!(starts, Err(unknown_rack("floor-2", "D01")));
}

/// Checks that a temporary rack with only `valid_from` gives
/// `StartError::UnknownRack` before it.
#[test]
fn starts_for_rack_rejects_temporary_rack_before_valid_from() {
    let mut snapshot = test_building();
    display_mut(&mut snapshot).valid_from = Some(timestamp("2027-01-01T00:00:00Z"));
    snapshot.validate().unwrap();

    let starts = starts(&snapshot, "floor-2", "D01", at());

    assert_eq!(starts, Err(unknown_rack("floor-2", "D01")));
}

/// Checks that a temporary rack with only `valid_to` is open towards the
/// past: it gives its access node before `valid_to`.
#[test]
fn starts_for_rack_gives_access_node_of_rack_with_only_valid_to() {
    let mut snapshot = test_building();
    display_mut(&mut snapshot).valid_to = Some(timestamp("2027-01-06T18:00:00Z"));
    snapshot.validate().unwrap();

    let starts = starts(&snapshot, "floor-2", "D01", at());

    assert_eq!(starts, Ok(vec!["f2-display".to_owned()]));
}

/// Checks that the code is compared ASCII case-insensitively: "k01" finds
/// `K01`.
#[test]
fn starts_for_rack_finds_code_in_other_case() {
    let snapshot = test_building();

    let starts = starts(&snapshot, "floor-3", "k01", at());

    assert_eq!(starts, Ok(vec!["f3-k-near".to_owned()]));
}

/// Checks that whitespace around the code is removed: " K01 " finds `K01`.
#[test]
fn starts_for_rack_finds_code_with_surrounding_spaces() {
    let snapshot = test_building();

    let starts = starts(&snapshot, "floor-3", " K01 ", at());

    assert_eq!(starts, Ok(vec!["f3-k-near".to_owned()]));
}

/// Checks that whitespace inside the code is removed too, also together
/// with another case: "K 01" and "k 0 1" both find `K01`.
#[test]
fn starts_for_rack_finds_code_with_inner_spaces() {
    let snapshot = test_building();

    let starts: Vec<_> = ["K 01", "k 0 1"]
        .into_iter()
        .map(|code| starts(&snapshot, "floor-3", code, at()))
        .collect();

    assert_eq!(
        starts,
        [
            Ok(vec!["f3-k-near".to_owned()]),
            Ok(vec!["f3-k-near".to_owned()])
        ]
    );
}

/// Checks that only ASCII letters fold, as with SQLite `NOCASE`: with
/// display case `D01` renamed to "é01", "É01" gives
/// `StartError::UnknownRack` with the code as typed.
#[test]
fn starts_for_rack_rejects_code_with_non_ascii_letter_in_other_case() {
    let mut snapshot = test_building();
    display_mut(&mut snapshot).code = "é01".to_owned();
    snapshot.validate().unwrap();

    let starts = starts(&snapshot, "floor-2", "É01", at());

    assert_eq!(starts, Err(unknown_rack("floor-2", "É01")));
}

/// Checks that a rack without access nodes gives no start nodes rather than
/// an error: head rack `H01` with its access point removed.
#[test]
fn starts_for_rack_gives_nothing_for_rack_without_access_nodes() {
    let mut snapshot = test_building();
    snapshot
        .rack_accesses
        .retain(|access| access.rack.as_str() != "f3-h01");
    snapshot.validate().unwrap();

    let starts = starts(&snapshot, "floor-3", "H01", at());

    assert_eq!(starts, Ok(Vec::new()));
}
