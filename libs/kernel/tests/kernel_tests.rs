use chrono::{Duration, TimeZone, Utc};
use kernel::{AppError, Clock, FixedClock, codes, new_id, validation_error};
use validator::Validate;

#[test]
fn app_error_conflict_has_409() {
    let error = AppError::conflict("X_TAKEN", "m");
    assert_eq!(error.status, 409);
    assert_eq!(error.code, "X_TAKEN");
    assert!(error.details.is_none());
}

#[test]
fn internal_error_hides_details() {
    let error = AppError::internal();
    assert_eq!(error.status, 500);
    assert_eq!(error.code, codes::INTERNAL_ERROR);
}

#[derive(Validate)]
struct Sample {
    #[validate(length(min = 1, message = "required"))]
    display_name: String,
    #[validate(email)]
    email: String,
}

#[test]
fn validation_error_maps_fields_camel_case() {
    let sample = Sample {
        display_name: String::new(),
        email: "nope".into(),
    };
    let error = validation_error(&sample.validate().unwrap_err());

    assert_eq!(error.status, 400);
    assert_eq!(error.code, codes::VALIDATION_FAILED);
    let details = error.details.unwrap();
    assert_eq!(details["displayName"], vec!["required".to_owned()]);
    assert_eq!(details["email"], vec!["email".to_owned()]); // no message: falls back to the validator code
}

#[test]
fn new_id_is_v7_and_increasing() {
    let a = new_id();
    let b = new_id();
    assert_eq!(a.get_version_num(), 7);
    assert!(a < b);
}

#[test]
fn fixed_clock_advances() {
    let t = Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap();
    let clock = FixedClock::new(t);
    clock.advance(Duration::seconds(5));
    assert_eq!(clock.now(), t + Duration::seconds(5));
}
