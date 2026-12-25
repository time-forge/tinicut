use std::borrow::Cow;
use std::collections::BTreeMap;

/// Error codes shared by every feature. Feature codes live in that feature's error catalog.
pub mod codes {
    pub const VALIDATION_FAILED: &str = "VALIDATION_FAILED";
    pub const INVALID_BODY: &str = "INVALID_BODY";
    pub const INTERNAL_ERROR: &str = "INTERNAL_ERROR";
}

/// The only error type services return. `code` is the stable contract clients branch on
/// (UPPER_SNAKE_CASE); `message` is for humans and may change.
///
/// Declare errors once in a feature catalog (`user_errors::email_taken()`), never at the call site.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{code}: {message}")]
pub struct AppError {
    /// HTTP status as a plain number: this crate does not depend on a web framework.
    pub status: u16,
    pub code: Cow<'static, str>,
    pub message: String,
    /// Field errors (camelCase field name -> messages); only for validation errors.
    pub details: Option<BTreeMap<String, Vec<String>>>,
}

pub type AppResult<T> = Result<T, AppError>;

impl AppError {
    pub fn with_status(status: u16, code: impl Into<Cow<'static, str>>, message: impl Into<String>) -> Self {
        Self {
            status,
            code: code.into(),
            message: message.into(),
            details: None,
        }
    }

    pub fn bad_request(code: impl Into<Cow<'static, str>>, message: impl Into<String>) -> Self {
        Self::with_status(400, code, message)
    }

    pub fn unauthorized(code: impl Into<Cow<'static, str>>, message: impl Into<String>) -> Self {
        Self::with_status(401, code, message)
    }

    pub fn forbidden(code: impl Into<Cow<'static, str>>, message: impl Into<String>) -> Self {
        Self::with_status(403, code, message)
    }

    pub fn not_found(code: impl Into<Cow<'static, str>>, message: impl Into<String>) -> Self {
        Self::with_status(404, code, message)
    }

    pub fn conflict(code: impl Into<Cow<'static, str>>, message: impl Into<String>) -> Self {
        Self::with_status(409, code, message)
    }

    /// 500 `INTERNAL_ERROR` with a generic message: never put database or library details in it.
    pub fn internal() -> Self {
        Self::with_status(500, codes::INTERNAL_ERROR, "An unexpected error occurred.")
    }

    /// 400 `VALIDATION_FAILED` with field errors in `details`.
    pub fn validation(details: BTreeMap<String, Vec<String>>) -> Self {
        Self {
            status: 400,
            code: Cow::Borrowed(codes::VALIDATION_FAILED),
            message: "One or more fields are invalid.".to_owned(),
            details: Some(details),
        }
    }
}
