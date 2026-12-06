//! Checks that `Snapshot::from_json` and `Snapshot::validate` catch every
//! rule, by breaking one rule at a time in a copy of the test building.

#![allow(clippy::unwrap_used)]

use core_types::{
    DoorType, Edge, Key, RouteProfile, Snapshot, SnapshotError, Timestamp, VerticalConnector,
};

/// The hand-made test building, embedded at compile time.
const TEST_BUILDING: &str = include_str!("../../../fixtures/test-building.json");

/// Reads the test building.
///
/// # Returns
///
/// The snapshot of the test building.
fn test_building() -> Snapshot {
    Snapshot::from_json(TEST_BUILDING).unwrap()
}

/// Returns the edge with the given key.
///
/// # Arguments
///
/// * `snapshot` - The snapshot that holds the edge.
/// * `key` - The key of the edge.
///
/// # Returns
///
/// The edge, to change it.
///
/// # Panics
///
/// Panics if the snapshot has no edge with that key.
fn edge_mut<'a>(snapshot: &'a mut Snapshot, key: &str) -> &'a mut Edge {
    snapshot
        .edges
        .iter_mut()
        .find(|edge| edge.key.as_str() == key)
        .unwrap()
}

/// Returns the vertical connector with the given key.
///
/// # Arguments
///
/// * `snapshot` - The snapshot that holds the connector.
/// * `key` - The key of the connector.
///
/// # Returns
///
/// The connector, to change it.
///
/// # Panics
///
/// Panics if the snapshot has no connector with that key.
fn connector_mut<'a>(snapshot: &'a mut Snapshot, key: &str) -> &'a mut VerticalConnector {
    snapshot
        .vertical_connectors
        .iter_mut()
        .find(|connector| connector.key.as_str() == key)
        .unwrap()
}

/// Returns the route profile with the given name.
///
/// # Arguments
///
/// * `snapshot` - The snapshot that holds the profile.
/// * `name` - The name of the profile.
///
/// # Returns
///
/// The profile, to change it.
///
/// # Panics
///
/// Panics if the snapshot has no profile with that name.
fn profile_mut<'a>(snapshot: &'a mut Snapshot, name: &str) -> &'a mut RouteProfile {
    snapshot
        .route_profiles
        .iter_mut()
        .find(|profile| profile.name == name)
        .unwrap()
}

/// Returns whether a result is an unknown reference to an object of a kind.
///
/// # Arguments
///
/// * `result` - The result of `validate`.
/// * `expected_kind` - The kind of object that should be missing.
///
/// # Returns
///
/// `true` if `result` is that error.
fn is_unknown(result: &Result<(), SnapshotError>, expected_kind: &str) -> bool {
    matches!(result, Err(SnapshotError::UnknownReference { kind, .. }) if *kind == expected_kind)
}

/// Returns whether a result is a broken rule within one object.
///
/// # Arguments
///
/// * `result` - The result of `validate`.
///
/// # Returns
///
/// `true` if `result` is [`SnapshotError::InvalidRow`].
fn is_invalid_row(result: &Result<(), SnapshotError>) -> bool {
    matches!(result, Err(SnapshotError::InvalidRow { .. }))
}

/// Checks that a snapshot survives being written and read back.
#[test]
fn from_json_round_trips_snapshot() {
    let snapshot = test_building();

    let json = serde_json::to_string(&snapshot).unwrap();
    let back = Snapshot::from_json(&json).unwrap();

    assert_eq!(back, snapshot);
}

/// Checks that a misspelt field is rejected instead of silently ignored.
#[test]
fn from_json_rejects_unknown_field() {
    let json = TEST_BUILDING.replacen("\"plan_version\"", "\"plan_versoin\"", 1);

    let result = Snapshot::from_json(&json);

    assert!(matches!(result, Err(SnapshotError::Json(_))));
}

/// Checks that an impossible time in the JSON is rejected.
#[test]
fn from_json_rejects_impossible_time() {
    let json = TEST_BUILDING.replacen("2026-12-01T08:00:00Z", "2026-02-31T08:00:00Z", 1);

    let result = Snapshot::from_json(&json);

    assert!(matches!(result, Err(SnapshotError::Json(_))));
}

