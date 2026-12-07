//! Lookups of database IDs and of the published plan in the seeded test
//! building.

#![allow(clippy::unwrap_used)]

use sqlx::SqlitePool;

use core_types::Snapshot;

/// Returns the ID of the item with the given title.
///
/// # Arguments
///
/// * `pool` - The database.
/// * `title` - The title of the item, such as `Dune`.
///
/// # Returns
///
/// The ID of the item.
pub async fn item_id(pool: &SqlitePool, title: &str) -> i64 {
    sqlx::query_scalar("SELECT id FROM item WHERE title = ?")
        .bind(title)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Returns the ID of the level with the given ordinal.
///
/// # Arguments
///
/// * `pool` - The database.
/// * `ordinal` - The ordinal of the level, such as `3.0`.
///
/// # Returns
///
/// The ID of the level.
pub async fn level_id(pool: &SqlitePool, ordinal: f64) -> i64 {
    sqlx::query_scalar("SELECT id FROM level WHERE ordinal = ?")
        .bind(ordinal)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Returns the ID of the node at a position on a level.
///
/// # Arguments
///
/// * `pool` - The database.
/// * `ordinal` - The ordinal of the level.
/// * `x` - The x of the node, in metres.
/// * `y` - The y of the node, in metres.
///
/// # Returns
///
/// The ID of the node.
pub async fn node_id_at(pool: &SqlitePool, ordinal: f64, x: f64, y: f64) -> i64 {
    sqlx::query_scalar(
        "SELECT node.id FROM node JOIN level ON level.id = node.level_id \
         WHERE level.ordinal = ? AND node.x = ? AND node.y = ?",
    )
    .bind(ordinal)
    .bind(x)
    .bind(y)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Returns the ID of the node a QR code points to.
///
/// # Arguments
///
/// * `pool` - The database.
/// * `code` - The code on the sticker.
///
/// # Returns
///
/// The ID of the node.
pub async fn qr_node_id(pool: &SqlitePool, code: &str) -> i64 {
    sqlx::query_scalar("SELECT node_id FROM qr_code WHERE code = ?")
        .bind(code)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Returns the ID of the access node of a rack with one access point.
///
/// # Arguments
///
/// * `pool` - The database.
/// * `code` - The code of the rack; unique in the test building.
///
/// # Returns
///
/// The ID of the node.
pub async fn access_node_id(pool: &SqlitePool, code: &str) -> i64 {
    sqlx::query_scalar(
        "SELECT rack_access.node_id FROM rack_access \
         JOIN rack ON rack.id = rack_access.rack_id WHERE rack.code = ?",
    )
    .bind(code)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Returns the ID of the rack with the given code.
///
/// # Arguments
///
/// * `pool` - The database.
/// * `code` - The code of the rack; unique in the test building.
///
/// # Returns
///
/// The ID of the rack.
pub async fn rack_id(pool: &SqlitePool, code: &str) -> i64 {
    sqlx::query_scalar("SELECT id FROM rack WHERE code = ?")
        .bind(code)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Returns the ID of the fixture closure `f4-works`, the only closure.
///
/// # Arguments
///
/// * `pool` - The database.
///
/// # Returns
///
/// The ID of the closure.
pub async fn f4_works_id(pool: &SqlitePool) -> i64 {
    sqlx::query_scalar("SELECT id FROM closure WHERE reason = 'Works on floor 4'")
        .fetch_one(pool)
        .await
        .unwrap()
}
/// Returns the ID of the edge between two nodes, in either direction.
///
/// # Arguments
///
/// * `pool` - The database.
/// * `node_a` - One end.
/// * `node_b` - The other end.
///
/// # Returns
///
/// The ID of the edge.
pub async fn edge_id_between(pool: &SqlitePool, node_a: i64, node_b: i64) -> i64 {
    sqlx::query_scalar(
        "SELECT id FROM edge WHERE (from_node = ?1 AND to_node = ?2) \
         OR (from_node = ?2 AND to_node = ?1)",
    )
    .bind(node_a)
    .bind(node_b)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Reads the published plan of a building.
///
/// # Arguments
///
/// * `pool` - The database.
/// * `building_id` - The building.
///
/// # Returns
///
/// The `plan` of its latest published revision.
pub async fn published_plan(pool: &SqlitePool, building_id: i64) -> Snapshot {
    let plan: String = sqlx::query_scalar(
        "SELECT plan FROM plan_revision WHERE building_id = ? AND status = 'published' \
         ORDER BY version DESC LIMIT 1",
    )
    .bind(building_id)
    .fetch_one(pool)
    .await
    .unwrap();
    Snapshot::from_json(&plan).unwrap()
}
