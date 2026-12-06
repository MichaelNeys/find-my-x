//! Checks that `seed_snapshot` resolves the keys of a building to database
//! IDs (placements, access points, edges, closures and QR codes) and stores
//! the edge lengths.
//!
//! See `docs/development.md` ("Test data", "Database and migrations"),
//! `docs/architecture.md` ("Snapshot format") and `docs/data-model.md`
//! ("Design rules"). Every test uses a fresh in-memory database.

#![allow(clippy::unwrap_used)]

// Each test file is its own crate and uses only part of the shared helpers;
// the rest would be reported as dead code in that crate.
#[allow(dead_code)]
mod common;

use server::seed::{self};

use crate::common::{edge, edge_mut, fresh_database, test_building};

/// Tolerance for comparing lengths, in metres.
const TOLERANCE_M: f64 = 1e-9;

/// Checks that a placement points to the rack its key named: Dune is on K01 of floor 3.
#[tokio::test]
async fn seed_snapshot_resolves_placement_to_rack() {
    let pool = fresh_database().await;
    let snapshot = test_building();

    seed::seed_snapshot(&pool, &snapshot).await.unwrap();

    let racks: Vec<(String, f64)> = sqlx::query_as(
        "SELECT rack.code, level.ordinal FROM placement \
         JOIN item ON item.id = placement.item_id \
         JOIN rack ON rack.id = placement.rack_id \
         JOIN level ON level.id = rack.level_id \
         WHERE item.title = 'Dune'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(racks, [("K01".to_owned(), 3.0)]);
}

/// Checks that the access points of the table are its north and south nodes.
#[tokio::test]
async fn seed_snapshot_resolves_rack_access_to_node() {
    let pool = fresh_database().await;
    let snapshot = test_building();

    seed::seed_snapshot(&pool, &snapshot).await.unwrap();

    let access_points: Vec<(String, f64, f64)> = sqlx::query_as(
        "SELECT rack_access.label, node.x, node.y FROM rack_access \
         JOIN rack ON rack.id = rack_access.rack_id \
         JOIN node ON node.id = rack_access.node_id \
         WHERE rack.code = 'T01' ORDER BY rack_access.label",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        access_points,
        [
            ("north".to_owned(), 12.0, 6.0),
            ("south".to_owned(), 12.0, 4.0)
        ]
    );
}

/// Checks that an edge connects the nodes its keys named, in the same direction:
/// the ramp runs from (2, 8) on floor 3 to (20, 9) on the mezzanine.
#[tokio::test]
async fn seed_snapshot_resolves_edge_nodes() {
    let pool = fresh_database().await;
    let snapshot = test_building();

    seed::seed_snapshot(&pool, &snapshot).await.unwrap();

    let ramps: Vec<(f64, f64, f64, f64, f64, f64)> = sqlx::query_as(
        "SELECT from_level.ordinal, from_node.x, from_node.y, \
         to_level.ordinal, to_node.x, to_node.y FROM edge \
         JOIN node AS from_node ON from_node.id = edge.from_node \
         JOIN level AS from_level ON from_level.id = from_node.level_id \
         JOIN node AS to_node ON to_node.id = edge.to_node \
         JOIN level AS to_level ON to_level.id = to_node.level_id \
         WHERE edge.kind = 'ramp'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(ramps, [(3.0, 2.0, 8.0, 3.5, 20.0, 9.0)]);
}

/// Checks that a closure blocks the edge its key named: the corridor from
/// (8, 3) to (22, 3) on floor 4.
#[tokio::test]
async fn seed_snapshot_resolves_closure_edge() {
    let pool = fresh_database().await;
    let snapshot = test_building();

    seed::seed_snapshot(&pool, &snapshot).await.unwrap();

    let blocked: Vec<(String, f64, f64, f64, f64, f64)> = sqlx::query_as(
        "SELECT closure.reason, level.ordinal, from_node.x, from_node.y, to_node.x, to_node.y \
         FROM closure_edge \
         JOIN closure ON closure.id = closure_edge.closure_id \
         JOIN edge ON edge.id = closure_edge.edge_id \
         JOIN node AS from_node ON from_node.id = edge.from_node \
         JOIN level ON level.id = from_node.level_id \
         JOIN node AS to_node ON to_node.id = edge.to_node",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        blocked,
        [("Works on floor 4".to_owned(), 4.0, 8.0, 3.0, 22.0, 3.0)]
    );
}

/// Checks that `length_m` is computed from the coordinates of the two nodes.
#[tokio::test]
async fn seed_snapshot_computes_edge_length() {
    let pool = fresh_database().await;
    let snapshot = test_building();
    // The corridor from (12, 4) to (10.5, 5) on floor 2 runs diagonally.
    let corridor = edge(&snapshot, "f2-table-around-1");

    seed::seed_snapshot(&pool, &snapshot).await.unwrap();

    let length_m: f64 = sqlx::query_scalar(
        "SELECT edge.length_m FROM edge \
         JOIN node AS from_node ON from_node.id = edge.from_node \
         JOIN node AS to_node ON to_node.id = edge.to_node \
         JOIN level ON level.id = from_node.level_id \
         WHERE level.ordinal = 2 AND from_node.x = 12 AND from_node.y = 4 \
         AND to_node.x = 10.5 AND to_node.y = 5",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let expected_m = snapshot.edge_length_m(corridor).unwrap();
    assert!((length_m - expected_m).abs() < TOLERANCE_M, "{length_m}");
}

/// Checks that the `length_override_m` of an elevator edge is stored.
#[tokio::test]
async fn seed_snapshot_stores_length_override() {
    let pool = fresh_database().await;
    let mut snapshot = test_building();
    edge_mut(&mut snapshot, "lift-2-3").length_override_m = Some(6.5);

    seed::seed_snapshot(&pool, &snapshot).await.unwrap();

    let overrides: Vec<Option<f64>> = sqlx::query_scalar(
        "SELECT edge.length_override_m FROM edge \
         JOIN node AS from_node ON from_node.id = edge.from_node \
         JOIN level ON level.id = from_node.level_id \
         WHERE edge.kind = 'elevator' AND level.ordinal = 2",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(overrides, [Some(6.5)]);
}

/// Checks that a retired QR code is stored with its time and without a node,
/// in the new building.
#[tokio::test]
async fn seed_snapshot_stores_retired_qr_code() {
    let pool = fresh_database().await;
    let snapshot = test_building();

    let building_id = seed::seed_snapshot(&pool, &snapshot).await.unwrap();

    let qr_code: (i64, Option<i64>, Option<String>) = sqlx::query_as(
        "SELECT building_id, node_id, retired_at FROM qr_code WHERE code = 'qr-0e44'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        qr_code,
        (building_id, None, Some("2026-10-01T08:00:00Z".to_owned()))
    );
}

/// Checks that a QR code points to the node its key named: the main entrance.
#[tokio::test]
async fn seed_snapshot_resolves_qr_code_to_node() {
    let pool = fresh_database().await;
    let snapshot = test_building();

    seed::seed_snapshot(&pool, &snapshot).await.unwrap();

    let node: (Option<String>, f64, f64) = sqlx::query_as(
        "SELECT node.label, node.x, node.y FROM qr_code \
         JOIN node ON node.id = qr_code.node_id WHERE qr_code.code = 'qr-7f3a'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(node, (Some("Main entrance".to_owned()), 12.0, 0.0));
}
