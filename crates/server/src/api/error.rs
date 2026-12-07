//! The one error type of the API and the HTTP response of each case.
//!
//! Internal details (SQL errors, broken rows) are logged, never sent to the
//! client (`docs/conventions.md`, §8).

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Serialize;

use server::published::LoadError;

/// Text of the body of every `500 Internal Server Error`.
const INTERNAL_ERROR_MESSAGE: &str = "internal server error";

/// Why a request to the API failed.
#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    /// The request names something that does not exist, such as a building
    /// that was never published or an unknown QR code.
    #[error("{0}")]
    NotFound(String),
    /// The request is malformed, such as a missing start or a bad time.
    #[error("{0}")]
    InvalidRequest(String),
    /// The server failed; the message is logged, not sent.
    #[error("{0}")]
    Internal(String),
}

/// Body of an error response.
#[derive(Debug, Serialize)]
struct ErrorBody<'a> {
    /// What went wrong, for a developer; the PWA shows its own message.
    error: &'a str,
}

impl ApiError {
    /// Returns the error for a building without a published plan.
    ///
    /// # Arguments
    ///
    /// * `building_id` - The building of the request.
    ///
    /// # Returns
    ///
    /// [`ApiError::NotFound`] naming the building.
    pub fn unknown_building(building_id: i64) -> Self {
        Self::NotFound(format!("no published building {building_id}"))
    }
}

impl From<LoadError> for ApiError {
    /// Turns a failure to read the published snapshot into a server error.
    fn from(error: LoadError) -> Self {
        Self::Internal(error_chain(&error))
    }
}

impl IntoResponse for ApiError {
    /// Answers `404`, `422` or `500` with the message as JSON; a `500` is
    /// logged at `error` and gets only a generic message.
    fn into_response(self) -> Response {
        let (status, message) = match &self {
            Self::NotFound(message) => (StatusCode::NOT_FOUND, message.as_str()),
            Self::InvalidRequest(message) => (StatusCode::UNPROCESSABLE_ENTITY, message.as_str()),
            Self::Internal(message) => {
                tracing::error!("request failed: {message}");
                (StatusCode::INTERNAL_SERVER_ERROR, INTERNAL_ERROR_MESSAGE)
            }
        };
        (status, Json(ErrorBody { error: message })).into_response()
    }
}

/// Writes an error with all its sources, for the log.
///
/// # Arguments
///
/// * `error` - The error.
///
/// # Returns
///
/// The messages of the error and its sources, joined by `: `.
pub fn error_chain(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}
