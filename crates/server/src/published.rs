//! Reading what visitors see of a building: its latest published plan, and
//! the snapshot assembled from it with the current volatile rows.
//!
//! The plan tables are the draft; only `plan_revision.plan` is read for the
//! plan. Closures, QR codes, items and placements change without a publish,
//! so they are read per request, leaving out the rows that refer to plan
//! objects the published plan does not have (ADR 0010).

use std::collections::HashSet;

use sqlx::SqlitePool;

use core_types::{
    Closure, Item, Key, Placement, Point, QrCode, Snapshot, SnapshotError, Timestamp,
    TimestampError,
};

/// Errors that can occur while reading what visitors see of a building.
#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    /// The database failed.
    #[error("database error")]
    Database(#[from] sqlx::Error),
    /// The stored plan, a JSON column or the assembled snapshot is not valid.
    #[error("invalid published snapshot")]
    Snapshot(#[from] SnapshotError),
    /// A stored time is not a UTC time.
    #[error("invalid time in the database")]
    Time(#[from] TimestampError),
}

/// A QR code as read from its row: `code`, `node_id` and `retired_at`.
type QrCodeRow = (String, Option<i64>, Option<String>);

/// An item as read from its row: `id`, `type`, `title`, `external_id` and
/// `meta`.
type ItemRow = (i64, String, String, Option<String>, String);

/// A placement as read from its row: `item_id`, `rack_id`, `copies`,
/// `valid_from` and `valid_to`.
type PlacementRow = (i64, i64, u32, Option<String>, Option<String>);

/// A closure as read from its row: `id`, `level_id`, `polygon`, `reason`,
/// `valid_from` and `valid_to`.
type ClosureRow = (i64, i64, Option<String>, String, String, String);

/// Returns the current time as the database clock gives it, in UTC.
///
/// # Arguments
///
/// * `pool` - The database.
///
/// # Returns
///
/// The current time, to the second.
///
/// # Errors
///
/// * [`LoadError::Database`] if the database fails.
/// * [`LoadError::Time`] if the database gives a time that is not in the
///   canonical UTC format.
pub async fn current_time(pool: &SqlitePool) -> Result<Timestamp, LoadError> {
    // The database already formats UTC times; the server has no date crate.
    let now: String = sqlx::query_scalar("SELECT strftime('%Y-%m-%dT%H:%M:%SZ', 'now')")
        .fetch_one(pool)
        .await?;
    Ok(Timestamp::parse(&now)?)
}

/// Reads the latest published plan of a building.
///
/// # Arguments
///
/// * `pool` - The database.
/// * `building_id` - The building.
///
/// # Returns
///
/// The `plan` of the published revision with the highest `version`, read
/// with [`Snapshot::from_json`]; `None` when the building does not exist or
/// was never published.
///
/// # Errors
///
/// * [`LoadError::Database`] if the database fails.
/// * [`LoadError::Snapshot`] if the stored plan is not a valid snapshot.
pub async fn load_plan(pool: &SqlitePool, building_id: i64) -> Result<Option<Snapshot>, LoadError> {
    let plan: Option<String> = sqlx::query_scalar(
        "SELECT plan FROM plan_revision WHERE building_id = ? AND status = 'published' \
         ORDER BY version DESC LIMIT 1",
    )
    .bind(building_id)
    .fetch_optional(pool)
    .await?;
    Ok(plan.as_deref().map(Snapshot::from_json).transpose()?)
}

/// Assembles the snapshot of a building that visitors get.
///
/// # Arguments
///
/// * `pool` - The database.
/// * `building_id` - The building.
///
/// # Returns
///
/// The latest published plan ([`load_plan`]) with the current QR codes of
/// the building, the items of its tenant, the placements on its racks and its
/// closures, each list in a fixed order (QR codes by code, the others by
/// database ID), so the same data gives the same snapshot. Left out are a QR
/// code on a node, a placement on a rack and a closure on a level that the
/// plan does not have, and every edge of a closure that the plan does not
/// have. `None` when the building does not exist or was never published.
///
/// # Errors
///
/// * [`LoadError::Database`] if the database fails.
/// * [`LoadError::Snapshot`] if the stored plan or a JSON column is not
///   valid, or the assembled snapshot breaks a rule of
///   [`Snapshot::validate`].
/// * [`LoadError::Time`] if a stored time is not a UTC time.
///
/// # Postconditions
///
/// * A returned snapshot passes [`Snapshot::validate`].
pub async fn load_snapshot(
    pool: &SqlitePool,
    building_id: i64,
) -> Result<Option<Snapshot>, LoadError> {
    let Some(mut snapshot) = load_plan(pool, building_id).await? else {
        return Ok(None);
    };
    snapshot.qr_codes = load_qr_codes(pool, building_id, &snapshot).await?;
    snapshot.items = load_items(pool, building_id).await?;
    snapshot.placements = load_placements(pool, building_id, &snapshot).await?;
    snapshot.closures = load_closures(pool, building_id, &snapshot).await?;
    snapshot.validate()?;
    Ok(Some(snapshot))
}

/// Reads the QR codes of a building whose node, if any, is in the plan.
///
/// # Arguments
///
/// * `pool` - The database.
/// * `building_id` - The building.
/// * `plan` - Its published plan.
///
/// # Returns
///
/// The QR codes by code, also retired and unassigned ones.
///
/// # Errors
///
/// * [`LoadError::Database`] if the database fails.
/// * [`LoadError::Time`] if a `retired_at` is not a UTC time.
async fn load_qr_codes(
    pool: &SqlitePool,
    building_id: i64,
    plan: &Snapshot,
) -> Result<Vec<QrCode>, LoadError> {
    let nodes = keys(plan.nodes.iter().map(|node| &node.key));
    let rows: Vec<QrCodeRow> = sqlx::query_as(
        "SELECT code, node_id, retired_at FROM qr_code WHERE building_id = ? ORDER BY code",
    )
    .bind(building_id)
    .fetch_all(pool)
    .await?;
    let mut qr_codes = Vec::new();
    for (code, node_id, retired_at) in rows {
        if node_id.is_some_and(|node_id| !nodes.contains(&node_id)) {
            continue;
        }
        qr_codes.push(QrCode {
            code,
            node: node_id.map(key),
            retired_at: optional_time(retired_at)?,
        });
    }
    Ok(qr_codes)
}

/// Reads the items of the tenant that owns a building.
///
/// # Arguments
///
/// * `pool` - The database.
/// * `building_id` - The building.
///
/// # Returns
///
/// The items by database ID.
///
/// # Errors
///
/// * [`LoadError::Database`] if the database fails.
/// * [`LoadError::Snapshot`] if a `meta` is not a JSON object.
async fn load_items(pool: &SqlitePool, building_id: i64) -> Result<Vec<Item>, LoadError> {
    // shortcut: every item of the tenant is always in the snapshot, which
    // grows with the catalogue; upgrade when the sync of a large catalogue
    // exists (roadmap, open questions: "How big is the catalogue?").
    let rows: Vec<ItemRow> = sqlx::query_as(
        "SELECT item.id, item.type, item.title, item.external_id, item.meta FROM item \
         JOIN building ON building.tenant_id = item.tenant_id \
         WHERE building.id = ? ORDER BY item.id",
    )
    .bind(building_id)
    .fetch_all(pool)
    .await?;
    let mut items = Vec::new();
    for (id, item_type, title, external_id, meta) in rows {
        items.push(Item {
            key: key(id),
            item_type,
            title,
            external_id,
            meta: serde_json::from_str(&meta).map_err(SnapshotError::from)?,
        });
    }
    Ok(items)
}

/// Reads the placements on the racks of a building that are in the plan.
///
/// # Arguments
///
/// * `pool` - The database.
/// * `building_id` - The building.
/// * `plan` - Its published plan.
///
/// # Returns
///
/// The placements by database ID.
///
/// # Errors
///
/// * [`LoadError::Database`] if the database fails.
/// * [`LoadError::Time`] if a `valid_from` or `valid_to` is not a UTC time.
async fn load_placements(
    pool: &SqlitePool,
    building_id: i64,
    plan: &Snapshot,
) -> Result<Vec<Placement>, LoadError> {
    let racks = keys(plan.racks.iter().map(|rack| &rack.key));
    let rows: Vec<PlacementRow> = sqlx::query_as(
        "SELECT placement.item_id, placement.rack_id, placement.copies, \
         placement.valid_from, placement.valid_to FROM placement \
         JOIN rack ON rack.id = placement.rack_id JOIN level ON level.id = rack.level_id \
         WHERE level.building_id = ? ORDER BY placement.id",
    )
    .bind(building_id)
    .fetch_all(pool)
    .await?;
    let mut placements = Vec::new();
    for (item_id, rack_id, copies, valid_from, valid_to) in rows {
        if !racks.contains(&rack_id) {
            continue;
        }
        placements.push(Placement {
            item: key(item_id),
            rack: key(rack_id),
            copies,
            valid_from: optional_time(valid_from)?,
            valid_to: optional_time(valid_to)?,
        });
    }
    Ok(placements)
}

/// Reads the closures on the levels of a building that are in the plan.
///
/// # Arguments
///
/// * `pool` - The database.
/// * `building_id` - The building.
/// * `plan` - Its published plan.
///
/// # Returns
///
/// The closures by database ID, each with the edges it lists that are in
/// the plan, by database ID.
///
/// # Errors
///
/// * [`LoadError::Database`] if the database fails.
/// * [`LoadError::Snapshot`] if a `polygon` is not a list of points.
/// * [`LoadError::Time`] if a `valid_from` or `valid_to` is not a UTC time.
async fn load_closures(
    pool: &SqlitePool,
    building_id: i64,
    plan: &Snapshot,
) -> Result<Vec<Closure>, LoadError> {
    let levels = keys(plan.levels.iter().map(|level| &level.key));
    let edges = keys(plan.edges.iter().map(|edge| &edge.key));
    let rows: Vec<ClosureRow> = sqlx::query_as(
        "SELECT closure.id, closure.level_id, closure.polygon, closure.reason, \
         closure.valid_from, closure.valid_to FROM closure \
         JOIN level ON level.id = closure.level_id \
         WHERE level.building_id = ? ORDER BY closure.id",
    )
    .bind(building_id)
    .fetch_all(pool)
    .await?;
    let closure_edges: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT closure_edge.closure_id, closure_edge.edge_id FROM closure_edge \
         JOIN closure ON closure.id = closure_edge.closure_id \
         JOIN level ON level.id = closure.level_id \
         WHERE level.building_id = ? ORDER BY closure_edge.closure_id, closure_edge.edge_id",
    )
    .bind(building_id)
    .fetch_all(pool)
    .await?;
    let mut closures = Vec::new();
    for (id, level_id, polygon, reason, valid_from, valid_to) in rows {
        if !levels.contains(&level_id) {
            continue;
        }
        let polygon: Option<Vec<Point>> = polygon
            .as_deref()
            .map(serde_json::from_str)
            .transpose()
            .map_err(SnapshotError::from)?;
        closures.push(Closure {
            key: key(id),
            level: key(level_id),
            edges: closure_edges
                .iter()
                .filter(|(closure_id, edge_id)| *closure_id == id && edges.contains(edge_id))
                .map(|(_, edge_id)| key(*edge_id))
                .collect(),
            polygon,
            reason,
            valid_from: Timestamp::parse(&valid_from)?,
            valid_to: Timestamp::parse(&valid_to)?,
        });
    }
    Ok(closures)
}

/// Returns the database IDs that a list of plan keys stands for.
///
/// # Arguments
///
/// * `plan_keys` - Keys of the published plan, database IDs as text.
///
/// # Returns
///
/// The IDs; a key that is not a number stands for no row and is left out.
fn keys<'a, T: 'a>(plan_keys: impl Iterator<Item = &'a Key<T>>) -> HashSet<i64> {
    plan_keys
        .filter_map(|plan_key| plan_key.as_str().parse().ok())
        .collect()
}

/// Returns the key of a row in the snapshot: its database ID as text.
///
/// # Arguments
///
/// * `id` - The database ID.
///
/// # Returns
///
/// The key.
fn key<T>(id: i64) -> Key<T> {
    Key::new(id.to_string())
}

/// Reads a time column that may be `NULL`.
///
/// # Arguments
///
/// * `text` - The value of the column.
///
/// # Returns
///
/// The time, or `None` for `NULL`.
///
/// # Errors
///
/// * [`TimestampError`] if `text` is not a UTC time.
fn optional_time(text: Option<String>) -> Result<Option<Timestamp>, TimestampError> {
    text.as_deref().map(Timestamp::parse).transpose()
}
