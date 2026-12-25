use async_trait::async_trait;
use kernel::AppResult;

use crate::{AggregateRoot, PageRequest};

/// What every aggregate repository can do. Answers questions and stores aggregates; holds no
/// business rules and no validation.
///
/// To add operations for one aggregate, extend it in the domain crate:
///
/// ```ignore
/// #[async_trait]
/// pub trait UserRepository: Repository<User> {
///     async fn find_by_email(&self, email: &str) -> AppResult<Option<User>>;
/// }
/// ```
///
/// Methods with a body below are defaults built on the others; an implementation may override
/// them with a faster query.
#[async_trait]
pub trait Repository<T: AggregateRoot>: Send + Sync {
    async fn find_by_id(&self, id: T::Id) -> AppResult<Option<T>>;

    /// Ordered by id (UUID v7 ids sort by creation time).
    async fn list(&self, page: PageRequest) -> AppResult<Vec<T>>;

    async fn count(&self) -> AppResult<u64>;

    /// `Ok(false)` when a unique key (id, email, ...) is taken. Relies on the store's unique
    /// constraint, so two concurrent inserts cannot both succeed.
    async fn try_insert(&self, aggregate: &T) -> AppResult<bool>;

    /// Saves the whole aggregate. `Ok(false)` when it no longer exists.
    async fn update(&self, aggregate: &T) -> AppResult<bool>;

    /// `Ok(false)` when there was nothing to delete.
    async fn delete(&self, id: T::Id) -> AppResult<bool>;

    async fn exists(&self, id: T::Id) -> AppResult<bool> {
        Ok(self.find_by_id(id).await?.is_some())
    }
}

/// Implements [`Repository<T>`] for `$ty` by forwarding every method to `self.$field`, which
/// must itself implement `Repository<T>`.
///
/// ```ignore
/// pub struct SeaUserRepository { inner: SeaRepository<user::Entity, User> }
/// ddd::delegate_repository!(SeaUserRepository, User, inner);
/// ```
#[macro_export]
macro_rules! delegate_repository {
    ($ty:ty, $aggregate:ty, $field:ident) => {
        #[$crate::async_trait]
        impl $crate::Repository<$aggregate> for $ty {
            async fn find_by_id(
                &self,
                id: <$aggregate as $crate::Entity>::Id,
            ) -> $crate::__AppResult<Option<$aggregate>> {
                $crate::Repository::<$aggregate>::find_by_id(&self.$field, id).await
            }

            async fn list(&self, page: $crate::PageRequest) -> $crate::__AppResult<Vec<$aggregate>> {
                $crate::Repository::<$aggregate>::list(&self.$field, page).await
            }

            async fn count(&self) -> $crate::__AppResult<u64> {
                $crate::Repository::<$aggregate>::count(&self.$field).await
            }

            async fn try_insert(&self, aggregate: &$aggregate) -> $crate::__AppResult<bool> {
                $crate::Repository::<$aggregate>::try_insert(&self.$field, aggregate).await
            }

            async fn update(&self, aggregate: &$aggregate) -> $crate::__AppResult<bool> {
                $crate::Repository::<$aggregate>::update(&self.$field, aggregate).await
            }

            async fn delete(&self, id: <$aggregate as $crate::Entity>::Id) -> $crate::__AppResult<bool> {
                $crate::Repository::<$aggregate>::delete(&self.$field, id).await
            }

            async fn exists(&self, id: <$aggregate as $crate::Entity>::Id) -> $crate::__AppResult<bool> {
                $crate::Repository::<$aggregate>::exists(&self.$field, id).await
            }
        }
    };
}
