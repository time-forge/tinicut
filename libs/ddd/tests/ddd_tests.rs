use ddd::testing::InMemoryRepository;
use ddd::{AggregateRoot, Entity, PageRequest, Repository};

#[derive(Clone, Debug, PartialEq)]
struct Note {
    id: u32,
    slug: String,
}

impl Entity for Note {
    type Id = u32;
    fn id(&self) -> u32 {
        self.id
    }
}
impl AggregateRoot for Note {}

fn note(id: u32, slug: &str) -> Note {
    Note { id, slug: slug.into() }
}

/// A wrapper with one extra method, the way an app repository is written.
struct NoteRepo {
    inner: InMemoryRepository<Note>,
}
ddd::delegate_repository!(NoteRepo, Note, inner);

impl NoteRepo {
    fn find_by_slug(&self, slug: &str) -> Option<Note> {
        self.inner.find_first(|n| n.slug == slug)
    }
}

#[test]
fn page_request_from_page_number() {
    assert_eq!(PageRequest::new(1, 20), PageRequest { offset: 0, limit: 20 });
    assert_eq!(PageRequest::new(3, 20), PageRequest { offset: 40, limit: 20 });
    assert_eq!(PageRequest::new(0, 20).offset, 0);
    assert_eq!(PageRequest::new(u64::MAX, u64::MAX).offset, u64::MAX); // saturates, no panic
}

#[tokio::test]
async fn crud_and_default_exists() {
    let repo = InMemoryRepository::<Note>::new();
    assert!(repo.try_insert(&note(1, "a")).await.unwrap());
    assert!(!repo.try_insert(&note(1, "b")).await.unwrap(), "same id");
    assert!(repo.exists(1).await.unwrap());
    assert!(repo.update(&note(1, "changed")).await.unwrap());
    assert_eq!(repo.find_by_id(1).await.unwrap().unwrap().slug, "changed");
    assert!(!repo.update(&note(9, "x")).await.unwrap());
    assert!(repo.delete(1).await.unwrap());
    assert!(!repo.delete(1).await.unwrap());
    assert!(!repo.exists(1).await.unwrap());
}

#[tokio::test]
async fn unique_key_and_paging_in_id_order() {
    let repo = InMemoryRepository::<Note>::new().unique_by(|n| n.slug.clone());
    for (id, slug) in [(3, "c"), (1, "a"), (2, "b")] {
        assert!(repo.try_insert(&note(id, slug)).await.unwrap());
    }
    assert!(!repo.try_insert(&note(4, "a")).await.unwrap(), "slug taken");
    let ids: Vec<_> = repo
        .list(PageRequest::new(1, 2))
        .await
        .unwrap()
        .iter()
        .map(|n| n.id)
        .collect();
    assert_eq!(ids, [1, 2]);
    assert_eq!(repo.count().await.unwrap(), 3);
}

#[tokio::test]
async fn delegate_macro_forwards_and_extra_methods_work() {
    let repo = NoteRepo {
        inner: InMemoryRepository::new(),
    };
    assert!(repo.try_insert(&note(1, "a")).await.unwrap());
    assert_eq!(repo.count().await.unwrap(), 1);
    assert_eq!(repo.find_by_slug("a"), Some(note(1, "a")));
    let dyn_repo: &dyn Repository<Note> = &repo;
    assert!(dyn_repo.exists(1).await.unwrap(), "usable as a trait object");
}