/// Checks that an ordinal that is not a number is rejected.
#[test]
fn from_json_rejects_ordinal_that_is_not_a_number() {
    let json = TEST_BUILDING.replacen("\"ordinal\": 3.5", "\"ordinal\": \"3.5\"", 1);

    let result = Snapshot::from_json(&json);

    assert!(matches!(result, Err(SnapshotError::Json(_))));
}

/// Checks that two nodes with one key are reported.
#[test]
fn validate_rejects_duplicate_key() {
    let mut snapshot = test_building();
    let copy = snapshot.nodes[0].clone();
    snapshot.nodes.push(copy);

    let result = snapshot.validate();

    assert!(matches!(
        result,
        Err(SnapshotError::DuplicateKey { kind: "node", .. })
    ));
}

/// Checks that two QR codes with one code are reported.
#[test]
fn validate_rejects_duplicate_qr_code() {
    let mut snapshot = test_building();
    let copy = snapshot.qr_codes[0].clone();
    snapshot.qr_codes.push(copy);

    let result = snapshot.validate();

    assert!(matches!(
        result,
        Err(SnapshotError::DuplicateName {
            kind: "QR code",
            ..
        })
    ));
}

/// Checks that two route profiles with one name are reported.
#[test]
fn validate_rejects_duplicate_route_profile() {
    let mut snapshot = test_building();
    let copy = snapshot.route_profiles[0].clone();
    snapshot.route_profiles.push(copy);

    let result = snapshot.validate();

    assert!(matches!(
        result,
        Err(SnapshotError::DuplicateName {
            kind: "route profile",
            ..
        })
    ));
}

/// Checks that a second floor with the same ordinal is reported.
#[test]
fn validate_rejects_duplicate_ordinal() {
    let mut snapshot = test_building();
    let mut copy = snapshot.levels[0].clone();
    copy.key = Key::new("floor-2-again");
    snapshot.levels.push(copy);

    let result = snapshot.validate();

    assert!(matches!(result, Err(SnapshotError::DuplicateOrdinal(_))));
}

/// Checks that two racks with one code on one level are reported.
#[test]
fn validate_rejects_duplicate_rack_code_on_level() {
    let mut snapshot = test_building();
    let mut copy = snapshot
        .racks
        .iter()
        .find(|rack| rack.code == "K01")
        .unwrap()
        .clone();
    copy.key = Key::new("f3-k01-again");
    snapshot.racks.push(copy);

    let result = snapshot.validate();

    assert!(matches!(
        result,
        Err(SnapshotError::DuplicateCode { kind: "rack", .. })
    ));
}

/// Checks that two racks on one level whose codes differ only in ASCII case
/// are reported, so a code typed in any case finds one rack: `k01` next to
/// `K01` on floor 3.
#[test]
fn validate_rejects_rack_code_on_level_in_other_case() {
    let mut snapshot = test_building();
    let mut copy = snapshot
        .racks
        .iter()
        .find(|rack| rack.code == "K01")
        .unwrap()
        .clone();
    copy.key = Key::new("f3-k01-lower");
    copy.code = "k01".to_owned();
    snapshot.racks.push(copy);

    let result = snapshot.validate();

    assert!(matches!(
        result,
        Err(SnapshotError::DuplicateCode { kind: "rack", .. })
    ));
}

/// Checks that one rack code on different levels is accepted: display case
/// `D01` on floor 2 renamed to `K01`, which floor 3 also has.
#[test]
fn validate_accepts_rack_code_on_other_level() {
    let mut snapshot = test_building();
    let display = snapshot
        .racks
        .iter_mut()
        .find(|rack| rack.key.as_str() == "f2-d01")
        .unwrap();
    display.code = "K01".to_owned();

    let result = snapshot.validate();

    assert!(result.is_ok(), "{result:?}");
}

