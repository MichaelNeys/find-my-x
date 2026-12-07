//! The HTTP API: every route of the server and the handlers behind them.
//!
//! Paths and JSON fields follow `docs/conventions.md` (§3.3); the visitor
//! endpoints serve the latest published plan of a building (ADR 0010).

mod buildings;
mod error;
mod health;
mod items;
mod route;
mod snapshot;
#[cfg(test)]
mod test_support;

use std::sync::Arc;

use axum::Router;
use axum::extract::FromRef;
use axum::routing::get;
use sqlx::SqlitePool;

use core_types::Snapshot;
use server::published;
use server::route::GraphCache;

use self::error::ApiError;

/// What the handlers share: the database and the graph of each building.
#[derive(Debug, Clone)]
pub struct AppState {
    /// The database.
    pool: SqlitePool,
    /// The graph of the latest published plan of each building.
    graphs: Arc<GraphCache>,
}

impl FromRef<AppState> for SqlitePool {
    /// Gives the handlers that only read the database the pool.
    fn from_ref(state: &AppState) -> Self {
        state.pool.clone()
    }
}

/// Builds the router with every endpoint of the API.
///
/// # Arguments
///
/// * `pool` - The database the handlers use.
///
/// # Returns
///
/// The router, ready to be served, with an empty graph cache.
pub fn router(pool: SqlitePool) -> Router {
    Router::new()
        .route("/api/health", get(health::health))
        .route("/api/buildings/{id}", get(buildings::building))
        .route("/api/buildings/{id}/levels", get(buildings::levels))
        .route("/api/buildings/{id}/items", get(items::items))
        .route("/api/buildings/{id}/snapshot", get(snapshot::snapshot))
        .route("/api/buildings/{id}/route", get(route::route))
        .with_state(AppState {
            pool,
            graphs: Arc::default(),
        })
}

/// Reads the latest published plan of a building for a request.
///
/// # Arguments
///
/// * `pool` - The database.
/// * `building_id` - The building of the request.
///
/// # Returns
///
/// The plan, as [`published::load_plan`] reads it.
///
/// # Errors
///
/// * [`ApiError::NotFound`] if the building does not exist or was never
///   published.
/// * [`ApiError::Internal`] if the plan cannot be read.
async fn published_plan(pool: &SqlitePool, building_id: i64) -> Result<Snapshot, ApiError> {
    published::load_plan(pool, building_id)
        .await?
        .ok_or_else(|| ApiError::unknown_building(building_id))
}

/// Assembles the snapshot visitors get of a building, for a request.
///
/// # Arguments
///
/// * `pool` - The database.
/// * `building_id` - The building of the request.
///
/// # Returns
///
/// The snapshot, as [`published::load_snapshot`] assembles it.
///
/// # Errors
///
/// * [`ApiError::NotFound`] if the building does not exist or was never
///   published.
/// * [`ApiError::Internal`] if the snapshot cannot be read.
async fn published_snapshot(pool: &SqlitePool, building_id: i64) -> Result<Snapshot, ApiError> {
    published::load_snapshot(pool, building_id)
        .await?
        .ok_or_else(|| ApiError::unknown_building(building_id))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;

    use server::database;

    use super::*;

    /// Checks that `/api/health` is routed to the health handler.
    #[tokio::test]
    async fn router_serves_health() {
        let pool = database::connect("sqlite::memory:").await.unwrap();
        let request = Request::get("/api/health").body(Body::empty()).unwrap();

        let response = router(pool).oneshot(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::OK);
    }
}
