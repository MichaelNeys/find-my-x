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

mod inserts;
mod lookups;

pub use self::inserts::{
    insert_closure, insert_closure_edge, insert_draft_node, insert_draft_rack, insert_placement,
    insert_qr_code, publish_plan,
};
pub use self::lookups::{
    access_node_id, edge_id_between, f4_works_id, item_id, level_id, node_id_at, published_plan,
    qr_node_id, rack_id,
};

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
