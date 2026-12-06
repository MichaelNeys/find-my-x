//! Checks that `seed_snapshot` refuses a building the schema or the database
//! does not accept, and then rolls back the whole transaction.
//!
//! See `docs/development.md` ("Database and migrations") and
//! `docs/data-model.md` ("Constraints in the schema"). Every test uses a
//! fresh in-memory database.

#![allow(clippy::unwrap_used)]

// Each test file is its own crate and uses only part of the shared helpers;
// the rest would be reported as dead code in that crate.
#[allow(dead_code)]
mod common;

use server::seed::{self, SeedError};

use crate::common::{
    count, count_rows, fresh_database, test_building, test_building_with_second_floor_4,
    test_building_with_stairs_without_steps,
};

/// Checks that seeding a building the demo tenant already has is refused,
/// naming the building.
#[tokio::test]
async fn seed_snapshot_refuses_existing_building() {
    let pool = fresh_database().await;
    let snapshot = test_building();
    seed::seed_snapshot(&pool, &snapshot).await.unwrap();

    let result = seed::seed_snapshot(&pool, &snapshot).await;

    assert!(
        matches!(&result, Err(SeedError::BuildingExists { name }) if name == "Test library"),
        "{result:?}"
    );
}

/// Checks that a refused second run leaves every table as it was.
#[tokio::test]
async fn seed_snapshot_keeps_database_when_building_exists() {
    let pool = fresh_database().await;
    let snapshot = test_building();
    seed::seed_snapshot(&pool, &snapshot).await.unwrap();
    let before = count_rows(&pool).await;

    let _refused = seed::seed_snapshot(&pool, &snapshot).await;

    assert_eq!(count_rows(&pool).await, before);
}

/// Checks that the schema refuses a second floor 4, naming that level.
#[tokio::test]
async fn seed_snapshot_rejects_duplicate_ordinal() {
    let pool = fresh_database().await;
    let snapshot = test_building_with_second_floor_4();

    let result = seed::seed_snapshot(&pool, &snapshot).await;

    assert!(
        matches!(
            &result,
            Err(SeedError::Rejected { owner, source: sqlx::Error::Database(_) })
                if owner == r#"level "floor-4-copy""#
        ),
        "{result:?}"
    );
}

/// Checks that a refused level rolls back everything, the demo tenant included.
#[tokio::test]
async fn seed_snapshot_rolls_back_rejected_level() {
    let pool = fresh_database().await;
    let snapshot = test_building_with_second_floor_4();

    let _rejected = seed::seed_snapshot(&pool, &snapshot).await;

    let rows = (
        count(&pool, "tenant").await,
        count(&pool, "building").await,
        count(&pool, "level").await,
    );
    assert_eq!(rows, (0, 0, 0));
}

/// Checks that the schema refuses stairs without steps, naming that edge.
#[tokio::test]
async fn seed_snapshot_rejects_stairs_without_steps() {
    let pool = fresh_database().await;
    let snapshot = test_building_with_stairs_without_steps();

    let result = seed::seed_snapshot(&pool, &snapshot).await;

    assert!(
        matches!(
            &result,
            Err(SeedError::Rejected { owner, source: sqlx::Error::Database(_) })
                if owner == r#"edge "stairs-2-3""#
        ),
        "{result:?}"
    );
}

/// Checks that a refused edge rolls back every row written before it.
#[tokio::test]
async fn seed_snapshot_rolls_back_rejected_edge() {
    let pool = fresh_database().await;
    let snapshot = test_building_with_stairs_without_steps();

    let _rejected = seed::seed_snapshot(&pool, &snapshot).await;

    let rows = count_rows(&pool).await;
    assert!(rows.iter().all(|(_, rows)| *rows == 0), "{rows:?}");
}
