//! `SeaRepository<E, T>`: the generic part of every SeaORM repository. Implements
//! `ddd::Repository<T>` for any table `E` whose model maps to the aggregate `T`.

use std::marker::PhantomData;

use async_trait::async_trait;
use ddd::{AggregateRoot, PageRequest, Repository};
use kernel::AppResult;
use sea_orm::{
    ActiveModelBehavior, ActiveModelTrait, DatabaseConnection, DbErr, EntityTrait, IntoActiveModel, Iterable,
    PaginatorTrait, PrimaryKeyToColumn, PrimaryKeyTrait, QueryOrder, QuerySelect,
};

use crate::{internal, is_unique_violation};

/// Generic CRUD over table `E` for aggregate `T`. Needs two mappings in the infra crate:
/// `impl From<Model> for T` and `impl From<&T> for ActiveModel`.
///
/// An app repository wraps it, forwards the common methods with `ddd::delegate_repository!`,
/// and writes only its own queries with [`db`](Self::db).
pub struct SeaRepository<E, T> {
    db: DatabaseConnection,
    _types: PhantomData<fn() -> (E, T)>,
}

impl<E, T> SeaRepository<E, T> {
    pub fn new(db: DatabaseConnection) -> Self {
        Self {
            db,
            _types: PhantomData,
        }
    }

    /// The connection, for the wrapping repository's own queries.
    pub fn db(&self) -> &DatabaseConnection {
        &self.db
    }
}

#[async_trait]
impl<E, T> Repository<T> for SeaRepository<E, T>
where
    E: EntityTrait,
    T: AggregateRoot + From<E::Model>,
    E::Model: IntoActiveModel<E::ActiveModel> + Sync,
    E::ActiveModel: for<'a> From<&'a T> + ActiveModelTrait<Entity = E> + ActiveModelBehavior + Send,
    <E::PrimaryKey as PrimaryKeyTrait>::ValueType: From<T::Id>,
{
    async fn find_by_id(&self, id: T::Id) -> AppResult<Option<T>> {
        let row = E::find_by_id(id).one(&self.db).await.map_err(internal)?;
        Ok(row.map(T::from))
    }

    async fn list(&self, page: PageRequest) -> AppResult<Vec<T>> {
        let mut query = E::find();
        for key in E::PrimaryKey::iter() {
            query = query.order_by_asc(key.into_column());
        }
        let rows = query
            .offset(page.offset)
            .limit(page.limit)
            .all(&self.db)
            .await
            .map_err(internal)?;
        Ok(rows.into_iter().map(T::from).collect())
    }

    async fn count(&self) -> AppResult<u64> {
        E::find().count(&self.db).await.map_err(internal)
    }

    async fn try_insert(&self, aggregate: &T) -> AppResult<bool> {
        match E::insert(E::ActiveModel::from(aggregate))
            .exec_without_returning(&self.db)
            .await
        {
            Ok(_) => Ok(true),
            Err(err) if is_unique_violation(&err) => Ok(false),
            Err(err) => Err(internal(err)),
        }
    }

    async fn update(&self, aggregate: &T) -> AppResult<bool> {
        match E::update(E::ActiveModel::from(aggregate)).exec(&self.db).await {
            Ok(_) => Ok(true),
            Err(DbErr::RecordNotUpdated) => Ok(false),
            Err(err) => Err(internal(err)),
        }
    }

    async fn delete(&self, id: T::Id) -> AppResult<bool> {
        let result = E::delete_by_id(id).exec(&self.db).await.map_err(internal)?;
        Ok(result.rows_affected > 0)
    }
}
