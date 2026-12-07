//! The snapshot endpoint: everything the PWA needs to route offline.
//!
//! The snapshot is assembled per request from the latest published plan and
//! the current closures, QR codes, items and placements; its `ETag` is a hash
//! of the whole body (ADR 0010, `docs/architecture.md`, "Offline operation").

use std::hash::{DefaultHasher, Hasher};

use axum::extract::{Path, State};
use axum::http::header::{CONTENT_TYPE, ETAG, IF_NONE_MATCH};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use sqlx::SqlitePool;

use super::error::{ApiError, error_chain};
use super::published_snapshot;

/// Media type of the snapshot body.
const JSON_CONTENT_TYPE: &str = "application/json";

/// Prefix of a weak entity tag, which `If-None-Match` compares like a strong one.
const WEAK_PREFIX: &str = "W/";

/// The `If-None-Match` value that matches any entity tag.
const ANY_ETAG: &str = "*";

/// Returns the snapshot of a building, or `304` when the client has it.
///
/// Route: `GET /api/buildings/{id}/snapshot`, with an optional
/// `If-None-Match` header.
///
/// # Arguments
///
/// * `pool` - The database.
/// * `building_id` - The `{id}` of the path.
/// * `headers` - The request headers, with `If-None-Match` if any.
///
/// # Returns
///
/// * `200 OK` with the [`Snapshot`](core_types::Snapshot) as JSON and an
///   `ETag` header: the latest published plan of the building, with the
///   current closures, QR codes, items and placements of the building. Rows
///   that refer to an object the published plan does not have are left out: a
///   placement on such a rack, a QR code on such a node, a closure on such a
///   level, and of the other closures every edge the plan does not have. The
///   same data gives the same body and `ETag`.
/// * `304 Not Modified` without a body when `If-None-Match` matches the
///   `ETag` of the snapshot.
/// * `404 Not Found` when the building does not exist or was never published.
/// * `500 Internal Server Error` when the database fails, without internal
///   details in the body.
pub async fn snapshot(
    State(pool): State<SqlitePool>,
    Path(building_id): Path<i64>,
    headers: HeaderMap,
) -> Response {
    let snapshot = match published_snapshot(&pool, building_id).await {
        Ok(snapshot) => snapshot,
        Err(error) => return error.into_response(),
    };
    let body = match serde_json::to_vec(&snapshot) {
        Ok(body) => body,
        Err(error) => return ApiError::Internal(error_chain(&error)).into_response(),
    };
    let etag = etag_of(&body);
    if matches_etag(&headers, &etag) {
        return (StatusCode::NOT_MODIFIED, [(ETAG, etag)]).into_response();
    }
    (
        [(CONTENT_TYPE, JSON_CONTENT_TYPE.to_owned()), (ETAG, etag)],
        body,
    )
        .into_response()
}

/// Returns the entity tag of a snapshot body.
///
/// # Arguments
///
/// * `body` - The exact bytes that are sent, uncompressed.
///
/// # Returns
///
/// A strong entity tag: a hash of `body` in hexadecimal, in double quotes.
fn etag_of(body: &[u8]) -> String {
    // shortcut: `DefaultHasher` is stable within one Rust version but may
    // change with a new one, which costs every client one re-download; use a
    // stable hash such as SHA-256 if that ever matters (needs a dependency).
    let mut hasher = DefaultHasher::new();
    hasher.write(body);
    format!("\"{:016x}\"", hasher.finish())
}

