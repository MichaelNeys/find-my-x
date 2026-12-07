//! Checks that `seed_snapshot` loads a building into the database: every
//! object, with its keys resolved to database IDs, for the demo tenant, in one
//! transaction that is rolled back as a whole when the schema refuses a row.
//! Resolving keys is checked in `seed_snapshot_keys.rs`, the rollback in
//! `seed_snapshot_rollback.rs`.
//!
//! See `docs/development.md` ("Test data", "Database and migrations"),
//! `docs/architecture.md` ("Snapshot format") and `docs/data-model.md`
//! ("Design rules", "Constraints in the schema"). Every test uses a fresh
//! in-memory database.

#![allow(clippy::unwrap_used)]

// Each test file is its own crate and uses only part of the shared helpers;
// the rest would be reported as dead code in that crate.
#[allow(dead_code)]
mod common;

use server::seed::{self, DEMO_TENANT_NAME};

use crate::common::{count, count_rows, fresh_database, test_building};

/// Checks that every object of the fixture becomes one row.
#[tokio::test]
async fn seed_snapshot_stores_every_object() {
    let pool = fresh_database().await;
    let snapshot = test_building();
    let closure_edges: usize = snapshot
        .closures
        .iter()
        .map(|closure| closure.edges.len())
        .sum();
    let expected = vec![
        ("tenant", 1),
        ("building", 1),
        ("level", snapshot.levels.len()),
        ("wall", snapshot.walls.len()),
        ("zone", snapshot.zones.len()),
        ("aisle", snapshot.aisles.len()),
        ("rack", snapshot.racks.len()),
        ("rack_access", snapshot.rack_accesses.len()),
        ("vertical_connector", snapshot.vertical_connectors.len()),
        ("node", snapshot.nodes.len()),
        ("edge", snapshot.edges.len()),
        ("qr_code", snapshot.qr_codes.len()),
        ("item", snapshot.items.len()),
        ("placement", snapshot.placements.len()),
        ("route_profile", snapshot.route_profiles.len()),
        ("closure", snapshot.closures.len()),
        ("closure_edge", closure_edges),
        ("plan_revision", 1),
    ];
    let expected: Vec<(&str, i64)> = expected
        .into_iter()
        .map(|(table, rows)| (table, i64::try_from(rows).unwrap()))
        .collect();

    seed::seed_snapshot(&pool, &snapshot).await.unwrap();

    assert_eq!(count_rows(&pool).await, expected);
}

/// Checks that the returned ID is the building, with the fixture's name and timezone.
#[tokio::test]
async fn seed_snapshot_returns_new_building() {
    let pool = fresh_database().await;
    let snapshot = test_building();

    let building_id = seed::seed_snapshot(&pool, &snapshot).await.unwrap();

    let building: (String, String) =
        sqlx::query_as("SELECT name, timezone FROM building WHERE id = ?")
            .bind(building_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        building,
        ("Test library".to_owned(), "Europe/Brussels".to_owned())
    );
}