/// Checks that a rack code with whitespace, inside or around it, is
/// rejected, so a typed code without whitespace finds the rack.
#[test]
fn validate_rejects_rack_code_with_whitespace() {
    let codes = ["K 01", " K01", "K01 ", "K\t01"];

    let results: Vec<bool> = codes
        .into_iter()
        .map(|code| {
            let mut snapshot = test_building();
            let rack = snapshot
                .racks
                .iter_mut()
                .find(|rack| rack.code == "K01")
                .unwrap();
            rack.code = code.to_owned();
            is_invalid_row(&snapshot.validate())
        })
        .collect();

    assert_eq!(results, [true, true, true, true]);
}

/// Checks that an empty rack code is rejected, like the schema's
/// `CHECK (code <> '')`: rack `K01` on floor 3 with code `""`.
#[test]
fn validate_rejects_empty_rack_code() {
    let mut snapshot = test_building();
    let rack = snapshot
        .racks
        .iter_mut()
        .find(|rack| rack.code == "K01")
        .unwrap();
    rack.code = String::new();

    let result = snapshot.validate();

    assert!(is_invalid_row(&result), "{result:?}");
}

/// Checks that two aisles with one code on one level are reported.
#[test]
fn validate_rejects_duplicate_aisle_code_on_level() {
    let mut snapshot = test_building();
    let mut copy = snapshot.aisles[0].clone();
    copy.key = Key::new("aisle-again");
    snapshot.aisles.push(copy);

    let result = snapshot.validate();

    assert!(matches!(
        result,
        Err(SnapshotError::DuplicateCode { kind: "aisle", .. })
    ));
}

/// Checks that a wall on a level that does not exist is reported.
#[test]
fn validate_rejects_wall_on_unknown_level() {
    let mut snapshot = test_building();
    snapshot.walls[0].level = Key::new("floor-9");

    let result = snapshot.validate();

    assert!(is_unknown(&result, "level"));
}

/// Checks that a zone on a level that does not exist is reported.
#[test]
fn validate_rejects_zone_on_unknown_level() {
    let mut snapshot = test_building();
    snapshot.zones[0].level = Key::new("floor-9");

    let result = snapshot.validate();

    assert!(is_unknown(&result, "level"));
}

/// Checks that an aisle on a level that does not exist is reported.
#[test]
fn validate_rejects_aisle_on_unknown_level() {
    let mut snapshot = test_building();
    snapshot.aisles[0].level = Key::new("floor-9");

    let result = snapshot.validate();

    assert!(is_unknown(&result, "level"));
}

/// Checks that a rack in an aisle that does not exist is reported.
#[test]
fn validate_rejects_rack_in_unknown_aisle() {
    let mut snapshot = test_building();
    let rack = snapshot
        .racks
        .iter_mut()
        .find(|rack| rack.aisle.is_some())
        .unwrap();
    rack.aisle = Some(Key::new("f3-aisle-q"));

    let result = snapshot.validate();

    assert!(is_unknown(&result, "aisle"));
}

/// Checks that a node of a connector that does not exist is reported.
#[test]
fn validate_rejects_node_of_unknown_connector() {
    let mut snapshot = test_building();
    let node = snapshot
        .nodes
        .iter_mut()
        .find(|node| node.connector.is_some())
        .unwrap();
    node.connector = Some(Key::new("escalator"));

    let result = snapshot.validate();

    assert!(is_unknown(&result, "vertical connector"));
}

/// Checks that an edge to a node that does not exist is reported.
#[test]
fn validate_rejects_edge_to_unknown_node() {
    let mut snapshot = test_building();
    edge_mut(&mut snapshot, "f2-entrance-door").to_node = Key::new("f2-lobbby");

    let result = snapshot.validate();

    assert!(is_unknown(&result, "node"));
}

/// Checks that an access point on a rack that does not exist is reported.
#[test]
fn validate_rejects_access_point_of_unknown_rack() {
    let mut snapshot = test_building();
    snapshot.rack_accesses[0].rack = Key::new("f3-k99");

    let result = snapshot.validate();

    assert!(is_unknown(&result, "rack"));
}

