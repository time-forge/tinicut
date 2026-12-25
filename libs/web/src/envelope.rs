use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Serialize;

/// A successful response: `{"success": true, "data": ...}` (204 has no body).
pub struct ApiOk<T>(pub StatusCode, pub Option<T>);

pub fn ok<T>(data: T) -> ApiOk<T> {
    ApiOk(StatusCode::OK, Some(data))
}

pub fn created<T>(data: T) -> ApiOk<T> {
    ApiOk(StatusCode::CREATED, Some(data))
}

pub fn no_content() -> ApiOk<()> {
    ApiOk(StatusCode::NO_CONTENT, None)
}

#[derive(Serialize)]
struct Envelope<T> {
    success: bool,
    data: T,
}

impl<T: Serialize> IntoResponse for ApiOk<T> {
    fn into_response(self) -> Response {
        match self.1 {
            Some(data) => (self.0, Json(Envelope { success: true, data })).into_response(),
            None => self.0.into_response(),
        }
    }
}
