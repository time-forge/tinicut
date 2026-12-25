use std::fmt::Debug;
use std::hash::Hash;

/// Something with an identity that stays the same while its other fields change.
pub trait Entity: Clone + Send + Sync + 'static {
    type Id: Copy + Eq + Hash + Ord + Debug + Send + Sync + 'static;

    fn id(&self) -> Self::Id;
}

/// The entry point of a consistency boundary. Only aggregate roots get a repository; child
/// entities are loaded and saved through their root.
pub trait AggregateRoot: Entity {}