/// Checks that a QR code pointing to a node that does not exist is reported.
#[test]
fn validate_rejects_qr_code_to_unknown_node() {
    let mut snapshot = test_building();
    snapshot.qr_codes[0].node = Some(Key::new("nowhere"));

    let result = snapshot.validate();

    assert!(is_unknown(&result, "node"));
}

/// Checks that a placement of an item that does not exist is reported.
#[test]
fn validate_rejects_placement_of_unknown_item() {
    let mut snapshot = test_building();
    snapshot.placements[0].item = Key::new("missing-book");

    let result = snapshot.validate();

    assert!(is_unknown(&result, "item"));
}

/// Checks that a closure of an edge that does not exist is reported.
#[test]
fn validate_rejects_closure_of_unknown_edge() {
    let mut snapshot = test_building();
    snapshot.closures[0].edges.push(Key::new("f4-nowhere"));

    let result = snapshot.validate();

    assert!(is_unknown(&result, "edge"));
}

/// Checks that stairs without steps are rejected, so they are never step-free.
#[test]
fn validate_rejects_stairs_without_steps() {
    let mut snapshot = test_building();
    edge_mut(&mut snapshot, "stairs-2-3").step_count = 0;

    let result = snapshot.validate();

    assert!(is_invalid_row(&result));
}

/// Checks that a corridor cannot hide steps; they need their own step edge.
#[test]
fn validate_rejects_corridor_with_steps() {
    let mut snapshot = test_building();
    edge_mut(&mut snapshot, "f2-lobby-west").step_count = 1;

    let result = snapshot.validate();

    assert!(is_invalid_row(&result));
}

/// Checks that a door type on an edge that is not a door is rejected.
#[test]
fn validate_rejects_door_type_on_corridor() {
    let mut snapshot = test_building();
    edge_mut(&mut snapshot, "f2-lobby-west").door_type = Some(DoorType::Manual);

    let result = snapshot.validate();

    assert!(is_invalid_row(&result));
}

/// Checks that a cost factor below 1 is rejected, so the heuristic stays valid.
#[test]
fn validate_rejects_cost_factor_below_one() {
    let mut snapshot = test_building();
    edge_mut(&mut snapshot, "f2-lobby-west").cost_factor = 0.5;

    let result = snapshot.validate();

    assert!(is_invalid_row(&result));
}

/// Checks that a connector node must name its connector.
#[test]
fn validate_rejects_connector_node_without_connector() {
    let mut snapshot = test_building();
    let node = snapshot
        .nodes
        .iter_mut()
        .find(|node| node.connector.is_some())
        .unwrap();
    node.connector = None;

    let result = snapshot.validate();

    assert!(is_invalid_row(&result));
}

/// Checks that an elevator without a waiting time is rejected.
#[test]
fn validate_rejects_elevator_without_waiting_time() {
    let mut snapshot = test_building();
    let lift = snapshot
        .vertical_connectors
        .iter_mut()
        .find(|connector| connector.key.as_str() == "lift")
        .unwrap();
    lift.wait_time_s = None;

    let result = snapshot.validate();

    assert!(is_invalid_row(&result));
}

/// Checks that stairs without a time per metre are rejected, so a climb has a cost.
#[test]
fn validate_rejects_stairs_without_time_per_metre() {
    let mut snapshot = test_building();
    connector_mut(&mut snapshot, "main-stairs").time_per_m_s = None;

    let result = snapshot.validate();

    assert!(is_invalid_row(&result));
}

/// Checks that an elevator without a time per metre is rejected, so a ride has a cost.
#[test]
fn validate_rejects_elevator_without_time_per_metre() {
    let mut snapshot = test_building();
    connector_mut(&mut snapshot, "lift").time_per_m_s = None;

    let result = snapshot.validate();

    assert!(is_invalid_row(&result));
}

/// Checks that a time per metre of 0 is rejected: it must be above 0.
#[test]
fn validate_rejects_zero_time_per_metre() {
    let mut snapshot = test_building();
    connector_mut(&mut snapshot, "main-stairs").time_per_m_s = Some(0.0);

    let result = snapshot.validate();

    assert!(is_invalid_row(&result));
}

