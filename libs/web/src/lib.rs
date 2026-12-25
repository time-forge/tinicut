//! HTTP glue shared by every axum host. Handlers return `Result<ApiOk<T>, ApiError>` and use
//! `ApiJson` / `ApiQuery` / `ApiPath` instead of axum's extractors, so every failure, including
//! a malformed request, has the same JSON envelope.

mod envelope;
mod error;
mod extract;
mod trace;

pub use envelope::{ApiOk, created, no_content, ok};
pub use error::{ApiError, not_found_fallback};
pub use extract::{ApiJson, ApiPath, ApiQuery};
pub use trace::{current_trace_id, trace_id_middleware};

pub mod codes {
    pub const INVALID_QUERY: &str = "INVALID_QUERY";
    pub const INVALID_PATH: &str = "INVALID_PATH";
    pub const ROUTE_NOT_FOUND: &str = "ROUTE_NOT_FOUND";
}
