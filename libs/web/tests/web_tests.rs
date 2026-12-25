use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::middleware::from_fn;
use axum::routing::{get, post};
use http_body_util::BodyExt;
use kernel::AppError;
use serde_json::Value;
use tower::ServiceExt;
use web::{
    ApiError, ApiJson, ApiOk, ApiPath, ApiQuery, created, no_content, not_found_fallback, ok, trace_id_middleware,
};

#[derive(serde::Deserialize, serde::Serialize)]
struct Body1 {
    name: String,
}

#[derive(serde::Deserialize)]
struct Q {
    n: u32,
}

fn app() -> Router {
    Router::new()
        .route("/ok", get(|| async { ok(1) }))
        .route("/create", post(|ApiJson(b): ApiJson<Body1>| async move { created(b) }))
        .route("/empty", post(|| async { no_content() }))
        .route(
            "/conflict",
            get(|| async { Err::<ApiOk<()>, ApiError>(AppError::conflict("X", "m").into()) }),
        )
        .route("/q", get(|ApiQuery(q): ApiQuery<Q>| async move { ok(q.n) }))
        .route(
            "/items/{id}",
            get(|ApiPath(id): ApiPath<uuid::Uuid>| async move { ok(id) }),
        )
        .fallback(not_found_fallback)
        .layer(from_fn(trace_id_middleware))
}

async fn call(req: Request<Body>) -> (StatusCode, Option<String>, Value) {
    let res = app().oneshot(req).await.unwrap();
    let status = res.status();
    let header = res
        .headers()
        .get("x-request-id")
        .map(|v| v.to_str().unwrap().to_owned());
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let json = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap()
    };
    (status, header, json)
}

fn get_req(uri: &str) -> Request<Body> {
    Request::get(uri).body(Body::empty()).unwrap()
}

fn post_json(uri: &str, body: &str) -> Request<Body> {
    Request::post(uri)
        .header("content-type", "application/json")
        .body(Body::from(body.to_owned()))
        .unwrap()
}

#[tokio::test]
async fn success_envelope() {
    let (status, _, json) = call(get_req("/ok")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json, serde_json::json!({"success": true, "data": 1}));

    let (status, _, json) = call(post_json("/create", r#"{"name":"a"}"#)).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(json["data"]["name"], "a");

    let (status, _, json) = call(Request::post("/empty").body(Body::empty()).unwrap()).await;
    assert_eq!((status, json), (StatusCode::NO_CONTENT, Value::Null));
}

#[tokio::test]
async fn error_envelope_shape() {
    let (status, header, json) = call(get_req("/conflict")).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(json["success"], false);
    assert_eq!(json["error"]["code"], "X");
    assert_eq!(json["error"]["message"], "m");
    assert!(json["error"].get("details").is_none());
    let trace = json["traceId"].as_str().unwrap();
    assert!(!trace.is_empty());
    assert_eq!(header.as_deref(), Some(trace));
}

#[tokio::test]
async fn incoming_request_id_is_reused_only_when_safe() {
    let req = Request::get("/conflict")
        .header("x-request-id", "abc-123")
        .body(Body::empty())
        .unwrap();
    assert_eq!(call(req).await.2["traceId"], "abc-123");

    let req = Request::get("/conflict")
        .header("x-request-id", "bad id<script>")
        .body(Body::empty())
        .unwrap();
    assert_ne!(call(req).await.2["traceId"], "bad id<script>");
}

#[tokio::test]
async fn bad_requests_are_enveloped() {
    for (req, code) in [
        (post_json("/create", "{"), "INVALID_BODY"),
        (post_json("/create", r#"{"other":1}"#), "INVALID_BODY"),
        (Request::post("/create").body(Body::from("{}")).unwrap(), "INVALID_BODY"), // no content-type
        (get_req("/q?n=abc"), "INVALID_QUERY"),
        (get_req("/items/not-a-uuid"), "INVALID_PATH"),
    ] {
        let (status, _, json) = call(req).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{code}");
        assert_eq!(json["error"]["code"], code);
    }
}

#[tokio::test]
async fn unknown_route_is_enveloped_404() {
    let (status, _, json) = call(get_req("/nope")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json["error"]["code"], "ROUTE_NOT_FOUND");
}