/// Checks that the building keeps the fixture's plan version, with one plan revision (ADR 0010).
#[tokio::test]
async fn seed_snapshot_keeps_plan_version_with_one_revision() {
    let pool = fresh_database().await;
    let snapshot = test_building();

    let building_id = seed::seed_snapshot(&pool, &snapshot).await.unwrap();

    let plan_version: i64 = sqlx::query_scalar("SELECT plan_version FROM building WHERE id = ?")
        .bind(building_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    let revisions = count(&pool, "plan_revision").await;
    assert_eq!((plan_version, revisions), (1, 1));
}

/// Checks that a database without tenants gets the demo tenant, which owns the building.
#[tokio::test]
async fn seed_snapshot_creates_demo_tenant_for_building() {
    let pool = fresh_database().await;
    let snapshot = test_building();

    let building_id = seed::seed_snapshot(&pool, &snapshot).await.unwrap();

    let tenant_name: String = sqlx::query_scalar(
        "SELECT tenant.name FROM building JOIN tenant ON tenant.id = building.tenant_id \
         WHERE building.id = ?",
    )
    .bind(building_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(tenant_name, DEMO_TENANT_NAME);
}

/// Checks that a second building goes to the existing demo tenant, not a new one.
#[tokio::test]
async fn seed_snapshot_reuses_existing_demo_tenant() {
    let pool = fresh_database().await;
    let first = test_building();
    let mut second = test_building();
    second.building.name = "Second library".to_owned();
    // QR codes are unique across all buildings, so the copy has none.
    second.qr_codes.clear();
    seed::seed_snapshot(&pool, &first).await.unwrap();

    seed::seed_snapshot(&pool, &second).await.unwrap();

    let tenants = count(&pool, "tenant").await;
    let owners: i64 = sqlx::query_scalar("SELECT count(DISTINCT tenant_id) FROM building")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!((tenants, owners), (1, 1));
}

/// Checks that the route profiles of the fixture are created for the demo tenant.
#[tokio::test]
async fn seed_snapshot_creates_route_profiles_for_demo_tenant() {
    let pool = fresh_database().await;
    let snapshot = test_building();

    seed::seed_snapshot(&pool, &snapshot).await.unwrap();

    let names: Vec<String> = sqlx::query_scalar(
        "SELECT route_profile.name FROM route_profile \
         JOIN tenant ON tenant.id = route_profile.tenant_id \
         WHERE tenant.name = ? ORDER BY route_profile.name",
    )
    .bind(DEMO_TENANT_NAME)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(names, ["default", "step_free", "wheelchair"]);
}

/// Checks that a route profile keeps every value of the fixture.
#[tokio::test]
async fn seed_snapshot_stores_route_profile_values() {
    let pool = fresh_database().await;
    let snapshot = test_building();

    seed::seed_snapshot(&pool, &snapshot).await.unwrap();

    let wheelchair: (i64, i64, Option<f64>, Option<f64>, f64, f64, f64, f64) = sqlx::query_as(
        "SELECT allow_steps, allow_stairs, max_slope_pct, min_width_m, elevator_penalty_s, \
         door_penalty_s, manual_door_penalty_s, walking_speed_m_s FROM route_profile \
         WHERE name = 'wheelchair'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        wheelchair,
        (0, 0, Some(5.0), Some(0.9), 0.0, 2.0, 15.0, 1.0)
    );
}

/// Checks that every route profile keeps both door penalties of the fixture.
#[tokio::test]
async fn seed_snapshot_stores_door_penalties() {
    let pool = fresh_database().await;
    let snapshot = test_building();

    seed::seed_snapshot(&pool, &snapshot).await.unwrap();

    let penalties: Vec<(String, f64, f64)> = sqlx::query_as(
        "SELECT name, door_penalty_s, manual_door_penalty_s FROM route_profile ORDER BY name",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        penalties,
        [
            ("default".to_owned(), 2.0, 4.0),
            ("step_free".to_owned(), 2.0, 8.0),
            ("wheelchair".to_owned(), 2.0, 15.0)
        ]
    );
}

/// Checks that every vertical connector keeps its time per metre and waiting
/// time: 4.3 s/m for the stairs, 2.3 s/m and a 20 s wait for the lift, none
/// for the ramp.
#[tokio::test]
async fn seed_snapshot_stores_connector_times() {
    let pool = fresh_database().await;
    let snapshot = test_building();

    seed::seed_snapshot(&pool, &snapshot).await.unwrap();

    let times: Vec<(String, Option<f64>, Option<f64>)> = sqlx::query_as(
        "SELECT name, time_per_m_s, wait_time_s FROM vertical_connector ORDER BY name",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        times,
        [
            ("Lift".to_owned(), Some(2.3), Some(20.0)),
            ("Main stairs".to_owned(), Some(4.3), None),
            ("Mezzanine ramp".to_owned(), None, None)
        ]
    );
}

/// Checks that a profile the tenant already has is kept, not duplicated or overwritten.
#[tokio::test]
async fn seed_snapshot_keeps_existing_route_profile() {
    let pool = fresh_database().await;
    let tenant_id = sqlx::query("INSERT INTO tenant (name) VALUES (?)")
        .bind(DEMO_TENANT_NAME)
        .execute(&pool)
        .await
        .unwrap()
        .last_insert_rowid();
    sqlx::query(
        "INSERT INTO route_profile (tenant_id, name, allow_steps, allow_stairs, \
         elevator_penalty_s, walking_speed_m_s) VALUES (?, 'wheelchair', 0, 0, 10, 0.8)",
    )
    .bind(tenant_id)
    .execute(&pool)
    .await
    .unwrap();
    let snapshot = test_building();

    seed::seed_snapshot(&pool, &snapshot).await.unwrap();

    let wheelchairs: Vec<(f64, f64)> = sqlx::query_as(
        "SELECT elevator_penalty_s, walking_speed_m_s FROM route_profile \
         WHERE name = 'wheelchair'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(wheelchairs, [(10.0, 0.8)]);
}
