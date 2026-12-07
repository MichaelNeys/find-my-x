//! The route endpoint: a route to an item, computed on the server with the
//! same `routing` code as the PWA, with its directions.
//!
//! See `docs/architecture.md` ("Requesting a route") and `docs/routing.md`.
//! The router works on the same assembled snapshot the snapshot endpoint
//! serves (ADR 0010).

use axum::Json;
use axum::extract::rejection::QueryRejection;
use axum::extract::{Path, Query, State};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use sqlx::SqlitePool;

use core_types::{Key, Ordinal, Timestamp};
use server::published;
use server::route::{GraphCache, RouteError, RouteResponse, Start, route_to_item};

use super::error::{ApiError, error_chain};
use super::{AppState, published_snapshot};

/// The query string of a route request, as sent.
#[derive(Debug, Deserialize)]
pub struct RouteQuery {
    /// The code of a scanned QR code.
    qr: Option<String>,
    /// The ordinal of the level of a manual entry, such as `3.5`.
    level: Option<String>,
    /// The rack code of a manual entry.
    rack: Option<String>,
    /// The key of the item.
    item: Option<String>,
    /// The name of the route profile.
    profile: Option<String>,
    /// The moment the route is walked, in UTC.
    at: Option<String>,
}

/// A route request with every parameter checked.
#[derive(Debug)]
struct RouteParameters {
    /// Where the visitor starts.
    start: Start,
    /// The key of the item.
    item: String,
    /// The name of the route profile.
    profile: String,
    /// The moment the route is walked; `None` for now.
    at: Option<Timestamp>,
}

impl RouteQuery {
    /// Checks the parameters of a route request.
    ///
    /// # Returns
    ///
    /// The start, item, profile and moment of the request.
    ///
    /// # Errors
    ///
    /// * [`ApiError::InvalidRequest`] if the start is not exactly one of `qr`
    ///   or `level` with `rack`, `level` is not a number, `item` or `profile`
    ///   is missing, or `at` is not a canonical UTC time.
    fn into_parameters(self) -> Result<RouteParameters, ApiError> {
        let invalid = |message: &str| ApiError::InvalidRequest(message.to_owned());
        let start = match (self.qr, self.level, self.rack) {
            (Some(code), None, None) => Start::QrCode(code),
            (None, Some(level), Some(code)) => Start::Rack {
                ordinal: level
                    .parse()
                    .ok()
                    .and_then(Ordinal::new)
                    .ok_or_else(|| invalid("level is not a number"))?,
                code,
            },
            _ => return Err(invalid("give either qr, or level and rack")),
        };
        let at = self
            .at
            .as_deref()
            .map(Timestamp::parse)
            .transpose()
            .map_err(|error| ApiError::InvalidRequest(error.to_string()))?;
        Ok(RouteParameters {
            start,
            item: self.item.ok_or_else(|| invalid("missing item"))?,
            profile: self.profile.ok_or_else(|| invalid("missing profile"))?,
            at,
        })
    }
}

impl From<RouteError> for ApiError {
    /// Answers `404` for what the request names but does not exist, and a
    /// server error for a broken published plan.
    fn from(error: RouteError) -> Self {
        match error {
            RouteError::Graph(_) | RouteError::Directions(_) => Self::Internal(error_chain(&error)),
            _ => Self::NotFound(error.to_string()),
        }
    }
}

