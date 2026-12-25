//! DDD building blocks every app shares. Depends on no ORM and no web framework, so a domain
//! crate can use it and stay storage-agnostic.
//!
//! - [`Entity`] / [`AggregateRoot`]: things with identity; repositories exist only for roots.
//! - [`Repository<T>`]: the operations every aggregate has. An aggregate's own trait extends it
//!   with named queries (`trait UserRepository: Repository<User> { find_by_email }`).
//! - [`delegate_repository!`]: implements `Repository<T>` for a wrapper by forwarding to a field
//!   (a `db::SeaRepository`, an `InMemoryRepository`), so a concrete repository only writes its
//!   own extra methods.

mod entity;
mod page;
mod repository;
#[cfg(feature = "testing")]
pub mod testing;

pub use entity::{AggregateRoot, Entity};
pub use page::PageRequest;
pub use repository::Repository;

/// Re-exported for [`delegate_repository!`]: callers need not depend on `async-trait` for it.
#[doc(hidden)]
pub use async_trait::async_trait;
#[doc(hidden)]
pub use kernel::AppResult as __AppResult;
