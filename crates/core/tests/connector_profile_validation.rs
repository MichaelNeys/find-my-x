//! Checks that `Snapshot::from_json` and `Snapshot::validate` catch the rules
//! of vertical connectors and route profiles, by breaking one rule at a time
//! in a copy of the test building. The other rules are checked in
//! `snapshot_validation.rs`.

#![allow(clippy::unwrap_used)]

use core_types::{RouteProfile, Snapshot, SnapshotError, VerticalConnector};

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