/// Finds the route from a start to an item for a route profile.
///
/// Route: `GET /api/buildings/{id}/route`, with these query parameters:
///
/// * a start: either `qr=<code>` (a scanned QR code), or `level=<ordinal>`
///   and `rack=<code>` (a manual entry, as `starts_for_rack` takes it);
/// * `item=<key>`: the key of the item in the snapshot (its database ID);
/// * `profile=<name>`: the name of a route profile, such as `wheelchair`;
/// * `at=<time>` (optional): the moment the route is walked, in UTC in the
///   canonical form `2026-11-29T14:00:00Z`; the time of the request when
///   missing.
///
/// # Arguments
///
/// * `state` - The database and the graph cache.
/// * `building_id` - The `{id}` of the path.
/// * `query` - The query string, or why it cannot be read.
///
/// # Returns
///
/// * `200 OK` with the `RouteResult` as JSON, tagged by `kind` like
///   `DirectionStep`:
///   * `{"kind": "found", "route": {"nodes", "edges", "cost_s"},
///     "directions": [...]}`, with the `directions` steps of the route;
///   * `{"kind": "blocked", "fallback": {"nodes", "edges", "cost_s"},
///     "blocking": [...]}`;
///   * `{"kind": "closed", "closures": [...]}`;
///   * `{"kind": "unreachable"}`.
///
///   Node, edge and closure keys are database IDs as text.
/// * `404 Not Found` when the building does not exist or was never
///   published, or the QR code, the rack code on that level, the item or the
///   profile is unknown. An unknown QR code is logged at `warn`.
/// * `422 Unprocessable Entity` when the start is not exactly one of `qr` or
///   `level` with `rack`, or `at` is not a canonical UTC time.
/// * `500 Internal Server Error` when the database fails, without internal
///   details in the body.
pub async fn route(
    State(state): State<AppState>,
    Path(building_id): Path<i64>,
    query: Result<Query<RouteQuery>, QueryRejection>,
) -> Response {
    find(&state.pool, &state.graphs, building_id, query)
        .await
        .into_response()
}