/// Checks that a negative time per metre is rejected.
#[test]
fn validate_rejects_negative_time_per_metre() {
    let mut snapshot = test_building();
    connector_mut(&mut snapshot, "lift").time_per_m_s = Some(-2.3);

    let result = snapshot.validate();

    assert!(is_invalid_row(&result));
}

/// Checks that a ramp with a time per metre is rejected: a ramp costs its
/// length divided by the walking speed.
#[test]
fn validate_rejects_ramp_with_time_per_metre() {
    let mut snapshot = test_building();
    connector_mut(&mut snapshot, "mezzanine-ramp").time_per_m_s = Some(4.3);

    let result = snapshot.validate();

    assert!(is_invalid_row(&result));
}

/// Checks that a negative penalty for an automatic door is rejected.
#[test]
fn validate_rejects_negative_door_penalty() {
    let mut snapshot = test_building();
    profile_mut(&mut snapshot, "default").door_penalty_s = -2.0;

    let result = snapshot.validate();

    assert!(is_invalid_row(&result));
}

/// Checks that a negative penalty for a manual door is rejected.
#[test]
fn validate_rejects_negative_manual_door_penalty() {
    let mut snapshot = test_building();
    profile_mut(&mut snapshot, "wheelchair").manual_door_penalty_s = -15.0;

    let result = snapshot.validate();

    assert!(is_invalid_row(&result));
}

/// Checks that door penalties of 0 are accepted: a penalty is at least 0.
#[test]
fn validate_accepts_zero_door_penalties() {
    let mut snapshot = test_building();
    let profile = profile_mut(&mut snapshot, "default");
    profile.door_penalty_s = 0.0;
    profile.manual_door_penalty_s = 0.0;

    let result = snapshot.validate();

    assert!(result.is_ok(), "{result:?}");
}

/// Checks that a profile without door penalties reads them as 0, the same as
/// a missing elevator penalty.
#[test]
fn from_json_defaults_missing_door_penalties_to_zero() {
    let json = TEST_BUILDING.replacen(
        "\"door_penalty_s\": 2, \"manual_door_penalty_s\": 4, ",
        "",
        1,
    );

    let snapshot = Snapshot::from_json(&json).unwrap();

    let default = &snapshot.route_profiles[0];
    assert_eq!(
        (
            default.name.as_str(),
            default.door_penalty_s,
            default.manual_door_penalty_s
        ),
        ("default", 0.0, 0.0)
    );
}

/// Checks that a closure that ends before it starts is rejected.
#[test]
fn validate_rejects_closure_ending_before_start() {
    let mut snapshot = test_building();
    snapshot.closures[0].valid_to = Timestamp::parse("2027-01-01T00:00:00Z").unwrap();

    let result = snapshot.validate();

    assert!(is_invalid_row(&result));
}

/// Checks that a closure that lists one edge twice is rejected.
#[test]
fn validate_rejects_closure_listing_edge_twice() {
    let mut snapshot = test_building();
    let edge = snapshot.closures[0].edges[0].clone();
    snapshot.closures[0].edges.push(edge);

    let result = snapshot.validate();

    assert!(is_invalid_row(&result));
}

/// Checks that one access point listed twice for a rack is rejected.
#[test]
fn validate_rejects_duplicate_access_point() {
    let mut snapshot = test_building();
    let copy = snapshot.rack_accesses[0].clone();
    snapshot.rack_accesses.push(copy);

    let result = snapshot.validate();

    assert!(is_invalid_row(&result));
}

/// Checks that a retired QR code that still points to a node is rejected.
#[test]
fn validate_rejects_retired_qr_code_with_node() {
    let mut snapshot = test_building();
    let retired = snapshot
        .qr_codes
        .iter_mut()
        .find(|code| code.retired_at.is_some())
        .unwrap();
    retired.node = Some(Key::new("f2-entrance"));

    let result = snapshot.validate();

    assert!(is_invalid_row(&result));
}
