//! Shared building blocks used by every layer. Depends on no web framework and no database library.

pub mod clock;
pub mod error;
pub mod id;
pub mod validation;

pub use clock::{Clock, FixedClock, SystemClock};
pub use error::{AppError, AppResult, codes};
pub use id::new_id;
pub use validation::validation_error;