/// Returns whether the `If-None-Match` header of a request matches an entity tag.
///
/// # Arguments
///
/// * `headers` - The request headers.
/// * `etag` - The entity tag of the current snapshot.
///
/// # Returns
///
/// `true` when `If-None-Match` is `*` or lists `etag`, also as a weak tag.
fn matches_etag(headers: &HeaderMap, etag: &str) -> bool {
    headers
        .get_all(IF_NONE_MATCH)
        .iter()
        // An unreadable value counts as no match; that only costs a full re-download.
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .map(str::trim)
        .any(|tag| tag == ANY_ETAG || tag.strip_prefix(WEAK_PREFIX).unwrap_or(tag) == etag)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use sqlx::SqlitePool;

    use core_types::{Key, Snapshot};

    use crate::api::test_support::{
        TestResponse, edge_id_between, f4_works_id, get, insert_closure, insert_closure_edge,
        insert_draft_node, insert_draft_rack, insert_placement, insert_qr_code, item_id, level_id,
        node_id_at, publish_plan, published_plan, rack_id, seeded_database, send,
        unpublished_building,
    };

    /// Requests the snapshot of a building.
    ///
    /// # Arguments
    ///
    /// * `pool` - The database.
    /// * `building_id` - The building.
    ///
    /// # Returns
    ///
    /// The response.
    async fn get_snapshot(pool: &SqlitePool, building_id: i64) -> TestResponse {
        get(pool, &format!("/api/buildings/{building_id}/snapshot")).await
    }

    /// Requests the snapshot of a building with an `If-None-Match` header.
    ///
    /// # Arguments
    ///
    /// * `pool` - The database.
    /// * `building_id` - The building.
    /// * `etag` - The value of `If-None-Match`.
    ///
    /// # Returns
    ///
    /// The response.
    async fn get_snapshot_if_none_match(
        pool: &SqlitePool,
        building_id: i64,
        etag: &str,
    ) -> TestResponse {
        let request = Request::get(format!("/api/buildings/{building_id}/snapshot"))
            .header("if-none-match", etag)
            .body(Body::empty())
            .unwrap();
        send(pool, request).await
    }

    /// Reads the served snapshot from a response.
    ///
    /// # Arguments
    ///
    /// * `response` - A `200 OK` response of the snapshot endpoint.
    ///
    /// # Returns
    ///
    /// The snapshot, read and checked with [`Snapshot::from_json`].
    fn served(response: &TestResponse) -> Snapshot {
        assert_eq!(response.status, StatusCode::OK, "{}", response.text());
        Snapshot::from_json(&response.text()).unwrap()
    }

    /// Checks that the seeded test building is served whole: the published
    /// plan with its QR codes, items, placements and closures.
    #[tokio::test]
    async fn snapshot_returns_published_plan_with_volatile_rows() {
        let (pool, building_id) = seeded_database().await;

        let response = get_snapshot(&pool, building_id).await;

        let snapshot = served(&response);
        let counts = [
            snapshot.levels.len(),
            snapshot.racks.len(),
            snapshot.nodes.len(),
            snapshot.edges.len(),
            snapshot.route_profiles.len(),
            snapshot.qr_codes.len(),
            snapshot.items.len(),
            snapshot.placements.len(),
            snapshot.closures.len(),
        ];
        assert_eq!(
            (snapshot.building.plan_version, counts),
            (1, [4, 14, 33, 35, 3, 5, 6, 8, 1])
        );
    }

    /// Checks that two requests for the same data give the same `ETag`.
    #[tokio::test]
    async fn snapshot_returns_same_etag_for_same_data() {
        let (pool, building_id) = seeded_database().await;
        let first = get_snapshot(&pool, building_id).await;

        let second = get_snapshot(&pool, building_id).await;

        assert_eq!(second.etag(), first.etag());
    }

    /// Checks that a matching `If-None-Match` gives `304 Not Modified` without a body.
    #[tokio::test]
    async fn snapshot_returns_not_modified_for_matching_etag() {
        let (pool, building_id) = seeded_database().await;
        let etag = get_snapshot(&pool, building_id).await.etag();

        let response = get_snapshot_if_none_match(&pool, building_id, &etag).await;

        assert_eq!(
            (response.status, response.body.is_empty()),
            (StatusCode::NOT_MODIFIED, true)
        );
    }

    /// Checks that a stale `If-None-Match` gives the whole snapshot.
    #[tokio::test]
    async fn snapshot_returns_snapshot_for_stale_etag() {
        let (pool, building_id) = seeded_database().await;

        let response = get_snapshot_if_none_match(&pool, building_id, "\"stale\"").await;

        assert_eq!(served(&response).building.plan_version, 1);
    }

    /// Checks that a new closure changes the `ETag` without a publish.
    #[tokio::test]
    async fn snapshot_changes_etag_after_closure() {
        let (pool, building_id) = seeded_database().await;
        let before = get_snapshot(&pool, building_id).await.etag();
        let floor_3 = level_id(&pool, 3.0).await;
        insert_closure(&pool, floor_3, "Inventory").await;

        let response = get_snapshot(&pool, building_id).await;

        assert_ne!(response.etag(), before);
    }

    /// Checks that a new placement changes the `ETag` without a publish.
    #[tokio::test]
    async fn snapshot_changes_etag_after_placement() {
        let (pool, building_id) = seeded_database().await;
        let before = get_snapshot(&pool, building_id).await.etag();
        let dune = item_id(&pool, "Dune").await;
        let k02 = rack_id(&pool, "K02").await;
        insert_placement(&pool, dune, k02, None).await;

        let response = get_snapshot(&pool, building_id).await;

        assert_ne!(response.etag(), before);
    }

    /// Checks that a new QR code changes the `ETag` without a publish.
    #[tokio::test]
    async fn snapshot_changes_etag_after_qr_code() {
        let (pool, building_id) = seeded_database().await;
        let before = get_snapshot(&pool, building_id).await.etag();
        let f4_east = node_id_at(&pool, 4.0, 22.0, 3.0).await;
        insert_qr_code(&pool, building_id, "qr-test-f4-east", f4_east).await;

        let response = get_snapshot(&pool, building_id).await;

        assert_ne!(response.etag(), before);
    }

    /// Checks that a new publish changes the `ETag`.
    #[tokio::test]
    async fn snapshot_changes_etag_after_publish() {
        let (pool, building_id) = seeded_database().await;
        let before = get_snapshot(&pool, building_id).await.etag();
        let mut plan = published_plan(&pool, building_id).await;
        plan.building.plan_version = 2;
        publish_plan(&pool, building_id, &plan).await;

        let response = get_snapshot(&pool, building_id).await;

        assert_ne!(response.etag(), before);
    }

    /// Checks that the latest published plan is served, not an older one.
    #[tokio::test]
    async fn snapshot_serves_latest_published_plan() {
        let (pool, building_id) = seeded_database().await;
        let mut plan = published_plan(&pool, building_id).await;
        plan.building.plan_version = 2;
        publish_plan(&pool, building_id, &plan).await;

        let response = get_snapshot(&pool, building_id).await;

        assert_eq!(served(&response).building.plan_version, 2);
    }

    /// Checks that a rack added to the plan tables after the publish is not
    /// served: the plan tables are the draft (ADR 0010).
    #[tokio::test]
    async fn snapshot_leaves_out_draft_rack() {
        let (pool, building_id) = seeded_database().await;
        insert_draft_rack(&pool, 3.0, "X01").await;

        let response = get_snapshot(&pool, building_id).await;

        let snapshot = served(&response);
        assert!(snapshot.racks.iter().all(|rack| rack.code != "X01"));
    }

    /// Checks that a placement on a rack that is only in the draft is left out (ADR 0010).
    #[tokio::test]
    async fn snapshot_leaves_out_placement_on_draft_rack() {
        let (pool, building_id) = seeded_database().await;
        let dune = item_id(&pool, "Dune").await;
        let x01 = insert_draft_rack(&pool, 3.0, "X01").await;
        insert_placement(&pool, dune, x01, None).await;

        let response = get_snapshot(&pool, building_id).await;

        let snapshot = served(&response);
        let x01 = Key::new(x01.to_string());
        assert!(
            snapshot
                .placements
                .iter()
                .all(|placement| placement.rack != x01)
        );
    }

    /// Checks that a QR code on a node that is only in the draft is left out (ADR 0010).
    #[tokio::test]
    async fn snapshot_leaves_out_qr_code_on_draft_node() {
        let (pool, building_id) = seeded_database().await;
        let node = insert_draft_node(&pool, 3.0).await;
        insert_qr_code(&pool, building_id, "qr-test-draft", node).await;

        let response = get_snapshot(&pool, building_id).await;

        let snapshot = served(&response);
        assert!(
            snapshot
                .qr_codes
                .iter()
                .all(|qr| qr.code != "qr-test-draft")
        );
    }

    /// Checks that a closure on a level that is only in the draft is left out (ADR 0010).
    #[tokio::test]
    async fn snapshot_leaves_out_closure_on_draft_level() {
        let (pool, building_id) = seeded_database().await;
        let floor_5: i64 = sqlx::query_scalar(
            "INSERT INTO level (building_id, ordinal, name, elevation_m, outline) \
             VALUES (?, 5, 'Floor 5', 17.5, '[]') RETURNING id",
        )
        .bind(building_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        insert_closure(&pool, floor_5, "Draft floor works").await;

        let response = get_snapshot(&pool, building_id).await;

        let snapshot = served(&response);
        assert!(
            snapshot
                .closures
                .iter()
                .all(|closure| closure.reason != "Draft floor works")
        );
    }

    /// Checks that a closure lists only the edges of the published plan: an
    /// edge only in the draft is left out of `f4-works` (ADR 0010).
    #[tokio::test]
    async fn snapshot_lists_only_published_edges_of_closure() {
        let (pool, building_id) = seeded_database().await;
        let f4_west = node_id_at(&pool, 4.0, 2.0, 3.0).await;
        let f4_m_head = node_id_at(&pool, 4.0, 8.0, 3.0).await;
        let f4_east = node_id_at(&pool, 4.0, 22.0, 3.0).await;
        let f4_m_east = edge_id_between(&pool, f4_m_head, f4_east).await;
        let draft_edge: i64 = sqlx::query_scalar(
            "INSERT INTO edge (from_node, to_node, kind, length_m, width_m) \
             VALUES (?, ?, 'corridor', 20, 2) RETURNING id",
        )
        .bind(f4_west)
        .bind(f4_east)
        .fetch_one(&pool)
        .await
        .unwrap();
        let f4_works = f4_works_id(&pool).await;
        insert_closure_edge(&pool, f4_works, draft_edge).await;

        let response = get_snapshot(&pool, building_id).await;

        let snapshot = served(&response);
        let edges: Vec<&str> = snapshot.closures[0]
            .edges
            .iter()
            .map(|edge| edge.as_str())
            .collect();
        assert_eq!(edges, [f4_m_east.to_string()]);
    }

    /// Checks that the snapshot of an unknown building gives `404 Not Found`.
    #[tokio::test]
    async fn snapshot_rejects_unknown_building() {
        let (pool, building_id) = seeded_database().await;

        let response = get_snapshot(&pool, building_id + 1).await;

        assert_eq!(response.status, StatusCode::NOT_FOUND);
    }

    /// Checks that a building that was never published has no snapshot (ADR 0010).
    #[tokio::test]
    async fn snapshot_rejects_unpublished_building() {
        let (pool, _) = seeded_database().await;
        let building_id = unpublished_building(&pool).await;

        let response = get_snapshot(&pool, building_id).await;

        assert_eq!(response.status, StatusCode::NOT_FOUND);
    }
}
