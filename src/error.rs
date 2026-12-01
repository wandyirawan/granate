use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("Database error: {0}")]
    Database(#[from] sqlx::Error),

    #[error("Not found")]
    NotFound,

    #[error("Bad request: {0}")]
    BadRequest(String),

    #[error("Internal error: {0}")]
    Internal(String),

    #[error("Validation error: {0}")]
    Validation(String),

    #[error("Conflict: {0}")]
    Conflict(String),

    #[error("Salak API error: {0}")]
    SalakApiError(String),
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, error_message) = match self {
            AppError::Database(_) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Database error".to_string(),
            ),
            AppError::NotFound => (StatusCode::NOT_FOUND, "Not found".to_string()),
            AppError::BadRequest(msg) => (StatusCode::BAD_REQUEST, msg),
            AppError::Internal(msg) => (StatusCode::INTERNAL_SERVER_ERROR, msg),
            AppError::Validation(msg) => (StatusCode::BAD_REQUEST, msg),
            AppError::Conflict(msg) => (StatusCode::CONFLICT, msg),
            AppError::SalakApiError(msg) => (StatusCode::BAD_GATEWAY, msg), // Salak API errors should return 502
        };

        (status, Json(json!({ "error": error_message }))).into_response()
    }
}

/// Terjemahkan error sqlx ke error aplikasi.
///
/// Pelanggaran unique (23505) dan foreign key (23503) adalah kesalahan input
/// yang wajar, jadi dibalas 409/400 — bukan 500.
pub fn from_sqlx(err: sqlx::Error) -> AppError {
    if let sqlx::Error::Database(db_err) = &err {
        match db_err.code().as_deref() {
            Some("23505") => {
                return AppError::Conflict("nilai unik sudah dipakai".to_string());
            }
            Some("23503") => {
                return AppError::BadRequest("referensi tidak ditemukan".to_string());
            }
            Some("23514") => {
                return AppError::BadRequest("nilai tidak memenuhi aturan database".to_string());
            }
            _ => {}
        }
    }

    AppError::Database(err)
}
