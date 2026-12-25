use axum::Json;
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{FromRequest, FromRequestParts, Path, Query, Request};
use axum::http::request::Parts;
use kernel::{AppError, codes as kernel_codes};
use serde::de::DeserializeOwned;

use crate::{ApiError, codes};

/// Like `axum::Json`, but a bad body is 400 `INVALID_BODY` in the error envelope.
pub struct ApiJson<T>(pub T);

impl<T: DeserializeOwned, S: Send + Sync> FromRequest<S> for ApiJson<T> {
    type Rejection = ApiError;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        Json::<T>::from_request(req, state)
            .await
            .map(|Json(v)| Self(v))
            .map_err(|e: JsonRejection| AppError::bad_request(kernel_codes::INVALID_BODY, e.body_text()).into())
    }
}

/// Like `axum::extract::Query`, but a bad query string is 400 `INVALID_QUERY`.
pub struct ApiQuery<T>(pub T);

impl<T: DeserializeOwned, S: Send + Sync> FromRequestParts<S> for ApiQuery<T> {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        Query::<T>::from_request_parts(parts, state)
            .await
            .map(|Query(v)| Self(v))
            .map_err(|e: QueryRejection| AppError::bad_request(codes::INVALID_QUERY, e.body_text()).into())
    }
}

/// Like `axum::extract::Path`, but a bad segment (e.g. not a UUID) is 400 `INVALID_PATH`.
pub struct ApiPath<T>(pub T);

impl<T: DeserializeOwned + Send, S: Send + Sync> FromRequestParts<S> for ApiPath<T> {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        Path::<T>::from_request_parts(parts, state)
            .await
            .map(|Path(v)| Self(v))
            .map_err(|e: PathRejection| AppError::bad_request(codes::INVALID_PATH, e.body_text()).into())
    }
}
