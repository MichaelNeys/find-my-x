//! Checks that `seed_snapshot` publishes the building it loads: one published
//! `plan_revision` with the plan part of the snapshot as JSON, so the API can
//! serve it.
//!
//! See `docs/adr/0010-published-plan-and-snapshot-etag.md` ("Decision",
//! "Consequences": `seed` publishes) and `docs/data-model.md` (`plan_revision`).
//! Every test uses a fresh in-memory database.

#![allow(clippy::unwrap_used)]

// Each test file is its own crate and uses only part of the shared helpers;
// the rest would be reported as dead code in that crate.
#[allow(dead_code)]
mod common;

use sqlx::SqlitePool;

use core_types::Snapshot;
use server::seed;

use crate::common::{fresh_database, test_building};

/// Reads the published plan of a building.
///
/// # Arguments
///
/// * `pool` - The database.
/// * `building_id` - The building.
///
/// # Returns
///
/// The `plan` of its only published revision, read with
/// [`Snapshot::from_json`].
///
/// # Panics
///
/// Panics if the building has no published revision or its plan is not a
/// valid snapshot.
async fn published_plan(pool: &SqlitePool, building_id: i64) -> Snapshot {
    let plan: String = sqlx::query_scalar(
        "SELECT plan FROM plan_revision WHERE building_id = ? AND status = 'published'",
    )
    .bind(building_id)
    .fetch_one(pool)
    .await
    .unwrap();
    Snapshot::from_json(&plan).unwrap()
}

/// Checks that seeding writes a published revision with version 1, by `seed`.
#[tokio::test]
async fn seed_snapshot_publishes_version_1() {
    let pool = fresh_database().await;
    let snapshot = test_building();

    let building_id = seed::seed_snapshot(&pool, &snapshot).await.unwrap();

    let revision: (i64, String, String) =
        sqlx::query_as("SELECT version, status, author FROM plan_revision WHERE building_id = ?")
            .bind(building_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(revision, (1, "published".to_owned(), "seed".to_owned()));
}

/// Checks that the published plan is a snapshot of the building with plan version 1.
#[tokio::test]
async fn seed_snapshot_publishes_plan_as_snapshot() {
    let pool = fresh_database().await;
    let snapshot = test_building();

    let building_id = seed::seed_snapshot(&pool, &snapshot).await.unwrap();

    let plan = published_plan(&pool, building_id).await;
    assert_eq!(
        (plan.building.name.as_str(), plan.building.plan_version),
        ("Test library", 1)
    );
}

/// Checks that the published plan holds every plan object of the fixture.
#[tokio::test]
async fn seed_snapshot_publishes_every_plan_object() {
    let pool = fresh_database().await;
    let snapshot = test_building();

    let building_id = seed::seed_snapshot(&pool, &snapshot).await.unwrap();

    let plan = published_plan(&pool, building_id).await;
    let counts = [
        plan.levels.len(),
        plan.walls.len(),
        plan.zones.len(),
        plan.aisles.len(),
        plan.racks.len(),
        plan.rack_accesses.len(),
        plan.vertical_connectors.len(),
        plan.nodes.len(),
        plan.edges.len(),
        plan.route_profiles.len(),
    ];
    let expected = [
        snapshot.levels.len(),
        snapshot.walls.len(),
        snapshot.zones.len(),
        snapshot.aisles.len(),
        snapshot.racks.len(),
        snapshot.rack_accesses.len(),
        snapshot.vertical_connectors.len(),
        snapshot.nodes.len(),
        snapshot.edges.len(),
        snapshot.route_profiles.len(),
    ];
    assert_eq!(counts, expected);
}

/// Checks that the published plan leaves out QR codes, items, placements and closures.
#[tokio::test]
async fn seed_snapshot_publishes_plan_without_volatile_rows() {
    let pool = fresh_database().await;
    let snapshot = test_building();

    let building_id = seed::seed_snapshot(&pool, &snapshot).await.unwrap();

    let plan = published_plan(&pool, building_id).await;
    let counts = [
        plan.qr_codes.len(),
        plan.items.len(),
        plan.placements.len(),
        plan.closures.len(),
    ];
    assert_eq!(counts, [0, 0, 0, 0]);
}

/// Checks that the keys in the published plan are database IDs: rack K01 has
/// the ID of the stored rack K01 as its key.
#[tokio::test]
async fn seed_snapshot_publishes_plan_with_database_ids_as_keys() {
    let pool = fresh_database().await;
    let snapshot = test_building();
    let building_id = seed::seed_snapshot(&pool, &snapshot).await.unwrap();
    let rack_id: i64 = sqlx::query_scalar("SELECT id FROM rack WHERE code = 'K01'")
        .fetch_one(&pool)
        .await
        .unwrap();

    let plan = published_plan(&pool, building_id).await;

    let k01 = plan.racks.iter().find(|rack| rack.code == "K01").unwrap();
    assert_eq!(k01.key.as_str(), rack_id.to_string());
}
