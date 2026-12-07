//! The building endpoints: a building and its levels, as published.
//!
//! Both read the latest published plan of the building, never the plan
//! tables (ADR 0010).

use axum::Json;
use axum::extract::{Path, State};
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use sqlx::SqlitePool;

use core_types::{Level, Ordinal, Snapshot};

use super::published_plan;

/// A level as the level list shows it.
#[derive(Debug, Serialize)]
pub struct LevelSummary {
    /// Sort key of the level, `3.5` for a mezzanine.
    ordinal: Ordinal,
    /// Name the visitor sees.
    name: String,
}

impl From<Level> for LevelSummary {
    /// Keeps the ordinal and name of a level.
    fn from(level: Level) -> Self {
        Self {
            ordinal: level.ordinal,
            name: level.name,
        }
    }
}

impl LevelSummary {
    /// Lists the levels of a plan for the level list.
    ///
    /// # Arguments
    ///
    /// * `plan` - The published plan of a building.
    ///
    /// # Returns
    ///
    /// The ordinal and name of each level, in ascending `ordinal`.
    fn list(plan: Snapshot) -> Vec<Self> {
        let mut levels = plan.levels;
        levels.sort_by_key(|level| level.ordinal);
        levels.into_iter().map(Self::from).collect()
    }
}

/// Returns a building as its latest published plan describes it.
///
/// Route: `GET /api/buildings/{id}`.
///
/// # Arguments
///
/// * `pool` - The database.
/// * `building_id` - The `{id}` of the path.
///
/// # Returns
///
/// * `200 OK` with the `building` of the latest published plan as JSON, as in
///   the snapshot: `key` (the database ID as text), `name`, `timezone` and
///   `plan_version`.
/// * `404 Not Found` when the building does not exist or was never published.
/// * `500 Internal Server Error` when the database fails, without internal
///   details in the body.
pub async fn building(State(pool): State<SqlitePool>, Path(building_id): Path<i64>) -> Response {
    published_plan(&pool, building_id)
        .await
        .map(|plan| Json(plan.building))
        .into_response()
}

/// Returns the levels of a building as its latest published plan has them.
///
/// Route: `GET /api/buildings/{id}/levels`.
///
/// # Arguments
///
/// * `pool` - The database.
/// * `building_id` - The `{id}` of the path.
///
/// # Returns
///
/// * `200 OK` with a JSON array of the levels, in ascending `ordinal`, each
///   with its `ordinal` (a number, `3.5` for a mezzanine) and its `name`.
/// * `404 Not Found` when the building does not exist or was never published.
/// * `500 Internal Server Error` when the database fails, without internal
///   details in the body.
pub async fn levels(State(pool): State<SqlitePool>, Path(building_id): Path<i64>) -> Response {
    published_plan(&pool, building_id)
        .await
        .map(|plan| Json(LevelSummary::list(plan)))
        .into_response()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use axum::http::StatusCode;

    use crate::api::test_support::{get, seeded_database, unpublished_building};

    /// Checks that the seeded test building is returned with its name,
    /// timezone and published plan version.
    #[tokio::test]
    async fn building_returns_published_building() {
        let (pool, building_id) = seeded_database().await;

        let response = get(&pool, &format!("/api/buildings/{building_id}")).await;

        let body = response.json();
        assert_eq!(
            (
                response.status,
                body["name"].as_str(),
                body["timezone"].as_str(),
                body["plan_version"].as_i64(),
            ),
            (
                StatusCode::OK,
                Some("Test library"),
                Some("Europe/Brussels"),
                Some(1)
            )
        );
    }

    /// Checks that an unknown building gives `404 Not Found`.
    #[tokio::test]
    async fn building_rejects_unknown_building() {
        let (pool, building_id) = seeded_database().await;

        let response = get(&pool, &format!("/api/buildings/{}", building_id + 1)).await;

        assert_eq!(response.status, StatusCode::NOT_FOUND);
    }

    /// Checks that a building that was never published gives `404 Not Found`
    /// (ADR 0010: the API reads only the published plan).
    #[tokio::test]
    async fn building_rejects_unpublished_building() {
        let (pool, _) = seeded_database().await;
        let building_id = unpublished_building(&pool).await;

        let response = get(&pool, &format!("/api/buildings/{building_id}")).await;

        assert_eq!(response.status, StatusCode::NOT_FOUND);
    }

    /// Checks that a database failure gives `500` without internal details
    /// such as SQL or the error of the pool in the body.
    #[tokio::test]
    async fn building_hides_database_failure() {
        let (pool, building_id) = seeded_database().await;
        pool.close().await;

        let response = get(&pool, &format!("/api/buildings/{building_id}")).await;

        let body = response.text().to_lowercase();
        assert_eq!(
            (
                response.status,
                body.contains("sql"),
                body.contains("pool"),
                body.contains("select"),
            ),
            (StatusCode::INTERNAL_SERVER_ERROR, false, false, false)
        );
    }

    /// Checks that the levels of the test building are returned in ascending
    /// ordinal, with their ordinal and name.
    #[tokio::test]
    async fn levels_returns_ordinals_and_names() {
        let (pool, building_id) = seeded_database().await;

        let response = get(&pool, &format!("/api/buildings/{building_id}/levels")).await;

        let body = response.json();
        let levels: Vec<(f64, &str)> = body
            .as_array()
            .unwrap()
            .iter()
            .map(|level| {
                (
                    level["ordinal"].as_f64().unwrap(),
                    level["name"].as_str().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            (response.status, levels),
            (
                StatusCode::OK,
                vec![
                    (2.0, "Floor 2 (entrance)"),
                    (3.0, "Floor 3"),
                    (3.5, "Mezzanine 3½"),
                    (4.0, "Floor 4"),
                ]
            )
        );
    }

    /// Checks that a level added to the plan tables after the publish is not
    /// listed: the plan tables are the draft (ADR 0010).
    #[tokio::test]
    async fn levels_leaves_out_draft_level() {
        let (pool, building_id) = seeded_database().await;
        sqlx::query(
            "INSERT INTO level (building_id, ordinal, name, elevation_m, outline) \
             VALUES (?, 5, 'Floor 5', 17.5, '[]')",
        )
        .bind(building_id)
        .execute(&pool)
        .await
        .unwrap();

        let response = get(&pool, &format!("/api/buildings/{building_id}/levels")).await;

        let body = response.json();
        let names: Vec<&str> = body
            .as_array()
            .unwrap()
            .iter()
            .map(|level| level["name"].as_str().unwrap())
            .collect();
        assert!(!names.contains(&"Floor 5"), "{names:?}");
    }

    /// Checks that the levels of an unknown building give `404 Not Found`.
    #[tokio::test]
    async fn levels_rejects_unknown_building() {
        let (pool, building_id) = seeded_database().await;

        let response = get(&pool, &format!("/api/buildings/{}/levels", building_id + 1)).await;

        assert_eq!(response.status, StatusCode::NOT_FOUND);
    }

    /// Checks that the levels of a building that was never published give
    /// `404 Not Found` (ADR 0010).
    #[tokio::test]
    async fn levels_rejects_unpublished_building() {
        let (pool, _) = seeded_database().await;
        let building_id = unpublished_building(&pool).await;

        let response = get(&pool, &format!("/api/buildings/{building_id}/levels")).await;

        assert_eq!(response.status, StatusCode::NOT_FOUND);
    }
}