/// Checks a route request and finds its route.
///
/// # Arguments
///
/// * `pool` - The database.
/// * `graphs` - The graph cache.
/// * `building_id` - The building of the request.
/// * `query` - The query string, or why it cannot be read.
///
/// # Returns
///
/// The route result as JSON.
///
/// # Errors
///
/// * [`ApiError::InvalidRequest`] as for [`RouteQuery::into_parameters`], or
///   when the query string cannot be read.
/// * [`ApiError::NotFound`] if the building has no published plan, or the QR
///   code, the level, the rack, the item or the profile is unknown; an
///   unknown QR code is logged at `warn`.
/// * [`ApiError::Internal`] if the database fails or the snapshot is broken.
async fn find(
    pool: &SqlitePool,
    graphs: &GraphCache,
    building_id: i64,
    query: Result<Query<RouteQuery>, QueryRejection>,
) -> Result<Json<RouteResponse>, ApiError> {
    let Query(query) = query.map_err(|error| ApiError::InvalidRequest(error.body_text()))?;
    let parameters = query.into_parameters()?;
    let snapshot = published_snapshot(pool, building_id).await?;
    let at = match parameters.at {
        Some(at) => at,
        None => published::current_time(pool).await?,
    };
    let item = Key::new(parameters.item);
    route_to_item(
        &snapshot,
        graphs,
        &parameters.start,
        &item,
        &parameters.profile,
        at,
    )
    .map(Json)
    .map_err(|error| {
        if let RouteError::UnknownQrCode(code) = &error {
            tracing::warn!(building_id, code, "request for an unknown QR code");
        }
        ApiError::from(error)
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use axum::http::StatusCode;
    use serde_json::Value;
    use sqlx::SqlitePool;

    use core_types::EdgeStatus;

    use crate::api::test_support::{
        F4_WORKS_FROM, LogCapture, TestResponse, access_node_id, edge_id_between, f4_works_id, get,
        insert_closure_edge, insert_qr_code, item_id, node_id_at, publish_plan, published_plan,
        qr_node_id, seeded_database, unpublished_building,
    };

    /// The QR code at the main entrance of the test building (`f2-entrance`).
    const ENTRANCE_QR: &str = "qr-7f3a";

    /// Requests a route.
    ///
    /// # Arguments
    ///
    /// * `pool` - The database.
    /// * `building_id` - The building.
    /// * `query` - The query string, without `?`.
    ///
    /// # Returns
    ///
    /// The response.
    async fn get_route(pool: &SqlitePool, building_id: i64, query: &str) -> TestResponse {
        get(pool, &format!("/api/buildings/{building_id}/route?{query}")).await
    }

    /// Reads a `200 OK` route response.
    ///
    /// # Arguments
    ///
    /// * `response` - The response of the route endpoint.
    ///
    /// # Returns
    ///
    /// The JSON body.
    fn route_result(response: &TestResponse) -> Value {
        assert_eq!(response.status, StatusCode::OK, "{}", response.text());
        response.json()
    }

    /// Returns the first and last node of a found route.
    ///
    /// # Arguments
    ///
    /// * `result` - The JSON body of a `found` result.
    ///
    /// # Returns
    ///
    /// The kind of the result and the keys of the first and last node.
    fn kind_and_ends(result: &Value) -> (String, String, String) {
        let nodes = result["route"]["nodes"].as_array().unwrap();
        (
            result["kind"].as_str().unwrap().to_owned(),
            nodes.first().unwrap().as_str().unwrap().to_owned(),
            nodes.last().unwrap().as_str().unwrap().to_owned(),
        )
    }

    /// Checks that a QR code and an item key give a complete route from the
    /// node of the QR code to the access point of the item's rack: Dune on
    /// K01 from the main entrance.
    #[tokio::test]
    async fn route_finds_route_from_qr_code() {
        let (pool, building_id) = seeded_database().await;
        let dune = item_id(&pool, "Dune").await;
        let start = qr_node_id(&pool, ENTRANCE_QR).await;
        let goal = access_node_id(&pool, "K01").await;

        let response = get_route(
            &pool,
            building_id,
            &format!("qr={ENTRANCE_QR}&item={dune}&profile=default"),
        )
        .await;

        assert_eq!(
            kind_and_ends(&route_result(&response)),
            ("found".to_owned(), start.to_string(), goal.to_string())
        );
    }

    /// Checks that a floor and a rack code give a complete route from the
    /// rack's access point: Atlas on H01 from K01 on floor 3.
    #[tokio::test]
    async fn route_finds_route_from_level_and_rack_code() {
        let (pool, building_id) = seeded_database().await;
        let atlas = item_id(&pool, "World Atlas").await;
        let start = access_node_id(&pool, "K01").await;
        let goal = access_node_id(&pool, "H01").await;

        let response = get_route(
            &pool,
            building_id,
            &format!("level=3&rack=K01&item={atlas}&profile=default"),
        )
        .await;

        assert_eq!(
            kind_and_ends(&route_result(&response)),
            ("found".to_owned(), start.to_string(), goal.to_string())
        );
    }

    /// Checks that a found route comes with its directions, which end at the
    /// item's rack: Dune on K01.
    #[tokio::test]
    async fn route_returns_directions_with_found_route() {
        let (pool, building_id) = seeded_database().await;
        let dune = item_id(&pool, "Dune").await;

        let response = get_route(
            &pool,
            building_id,
            &format!("qr={ENTRANCE_QR}&item={dune}&profile=default"),
        )
        .await;

        let result = route_result(&response);
        let last = result["directions"].as_array().unwrap().last().unwrap();
        let codes: Vec<&str> = last["racks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|rack| rack["code"].as_str().unwrap())
            .collect();
        assert_eq!(
            (last["kind"].as_str(), codes.contains(&"K01")),
            (Some("arrive"), true)
        );
    }

    /// Checks that the wheelchair route from the entrance to Cosmos on the
    /// mezzanine takes the lift and the ramp, never stairs.
    #[tokio::test]
    async fn route_takes_lift_and_ramp_for_wheelchair() {
        let (pool, building_id) = seeded_database().await;
        let cosmos = item_id(&pool, "Cosmos").await;

        let response = get_route(
            &pool,
            building_id,
            &format!("qr={ENTRANCE_QR}&item={cosmos}&profile=wheelchair"),
        )
        .await;

        let result = route_result(&response);
        let connectors: Vec<&str> = result["directions"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|step| step["kind"] == "change_level")
            .map(|step| step["connector"].as_str().unwrap())
            .collect();
        assert_eq!(
            (result["kind"].as_str(), connectors),
            (Some("found"), vec!["elevator", "ramp"])
        );
    }

    /// Checks that a wheelchair route to The Little Prince on D01 is
    /// `Blocked` by the step on floor 2, the only way there without stairs.
    #[tokio::test]
    async fn route_returns_blocked_for_wheelchair_behind_step() {
        let (pool, building_id) = seeded_database().await;
        let little_prince = item_id(&pool, "The Little Prince").await;
        let step_west = node_id_at(&pool, 2.0, 16.0, 3.0).await;
        let step_east = node_id_at(&pool, 2.0, 17.0, 3.0).await;
        let f2_step = edge_id_between(&pool, step_west, step_east).await;

        let response = get_route(
            &pool,
            building_id,
            &format!("qr={ENTRANCE_QR}&item={little_prince}&profile=wheelchair"),
        )
        .await;

        let result = route_result(&response);
        assert_eq!(
            (result["kind"].as_str(), &result["blocking"]),
            (Some("blocked"), &serde_json::json!([f2_step.to_string()]))
        );
    }

    /// Checks that inside the window of `f4-works`, when it also closes the
    /// corridor to the stairs, a route from `f4-east` gives `Closed` with
    /// `f4-works`: `f4-east` has no other edge.
    #[tokio::test]
    async fn route_returns_closed_inside_closure_window() {
        let (pool, building_id) = seeded_database().await;
        let hobbit = item_id(&pool, "The Hobbit").await;
        let f4_east = node_id_at(&pool, 4.0, 22.0, 3.0).await;
        let f4_stairs = node_id_at(&pool, 4.0, 22.0, 10.0).await;
        let f4_east_stairs = edge_id_between(&pool, f4_east, f4_stairs).await;
        let f4_works = f4_works_id(&pool).await;
        insert_closure_edge(&pool, f4_works, f4_east_stairs).await;
        insert_qr_code(&pool, building_id, "qr-test-f4-east", f4_east).await;

        let response = get_route(
            &pool,
            building_id,
            &format!("qr=qr-test-f4-east&item={hobbit}&profile=default&at={F4_WORKS_FROM}"),
        )
        .await;

        let result = route_result(&response);
        assert_eq!(
            (result["kind"].as_str(), &result["closures"]),
            (Some("closed"), &serde_json::json!([f4_works.to_string()]))
        );
    }

    /// Checks that when a newly published plan closes the entrance door, the
    /// only edge at the entrance, every item is `Unreachable` from there.
    #[tokio::test]
    async fn route_returns_unreachable_behind_closed_edge() {
        let (pool, building_id) = seeded_database().await;
        let dune = item_id(&pool, "Dune").await;
        let entrance = qr_node_id(&pool, ENTRANCE_QR).await.to_string();
        let mut plan = published_plan(&pool, building_id).await;
        plan.building.plan_version = 2;
        for edge in &mut plan.edges {
            if edge.from_node.as_str() == entrance || edge.to_node.as_str() == entrance {
                edge.status = EdgeStatus::Closed;
            }
        }
        publish_plan(&pool, building_id, &plan).await;

        let response = get_route(
            &pool,
            building_id,
            &format!("qr={ENTRANCE_QR}&item={dune}&profile=default"),
        )
        .await;

        assert_eq!(route_result(&response)["kind"], "unreachable");
    }

    /// Checks that an unknown QR code gives `404 Not Found`.
    #[tokio::test]
    async fn route_rejects_unknown_qr_code() {
        let (pool, building_id) = seeded_database().await;
        let dune = item_id(&pool, "Dune").await;

        let response = get_route(
            &pool,
            building_id,
            &format!("qr=qr-unknown&item={dune}&profile=default"),
        )
        .await;

        assert_eq!(response.status, StatusCode::NOT_FOUND);
    }

    /// Checks that a request for an unknown QR code is logged at `warn`, with
    /// the code (`docs/conventions.md`, §9).
    #[tokio::test]
    async fn route_logs_unknown_qr_code_at_warn() {
        let (pool, building_id) = seeded_database().await;
        let dune = item_id(&pool, "Dune").await;
        let log = LogCapture::default();
        let _guard = log.start();

        get_route(
            &pool,
            building_id,
            &format!("qr=qr-unknown&item={dune}&profile=default"),
        )
        .await;

        let text = log.text();
        assert!(
            text.lines()
                .any(|line| line.contains("WARN") && line.contains("qr-unknown")),
            "{text}"
        );
    }

    /// Checks that a rack code that is not on the level gives `404 Not Found`.
    #[tokio::test]
    async fn route_rejects_unknown_rack_code() {
        let (pool, building_id) = seeded_database().await;
        let dune = item_id(&pool, "Dune").await;

        let response = get_route(
            &pool,
            building_id,
            &format!("level=3&rack=Q99&item={dune}&profile=default"),
        )
        .await;

        assert_eq!(response.status, StatusCode::NOT_FOUND);
    }

    /// Checks that an unknown item key gives `404 Not Found`.
    #[tokio::test]
    async fn route_rejects_unknown_item() {
        let (pool, building_id) = seeded_database().await;

        let response = get_route(
            &pool,
            building_id,
            &format!("qr={ENTRANCE_QR}&item=999999&profile=default"),
        )
        .await;

        assert_eq!(response.status, StatusCode::NOT_FOUND);
    }

    /// Checks that an unknown route profile gives `404 Not Found`, like an
    /// unknown item: the request is well formed, but names nothing that exists.
    #[tokio::test]
    async fn route_rejects_unknown_profile() {
        let (pool, building_id) = seeded_database().await;
        let dune = item_id(&pool, "Dune").await;

        let response = get_route(
            &pool,
            building_id,
            &format!("qr={ENTRANCE_QR}&item={dune}&profile=hovercraft"),
        )
        .await;

        assert_eq!(response.status, StatusCode::NOT_FOUND);
    }

    /// Checks that a request with both a QR code and a rack gives `422`.
    #[tokio::test]
    async fn route_rejects_qr_code_with_rack() {
        let (pool, building_id) = seeded_database().await;
        let dune = item_id(&pool, "Dune").await;

        let response = get_route(
            &pool,
            building_id,
            &format!("qr={ENTRANCE_QR}&level=3&rack=K01&item={dune}&profile=default"),
        )
        .await;

        assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY);
    }

    /// Checks that a request without a start gives `422`.
    #[tokio::test]
    async fn route_rejects_missing_start() {
        let (pool, building_id) = seeded_database().await;
        let dune = item_id(&pool, "Dune").await;

        let response = get_route(&pool, building_id, &format!("item={dune}&profile=default")).await;

        assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY);
    }

    /// Checks that a time that is not a canonical UTC time gives `422`.
    #[tokio::test]
    async fn route_rejects_malformed_time() {
        let (pool, building_id) = seeded_database().await;
        let dune = item_id(&pool, "Dune").await;

        let response = get_route(
            &pool,
            building_id,
            &format!("qr={ENTRANCE_QR}&item={dune}&profile=default&at=2027-02-31T07:00:00Z"),
        )
        .await;

        assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY);
    }

    /// Checks that a route in an unknown building gives `404 Not Found`.
    #[tokio::test]
    async fn route_rejects_unknown_building() {
        let (pool, building_id) = seeded_database().await;
        let dune = item_id(&pool, "Dune").await;

        let response = get_route(
            &pool,
            building_id + 1,
            &format!("qr={ENTRANCE_QR}&item={dune}&profile=default"),
        )
        .await;

        assert_eq!(response.status, StatusCode::NOT_FOUND);
    }

    /// Checks that a building that was never published gives no route (ADR 0010).
    #[tokio::test]
    async fn route_rejects_unpublished_building() {
        let (pool, _) = seeded_database().await;
        let building_id = unpublished_building(&pool).await;

        let response = get_route(
            &pool,
            building_id,
            "level=3&rack=K01&item=1&profile=default",
        )
        .await;

        assert_eq!(response.status, StatusCode::NOT_FOUND);
    }
}
