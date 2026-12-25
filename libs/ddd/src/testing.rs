//! A [`Repository<T>`] in memory with the same semantics as a database one, for service tests.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};

use async_trait::async_trait;
use kernel::AppResult;

use crate::{AggregateRoot, PageRequest, Repository};

type UniqueKey<T> = Box<dyn Fn(&T) -> String + Send + Sync>;

pub struct InMemoryRepository<T: AggregateRoot> {
    items: Mutex<BTreeMap<T::Id, T>>,
    unique: Vec<UniqueKey<T>>,
}

impl<T: AggregateRoot> Default for InMemoryRepository<T> {
    fn default() -> Self {
        Self {
            items: Mutex::new(BTreeMap::new()),
            unique: Vec::new(),
        }
    }
}

impl<T: AggregateRoot> InMemoryRepository<T> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Like a unique index: `try_insert` returns `false` when another item has the same key.
    pub fn unique_by(mut self, key: impl Fn(&T) -> String + Send + Sync + 'static) -> Self {
        self.unique.push(Box::new(key));
        self
    }

    /// The first item matching `predicate`, in id order: the building block for an aggregate's
    /// own queries (`find_by_email`).
    pub fn find_first(&self, predicate: impl Fn(&T) -> bool) -> Option<T> {
        self.lock().values().find(|item| predicate(item)).cloned()
    }

    fn lock(&self) -> MutexGuard<'_, BTreeMap<T::Id, T>> {
        self.items.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn clashes(&self, items: &BTreeMap<T::Id, T>, candidate: &T) -> bool {
        items
            .values()
            .filter(|other| other.id() != candidate.id())
            .any(|other| self.unique.iter().any(|key| key(other) == key(candidate)))
    }
}

#[async_trait]
impl<T: AggregateRoot> Repository<T> for InMemoryRepository<T> {
    async fn find_by_id(&self, id: T::Id) -> AppResult<Option<T>> {
        Ok(self.lock().get(&id).cloned())
    }

    async fn list(&self, page: PageRequest) -> AppResult<Vec<T>> {
        let skip = usize::try_from(page.offset).unwrap_or(usize::MAX);
        let take = usize::try_from(page.limit).unwrap_or(usize::MAX);
        Ok(self.lock().values().skip(skip).take(take).cloned().collect())
    }

    async fn count(&self) -> AppResult<u64> {
        Ok(self.lock().len() as u64)
    }

    async fn try_insert(&self, aggregate: &T) -> AppResult<bool> {
        let mut items = self.lock();
        if items.contains_key(&aggregate.id()) || self.clashes(&items, aggregate) {
            return Ok(false);
        }
        items.insert(aggregate.id(), aggregate.clone());
        Ok(true)
    }

    async fn update(&self, aggregate: &T) -> AppResult<bool> {
        let mut items = self.lock();
        if !items.contains_key(&aggregate.id()) {
            return Ok(false);
        }
        items.insert(aggregate.id(), aggregate.clone());
        Ok(true)
    }

    async fn delete(&self, id: T::Id) -> AppResult<bool> {
        Ok(self.lock().remove(&id).is_some())
    }
}
