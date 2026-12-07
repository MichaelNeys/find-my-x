//! The item search: items by title and author, with the racks they are on.
//!
//! A rack is listed when it holds an active placement of the item at the
//! time of the request: a temporary placement replaces the item's permanent
//! placements while it and its rack are active (ADR 0009). Placements on
//! racks the published plan does not have are left out (ADR 0010).

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use sqlx::SqlitePool;

use server::{published, search};

use super::error::ApiError;
use super::published_snapshot;

/// The query string of the item search.
#[derive(Debug, Deserialize)]
pub struct ItemsQuery {
    /// What the visitor typed; required.
    q: Option<String>,
}

/// Searches the items of a building by title and author.
///
/// Route: `GET /api/buildings/{id}/items?q=<text>`.
///
/// # Arguments
///
/// * `pool` - The database.
/// * `building_id` - The `{id}` of the path.
/// * `query` - The query string, with `q`.
///
/// # Returns
///
/// * `200 OK` with a JSON array with one object per item whose title or
///   author (`meta.author`) matches `q`: `item`, the item as in the snapshot
///   (`key` is the database ID as text), and `racks`, the racks of the
///   published plan that hold the item at the time of the request, each as
///   in the snapshot (with its `code`). An empty array when nothing matches.
/// * `404 Not Found` when the building does not exist or was never published.
/// * `422 Unprocessable Entity` when `q` is missing.
/// * `500 Internal Server Error` when the database fails, without internal
///   details in the body.
pub async fn items(
    State(pool): State<SqlitePool>,
    Path(building_id): Path<i64>,
    Query(query): Query<ItemsQuery>,
) -> Response {
    let result = async {
        let snapshot = published_snapshot(&pool, building_id).await?;
        let text = query
            .q
            .ok_or_else(|| ApiError::InvalidRequest("missing q".to_owned()))?;
        let at = published::current_time(&pool).await?;
        Ok::<_, ApiError>(Json(search::search_items(&snapshot, &text, at)))
    };
    result.await.into_response()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use axum::http::StatusCode;
    use serde_json::Value;

    use crate::api::test_support::{
        FAR_FUTURE, LONG_AGO, SHORTLY_AFTER_LONG_AGO, TestResponse, get, insert_draft_rack,
        insert_placement, item_id, rack_id, seeded_database, unpublished_building,
    };

    /// Returns the titles of the items in a search response.
    ///
    /// # Arguments
    ///
    /// * `response` - The response of the item search.
    ///
    /// # Returns
    ///
    /// The `item.title` of every result, in response order.
    fn titles(response: &TestResponse) -> Vec<String> {
        results(response)
            .iter()
            .map(|result| result["item"]["title"].as_str().unwrap().to_owned())
            .collect()
    }

    /// Returns the rack codes of the only item in a search response.
    ///
    /// # Arguments
    ///
    /// * `response` - The response of the item search, with one result.
    ///
    /// # Returns
    ///
    /// The `code` of every rack of that item, sorted.
    fn rack_codes(response: &TestResponse) -> Vec<String> {
        let results = results(response);
        assert_eq!(results.len(), 1, "{results:?}");
        let mut codes: Vec<String> = results[0]["racks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|rack| rack["code"].as_str().unwrap().to_owned())
            .collect();
        codes.sort();
        codes
    }

    /// Returns the results of a search response.
    ///
    /// # Arguments
    ///
    /// * `response` - The response of the item search.
    ///
    /// # Returns
    ///
    /// The elements of the JSON array.
    fn results(response: &TestResponse) -> Vec<Value> {
        assert_eq!(response.status, StatusCode::OK, "{}", response.text());
        response.json().as_array().unwrap().clone()
    }

    /// Checks that a word of the title finds the item.
    #[tokio::test]
    async fn items_finds_item_by_title() {
        let (pool, building_id) = seeded_database().await;

        let response = get(
            &pool,
            &format!("/api/buildings/{building_id}/items?q=Hobbit"),
        )
        .await;

        assert_eq!(titles(&response), ["The Hobbit"]);
    }

    /// Checks that the author's name finds the item.
    #[tokio::test]
    async fn items_finds_item_by_author() {
        let (pool, building_id) = seeded_database().await;

        let response = get(
            &pool,
            &format!("/api/buildings/{building_id}/items?q=Sagan"),
        )
        .await;

        assert_eq!(titles(&response), ["Cosmos"]);
    }

    /// Checks that a search without a match gives an empty list, not an error.
    #[tokio::test]
    async fn items_returns_empty_list_without_match() {
        let (pool, building_id) = seeded_database().await;

        let response = get(
            &pool,
            &format!("/api/buildings/{building_id}/items?q=Zyzzyva"),
        )
        .await;

        assert_eq!(titles(&response), Vec::<String>::new());
    }

    /// Checks that an item lists every rack it is on: The Hobbit on L03 and M01.
    #[tokio::test]
    async fn items_lists_every_rack_of_item() {
        let (pool, building_id) = seeded_database().await;

        let response = get(
            &pool,
            &format!("/api/buildings/{building_id}/items?q=Hobbit"),
        )
        .await;

        assert_eq!(rack_codes(&response), ["L03", "M01"]);
    }

    /// Checks that a temporary placement that is active at the time of the
    /// request replaces the permanent one: Dune on D01 instead of K01
    /// (ADR 0009).
    #[tokio::test]
    async fn items_replaces_permanent_rack_with_active_temporary_rack() {
        let (pool, building_id) = seeded_database().await;
        let dune = item_id(&pool, "Dune").await;
        let d01 = rack_id(&pool, "D01").await;
        insert_placement(&pool, dune, d01, Some((LONG_AGO, FAR_FUTURE))).await;

        let response = get(&pool, &format!("/api/buildings/{building_id}/items?q=Dune")).await;

        assert_eq!(rack_codes(&response), ["D01"]);
    }

    /// Checks that a temporary placement that has ended no longer replaces
    /// the permanent one: Dune is back on K01 (ADR 0009).
    #[tokio::test]
    async fn items_keeps_permanent_rack_after_temporary_rack_ends() {
        let (pool, building_id) = seeded_database().await;
        let dune = item_id(&pool, "Dune").await;
        let d01 = rack_id(&pool, "D01").await;
        insert_placement(&pool, dune, d01, Some((LONG_AGO, SHORTLY_AFTER_LONG_AGO))).await;

        let response = get(&pool, &format!("/api/buildings/{building_id}/items?q=Dune")).await;

        assert_eq!(rack_codes(&response), ["K01"]);
    }

    /// Checks that a placement on a rack that is only in the draft is left
    /// out (ADR 0010).
    #[tokio::test]
    async fn items_leaves_out_rack_not_in_published_plan() {
        let (pool, building_id) = seeded_database().await;
        let dune = item_id(&pool, "Dune").await;
        let x01 = insert_draft_rack(&pool, 3.0, "X01").await;
        insert_placement(&pool, dune, x01, None).await;

        let response = get(&pool, &format!("/api/buildings/{building_id}/items?q=Dune")).await;

        assert_eq!(rack_codes(&response), ["K01"]);
    }

    /// Checks that the search in an unknown building gives `404 Not Found`.
    #[tokio::test]
    async fn items_rejects_unknown_building() {
        let (pool, building_id) = seeded_database().await;

        let response = get(
            &pool,
            &format!("/api/buildings/{}/items?q=Dune", building_id + 1),
        )
        .await;

        assert_eq!(response.status, StatusCode::NOT_FOUND);
    }

    /// Checks that the search in a building that was never published gives
    /// `404 Not Found` (ADR 0010).
    #[tokio::test]
    async fn items_rejects_unpublished_building() {
        let (pool, _) = seeded_database().await;
        let building_id = unpublished_building(&pool).await;

        let response = get(&pool, &format!("/api/buildings/{building_id}/items?q=Dune")).await;

        assert_eq!(response.status, StatusCode::NOT_FOUND);
    }
}
