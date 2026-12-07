//! The HTTP API: every route of the server and the handlers behind them.
//!
//! Paths and JSON fields follow `docs/conventions.md` (§3.3); the visitor
//! endpoints serve the latest published plan of a building (ADR 0010).

mod buildings;
mod health;
mod items;
mod route;
mod snapshot;
#[cfg(test)]
mod test_support;

use axum::Router;
use axum::routing::get;
use sqlx::SqlitePool;

/// Builds the router with every endpoint of the API.
///
/// # Arguments
///
/// * `pool` - The database the handlers use.
///
/// # Returns
///
/// The router, ready to be served.
pub fn router(pool: SqlitePool) -> Router {
    Router::new()
        .route("/api/health", get(health::health))
        .route("/api/buildings/{id}", get(buildings::building))
        .route("/api/buildings/{id}/levels", get(buildings::levels))
        .route("/api/buildings/{id}/items", get(items::items))
        .route("/api/buildings/{id}/snapshot", get(snapshot::snapshot))
        .route("/api/buildings/{id}/route", get(route::route))
        .with_state(pool)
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
