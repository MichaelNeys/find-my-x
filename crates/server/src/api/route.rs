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
use server::route::{GraphCache, RouteError, RouteParameters, RouteResponse, Start, route_to_item};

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

impl RouteQuery {
    /// Checks the parameters of a route request.
    ///
    /// # Arguments
    ///
    /// * `pool` - The database, which gives the current time when `at` is
    ///   missing.
    ///
    /// # Returns
    ///
    /// The start, item, profile and moment of the request; the moment is the
    /// current time when `at` is missing.
    ///
    /// # Errors
    ///
    /// * [`ApiError::InvalidRequest`] if the start is not exactly one of `qr`
    ///   or `level` with `rack`, `level` is not a number, `item` or `profile`
    ///   is missing, or `at` is not a canonical UTC time.
    /// * [`ApiError::Internal`] if the current time cannot be read.
    async fn into_parameters(self, pool: &SqlitePool) -> Result<RouteParameters, ApiError> {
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
        let item = Key::new(self.item.ok_or_else(|| invalid("missing item"))?);
        let profile = self.profile.ok_or_else(|| invalid("missing profile"))?;
        let at = match at {
            Some(at) => at,
            None => published::current_time(pool).await?,
        };
        Ok(RouteParameters {
            start,
            item,
            profile,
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
    let parameters = query.into_parameters(pool).await?;
    let snapshot = published_snapshot(pool, building_id).await?;
    route_to_item(&snapshot, graphs, &parameters)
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
mod tests;
