//! Rows added to the seeded test building: draft-only rows, QR codes,
//! closures and published plans.

#![allow(clippy::unwrap_used)]

use sqlx::SqlitePool;

use core_types::Snapshot;

use super::lookups::level_id;
use super::{FAR_FUTURE, LONG_AGO};

/// Adds a rack to the plan tables only, after the publish: a draft-only rack.
///
/// # Arguments
///
/// * `pool` - The database.
/// * `ordinal` - The ordinal of its level.
/// * `code` - The code of the new rack, such as `X01`.
///
/// # Returns
///
/// The ID of the new rack.
pub async fn insert_draft_rack(pool: &SqlitePool, ordinal: f64, code: &str) -> i64 {
    let level_id = level_id(pool, ordinal).await;
    sqlx::query_scalar(
        "INSERT INTO rack (level_id, code, kind, x, y, width_m, depth_m) \
         VALUES (?, ?, 'rack', 15, 15, 1, 0.5) RETURNING id",
    )
    .bind(level_id)
    .bind(code)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Adds a node to the plan tables only, after the publish: a draft-only node.
///
/// # Arguments
///
/// * `pool` - The database.
/// * `ordinal` - The ordinal of its level.
///
/// # Returns
///
/// The ID of the new junction.
pub async fn insert_draft_node(pool: &SqlitePool, ordinal: f64) -> i64 {
    let level_id = level_id(pool, ordinal).await;
    sqlx::query_scalar(
        "INSERT INTO node (level_id, x, y, kind) VALUES (?, 15, 15, 'junction') RETURNING id",
    )
    .bind(level_id)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Places an item on a rack, as staff do without a publish.
///
/// # Arguments
///
/// * `pool` - The database.
/// * `item_id` - The item.
/// * `rack_id` - The rack.
/// * `window` - `valid_from` and `valid_to` in UTC for a temporary
///   placement, `None` for a permanent one.
pub async fn insert_placement(
    pool: &SqlitePool,
    item_id: i64,
    rack_id: i64,
    window: Option<(&str, &str)>,
) {
    sqlx::query(
        "INSERT INTO placement (item_id, rack_id, valid_from, valid_to) VALUES (?, ?, ?, ?)",
    )
    .bind(item_id)
    .bind(rack_id)
    .bind(window.map(|(from, _)| from))
    .bind(window.map(|(_, to)| to))
    .execute(pool)
    .await
    .unwrap();
}

/// Assigns a new QR code to a node, as staff do without a publish.
///
/// # Arguments
///
/// * `pool` - The database.
/// * `building_id` - The building the sticker hangs in.
/// * `code` - The new code.
/// * `node_id` - The node it points to.
pub async fn insert_qr_code(pool: &SqlitePool, building_id: i64, code: &str, node_id: i64) {
    sqlx::query("INSERT INTO qr_code (code, building_id, node_id) VALUES (?, ?, ?)")
        .bind(code)
        .bind(building_id)
        .bind(node_id)
        .execute(pool)
        .await
        .unwrap();
}

/// Adds a closure of one level without edges, as staff do without a publish.
///
/// # Arguments
///
/// * `pool` - The database.
/// * `level_id` - The level of the closure.
/// * `reason` - Why it is closed.
pub async fn insert_closure(pool: &SqlitePool, level_id: i64, reason: &str) {
    sqlx::query("INSERT INTO closure (level_id, reason, valid_from, valid_to) VALUES (?, ?, ?, ?)")
        .bind(level_id)
        .bind(reason)
        .bind(LONG_AGO)
        .bind(FAR_FUTURE)
        .execute(pool)
        .await
        .unwrap();
}

/// Adds an edge to a closure.
///
/// # Arguments
///
/// * `pool` - The database.
/// * `closure_id` - The closure.
/// * `edge_id` - The edge it now blocks too.
pub async fn insert_closure_edge(pool: &SqlitePool, closure_id: i64, edge_id: i64) {
    sqlx::query("INSERT INTO closure_edge (closure_id, edge_id) VALUES (?, ?)")
        .bind(closure_id)
        .bind(edge_id)
        .execute(pool)
        .await
        .unwrap();
}
/// Stores a plan as a new published revision, as a publish does.
///
/// # Arguments
///
/// * `pool` - The database.
/// * `building_id` - The building.
/// * `plan` - The plan part of the snapshot; its `building.plan_version` is
///   the new version.
pub async fn publish_plan(pool: &SqlitePool, building_id: i64, plan: &Snapshot) {
    sqlx::query(
        "INSERT INTO plan_revision (building_id, version, status, author, published_at, plan) \
         VALUES (?, ?, 'published', 'test', '2026-12-07T12:00:00Z', ?)",
    )
    .bind(building_id)
    .bind(i64::from(plan.building.plan_version))
    .bind(serde_json::to_string(plan).unwrap())
    .execute(pool)
    .await
    .unwrap();
}
