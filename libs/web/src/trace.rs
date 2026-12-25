use axum::extract::Request;
use axum::http::HeaderValue;
use axum::middleware::Next;
use axum::response::Response;

const HEADER: &str = "x-request-id";

tokio::task_local! {
    static TRACE_ID: String;
}

/// The trace id of the request being handled (`None` outside [`trace_id_middleware`]).
pub fn current_trace_id() -> Option<String> {
    TRACE_ID.try_with(Clone::clone).ok()
}

/// Takes the caller's `x-request-id` when it is safe (1-64 chars of `[A-Za-z0-9-]`), otherwise a
/// new UUID v7; exposes it to error envelopes and logs, and echoes it in the response header.
pub async fn trace_id_middleware(request: Request, next: Next) -> Response {
    let id = request
        .headers()
        .get(HEADER)
        .and_then(|v| v.to_str().ok())
        .filter(|v| (1..=64).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
        .map_or_else(|| kernel::new_id().to_string(), ToOwned::to_owned);

    let span = tracing::info_span!("request", trace_id = %id);
    let mut response = TRACE_ID
        .scope(id.clone(), tracing::Instrument::instrument(next.run(request), span))
        .await;
    if let Ok(value) = HeaderValue::from_str(&id) {
        response.headers_mut().insert(HEADER, value);
    }
    response
}
