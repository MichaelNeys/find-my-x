//! Helpers shared by the tests of the API handlers: the seeded test building,
//! requests through the router, lookups of database IDs, draft-only rows and
//! a log capture.
//!
//! Every helper uses an in-memory database; keys in the served snapshot are
//! database IDs as text (`docs/architecture.md`, "Snapshot format").

#![allow(clippy::unwrap_used)]

use std::io::{self, Write};
use std::sync::{Arc, Mutex};

use axum::body::{self, Body, Bytes};
use axum::http::{HeaderMap, Request, StatusCode};
use serde_json::Value;
use sqlx::SqlitePool;
use tower::ServiceExt;
use tracing_subscriber::fmt::MakeWriter;

use core_types::Snapshot;
use server::{database, seed};

use super::router;

/// The hand-made test building, embedded at compile time.
const TEST_BUILDING: &str = include_str!("../../../../fixtures/test-building.json");

/// Start of the fixture closure `f4-works`, in UTC; inside its window.
pub const F4_WORKS_FROM: &str = "2027-01-04T07:00:00Z";

/// A moment long before any request, in UTC.
pub const LONG_AGO: &str = "2000-01-01T00:00:00Z";

/// A moment shortly after [`LONG_AGO`], in UTC; still long before any request.
pub const SHORTLY_AFTER_LONG_AGO: &str = "2000-01-02T00:00:00Z";

/// A moment long after any request, in UTC.
pub const FAR_FUTURE: &str = "2999-12-31T23:59:59Z";

/// Largest body read from a response, in bytes.
const MAX_BODY_BYTES: usize = 16 * 1024 * 1024;

/// What the router answered to one request.
#[derive(Debug)]
pub struct TestResponse {
    /// The status code.
    pub status: StatusCode,
    /// The response headers.
    pub headers: HeaderMap,
    /// The whole body.
    pub body: Bytes,
}

impl TestResponse {
    /// Reads the body as JSON.
    ///
    /// # Returns
    ///
    /// The JSON value of the body.
    ///
    /// # Panics
    ///
    /// Panics if the body is not JSON.
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap()
    }

    /// Reads the body as text.
    ///
    /// # Returns
    ///
    /// The body, with invalid UTF-8 replaced.
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    /// Returns the `ETag` header of the response.
    ///
    /// # Returns
    ///
    /// The value of the header.
    ///
    /// # Panics
    ///
    /// Panics if the response has no `ETag` header or it is not text.
    pub fn etag(&self) -> String {
        self.headers
            .get("etag")
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned()
    }
}

/// Opens a fresh in-memory database with the test building seeded and published.
///
/// # Returns
///
/// The database and the ID of the building.
pub async fn seeded_database() -> (SqlitePool, i64) {
    let pool = database::connect("sqlite::memory:").await.unwrap();
    let snapshot = Snapshot::from_json(TEST_BUILDING).unwrap();
    let building_id = seed::seed_snapshot(&pool, &snapshot).await.unwrap();
    (pool, building_id)
}

/// Sends one request through the router of the API.
///
/// # Arguments
///
/// * `pool` - The database the router uses.
/// * `request` - The request.
///
/// # Returns
///
/// The response with its whole body.
pub async fn send(pool: &SqlitePool, request: Request<Body>) -> TestResponse {
    let response = router(pool.clone()).oneshot(request).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let body = body::to_bytes(response.into_body(), MAX_BODY_BYTES)
        .await
        .unwrap();
    TestResponse {
        status,
        headers,
        body,
    }
}

/// Sends a `GET` request without headers through the router of the API.
///
/// # Arguments
///
/// * `pool` - The database the router uses.
/// * `uri` - The path and query, such as `/api/buildings/1`.
///
/// # Returns
///
/// The response with its whole body.
pub async fn get(pool: &SqlitePool, uri: &str) -> TestResponse {
    send(pool, Request::get(uri).body(Body::empty()).unwrap()).await
}

/// Adds a building to the demo tenant that was never published.
///
/// # Arguments
///
/// * `pool` - A database with the test building seeded.
///
/// # Returns
///
/// The ID of the new building; it has no `plan_revision`.
pub async fn unpublished_building(pool: &SqlitePool) -> i64 {
    sqlx::query_scalar(
        "INSERT INTO building (tenant_id, name, timezone) \
         SELECT id, 'Draft library', 'Europe/Brussels' FROM tenant RETURNING id",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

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

/// Log output written while a test runs, for checks on log levels.
#[derive(Debug, Clone, Default)]
pub struct LogCapture {
    /// Everything written so far.
    buffer: Arc<Mutex<Vec<u8>>>,
}

impl LogCapture {
    /// Returns the log output written so far.
    ///
    /// # Returns
    ///
    /// The text, one event per line, without colours.
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.buffer.lock().unwrap()).into_owned()
    }

    /// Captures the log events of this thread until the guard is dropped.
    ///
    /// The tests run on Tokio's current-thread runtime, so the handler runs
    /// on the same thread and its events are captured.
    ///
    /// # Returns
    ///
    /// The guard that keeps the capture active.
    pub fn start(&self) -> tracing::subscriber::DefaultGuard {
        let subscriber = tracing_subscriber::fmt()
            .with_writer(self.clone())
            .with_ansi(false)
            .with_max_level(tracing::Level::TRACE)
            .finish();
        tracing::subscriber::set_default(subscriber)
    }
}

impl Write for LogCapture {
    /// Appends the bytes to the captured output.
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.buffer.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    /// Does nothing; the output is in memory.
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for LogCapture {
    type Writer = LogCapture;

    /// Returns a writer to the same captured output.
    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}
