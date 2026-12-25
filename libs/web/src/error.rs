use std::collections::BTreeMap;

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use kernel::AppError;
use serde::Serialize;

use crate::{codes, current_trace_id};

/// `AppError` as an HTTP response. A newtype because Rust's orphan rule forbids implementing
/// axum's `IntoResponse` for `kernel::AppError` outside those crates. `?` converts automatically.
#[derive(Debug)]
pub struct ApiError(pub AppError);

impl From<AppError> for ApiError {
    fn from(error: AppError) -> Self {
        Self(error)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ErrorEnvelope<'a> {
    success: bool,
    trace_id: String,
    error: ErrorBody<'a>,
}

#[derive(Serialize)]
struct ErrorBody<'a> {
    code: &'a str,
    message: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    details: Option<&'a BTreeMap<String, Vec<String>>>,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let error = &self.0;
        let status = StatusCode::from_u16(error.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        if status.is_server_error() {
            tracing::error!(code = %error.code, message = %error.message, "request failed");
        }
        let body = ErrorEnvelope {
            success: false,
            trace_id: current_trace_id().unwrap_or_default(),
            error: ErrorBody {
                code: &error.code,
                message: &error.message,
                details: error.details.as_ref(),
            },
        };
        (status, Json(body)).into_response()
    }
}

/// Router fallback: unknown routes get the envelope too (404 `ROUTE_NOT_FOUND`).
pub async fn not_found_fallback() -> ApiError {
    AppError::not_found(codes::ROUTE_NOT_FOUND, "No route matches this request.").into()
}
