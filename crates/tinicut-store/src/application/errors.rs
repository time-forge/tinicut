//! Every error the studio store returns. Codes are a contract: never change a released value.

use kernel::AppError;
use uuid::Uuid;

pub mod codes {
    pub const PROJECT_NOT_FOUND: &str = "PROJECT_NOT_FOUND";
    pub const PROJECT_IN_TRASH: &str = "PROJECT_IN_TRASH";
    pub const PROJECT_NOT_IN_TRASH: &str = "PROJECT_NOT_IN_TRASH";
    pub const MEDIA_NOT_IN_PROJECT: &str = "MEDIA_NOT_IN_PROJECT";
    pub const EXPORT_NOT_FOUND: &str = "EXPORT_NOT_FOUND";
    pub const EXPORT_ALREADY_FINISHED: &str = "EXPORT_ALREADY_FINISHED";
    pub const EXPORT_STATUS_INVALID: &str = "EXPORT_STATUS_INVALID";
}

pub fn project_not_found(id: Uuid) -> AppError {
    AppError::not_found(codes::PROJECT_NOT_FOUND, format!("Project '{id}' was not found."))
}

pub fn project_in_trash(id: Uuid) -> AppError {
    AppError::conflict(
        codes::PROJECT_IN_TRASH,
        format!("Project '{id}' is in the trash; restore it first."),
    )
}

pub fn project_not_in_trash(id: Uuid) -> AppError {
    AppError::conflict(
        codes::PROJECT_NOT_IN_TRASH,
        format!("Project '{id}' must be in the trash to be deleted."),
    )
}

pub fn media_not_in_project(media_id: Uuid) -> AppError {
    AppError::not_found(
        codes::MEDIA_NOT_IN_PROJECT,
        format!("Media '{media_id}' is not in this project."),
    )
}

pub fn export_not_found(id: Uuid) -> AppError {
    AppError::not_found(codes::EXPORT_NOT_FOUND, format!("Export '{id}' was not found."))
}

pub fn export_already_finished(id: Uuid) -> AppError {
    AppError::conflict(
        codes::EXPORT_ALREADY_FINISHED,
        format!("Export '{id}' has already finished."),
    )
}

pub fn export_status_invalid() -> AppError {
    AppError::bad_request(
        codes::EXPORT_STATUS_INVALID,
        "An export can only finish as done, failed or cancelled.",
    )
}
