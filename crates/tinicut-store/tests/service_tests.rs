//! Service tests: business rules on in-memory repositories, plus one end-to-end run on SQLite.

use std::sync::Arc;

use chrono::{Duration, TimeZone, Utc};
use kernel::{FixedClock, codes::VALIDATION_FAILED};
use tinicut_store::errors::codes;
use tinicut_store::requests::{
    CreateProjectRequest, FinishExportRequest, FormatInput, ImportProjectRequest, ListProjectsQuery, MediaInput,
    RenameProjectRequest, SaveProjectRequest, StartExportRequest,
};
use tinicut_store::testing::in_memory_service;
use tinicut_store::{ExportStatus, MediaKind, MediaProbe, StudioService};

fn clock() -> Arc<FixedClock> {
    Arc::new(FixedClock::new(Utc.with_ymd_and_hms(2026, 12, 24, 9, 0, 0).unwrap()))
}

fn create(name: &str) -> CreateProjectRequest {
    CreateProjectRequest {
        name: name.into(),
        format: FormatInput::default(),
    }
}

fn media(path: &str, kind: MediaKind) -> MediaInput {
    MediaInput {
        path: path.into(),
        kind,
        probe: MediaProbe::default(),
    }
}

fn save(document: &str, media: Vec<MediaInput>) -> SaveProjectRequest {
    SaveProjectRequest {
        format: FormatInput::default(),
        duration_ms: 11_000,
        cover_path: Some("/m/a.mp4".into()),
        document: document.into(),
        media,
    }
}

async fn names(svc: &dyn StudioService, query: ListProjectsQuery) -> Vec<String> {
    svc.list_projects(query)
        .await
        .unwrap()
        .into_iter()
        .map(|p| p.name)
        .collect()
}

#[tokio::test]
async fn create_validates_and_trims() {
    let svc = in_memory_service(clock());
    let p = svc.create_project(create("  Trip ")).await.unwrap();
    assert_eq!(p.name, "Trip");

    let err = svc.create_project(create("   ")).await.unwrap_err();
    assert_eq!(err.code, VALIDATION_FAILED);
    assert!(err.details.unwrap().contains_key("name"));

    let bad = CreateProjectRequest {
        name: "x".into(),
        format: FormatInput {
            width: 8,
            height: 720,
            fps: 500,
        },
    };
    let details = svc.create_project(bad).await.unwrap_err().details.unwrap();
    assert!(
        details.contains_key("format.width") && details.contains_key("format.fps"),
        "{details:?}"
    );
}

#[tokio::test]
async fn save_writes_document_and_syncs_the_bin() {
    let clock = clock();
    let svc = in_memory_service(clock.clone());
    let p = svc.create_project(create("Trip")).await.unwrap();

    clock.advance(Duration::seconds(5));
    let a = MediaInput {
        probe: MediaProbe {
            duration_ms: Some(6000),
            ..Default::default()
        },
        ..media("/m/a.mp4", MediaKind::Video)
    };
    let saved = svc
        .save_project(p.id, save("{v1}", vec![a.clone(), media("/m/b.wav", MediaKind::Audio)]))
        .await
        .unwrap();
    assert_eq!((saved.document.as_str(), saved.duration_ms), ("{v1}", 11_000));
    assert!(saved.updated_at > p.updated_at);

    // The next save drops b from the bin and adds c; a keeps its id and probe.
    let opened = svc.open_project(p.id).await.unwrap();
    let a_id = opened.media[0].id;
    svc.save_project(
        p.id,
        save(
            "{v2}",
            vec![media("/m/a.mp4", MediaKind::Video), media("/m/c.png", MediaKind::Image)],
        ),
    )
    .await
    .unwrap();
    let opened = svc.open_project(p.id).await.unwrap();
    let paths: Vec<_> = opened.media.iter().map(|m| m.path.as_str()).collect();
    assert_eq!(paths, ["/m/a.mp4", "/m/c.png"]);
    assert_eq!(opened.media[0].id, a_id);
    assert_eq!(
        opened.media[0].probe.duration_ms,
        Some(6000),
        "an unknown probe value does not clear a known one"
    );
    assert_eq!(opened.project.document, "{v2}");
    assert!(opened.project.opened_at.is_some());
}

#[tokio::test]
async fn media_is_shared_between_projects() {
    let svc = in_memory_service(clock());
    let p = svc.create_project(create("P")).await.unwrap();
    let q = svc.create_project(create("Q")).await.unwrap();
    let a1 = svc
        .import_media(p.id, media("/m/a.mp4", MediaKind::Video))
        .await
        .unwrap();
    let a2 = svc
        .import_media(q.id, media("/m/a.mp4", MediaKind::Video))
        .await
        .unwrap();
    assert_eq!(a1.id, a2.id, "one row per file");
    svc.import_media(p.id, media("/m/a.mp4", MediaKind::Video))
        .await
        .unwrap(); // already there: fine

    svc.remove_media(p.id, a1.id).await.unwrap();
    assert!(svc.open_project(p.id).await.unwrap().media.is_empty());
    assert_eq!(svc.open_project(q.id).await.unwrap().media.len(), 1);
    assert_eq!(
        svc.remove_media(p.id, a1.id).await.unwrap_err().code,
        codes::MEDIA_NOT_IN_PROJECT
    );
}

#[tokio::test]
async fn trash_rules() {
    let clock = clock();
    let svc = in_memory_service(clock.clone());
    let p = svc.create_project(create("Old")).await.unwrap();
    clock.advance(Duration::seconds(1));
    svc.create_project(create("New")).await.unwrap();

    assert_eq!(
        svc.delete_project(p.id).await.unwrap_err().code,
        codes::PROJECT_NOT_IN_TRASH
    );
    svc.trash_project(p.id).await.unwrap();
    svc.trash_project(p.id).await.unwrap(); // idempotent
    assert_eq!(names(svc.as_ref(), ListProjectsQuery::default()).await, ["New"]);
    assert_eq!(
        names(
            svc.as_ref(),
            ListProjectsQuery {
                trashed: true,
                ..Default::default()
            }
        )
        .await,
        ["Old"]
    );

    assert_eq!(svc.open_project(p.id).await.unwrap_err().code, codes::PROJECT_IN_TRASH);
    assert_eq!(
        svc.save_project(p.id, save("{}", vec![])).await.unwrap_err().code,
        codes::PROJECT_IN_TRASH
    );

    clock.advance(Duration::seconds(1));
    svc.restore_project(p.id).await.unwrap();
    assert_eq!(
        names(svc.as_ref(), ListProjectsQuery::default()).await,
        ["Old", "New"],
        "restored = changed now"
    );

    svc.trash_project(p.id).await.unwrap();
    svc.delete_project(p.id).await.unwrap();
    assert_eq!(svc.open_project(p.id).await.unwrap_err().code, codes::PROJECT_NOT_FOUND);
}

#[tokio::test]
async fn rename_duplicate_and_search() {
    let svc = in_memory_service(clock());
    let p = svc.create_project(create("Trip")).await.unwrap();
    svc.save_project(p.id, save("{doc}", vec![media("/m/a.mp4", MediaKind::Video)]))
        .await
        .unwrap();

    let renamed = svc
        .rename_project(
            p.id,
            RenameProjectRequest {
                name: " Japan trip ".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(renamed.name, "Japan trip");
    let copy = svc.duplicate_project(p.id).await.unwrap();
    assert_eq!(copy.name, "Japan trip (copy)");
    let opened = svc.open_project(copy.id).await.unwrap();
    assert_eq!((opened.project.document.as_str(), opened.media.len()), ("{doc}", 1));

    let search = |s: &str| ListProjectsQuery {
        search: Some(s.into()),
        ..Default::default()
    };
    assert_eq!(names(svc.as_ref(), search("COPY")).await, ["Japan trip (copy)"]);
    assert_eq!(
        names(svc.as_ref(), search("  ")).await.len(),
        2,
        "blank search = everything"
    );
    let bad = ListProjectsQuery {
        page: 0,
        ..Default::default()
    };
    assert_eq!(svc.list_projects(bad).await.unwrap_err().code, VALIDATION_FAILED);
}

#[tokio::test]
async fn import_returns_the_same_project_for_the_same_file() {
    let svc = in_memory_service(clock());
    let req = ImportProjectRequest {
        source_path: "/p/demo.json".into(),
        name: "demo".into(),
        content: save("{imported}", vec![media("/m/a.mp4", MediaKind::Video)]),
    };
    let first = svc.import_project(req.clone()).await.unwrap();
    assert_eq!(svc.open_project(first.id).await.unwrap().media.len(), 1);
    svc.save_project(first.id, save("{edited}", vec![])).await.unwrap();

    let again = svc.import_project(req).await.unwrap();
    assert_eq!(again.id, first.id);
    assert_eq!(again.document, "{edited}", "importing again keeps the edits");
}

#[tokio::test]
async fn export_lifecycle() {
    let clock = clock();
    let svc = in_memory_service(clock.clone());
    let p = svc.create_project(create("P")).await.unwrap();
    let start = || StartExportRequest {
        output_path: "/out/p.mp4".into(),
        format: FormatInput::default(),
    };
    let e = svc.start_export(p.id, start()).await.unwrap();
    assert_eq!(e.status, ExportStatus::Running);

    let running = FinishExportRequest {
        status: ExportStatus::Running,
        error: None,
    };
    assert_eq!(
        svc.finish_export(e.id, running).await.unwrap_err().code,
        codes::EXPORT_STATUS_INVALID
    );

    clock.advance(Duration::milliseconds(4200));
    let done = svc
        .finish_export(
            e.id,
            FinishExportRequest {
                status: ExportStatus::Done,
                error: Some("ignored".into()),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (done.status, done.error.clone(), done.elapsed_ms()),
        (ExportStatus::Done, None, Some(4200))
    );
    let again = FinishExportRequest {
        status: ExportStatus::Cancelled,
        error: None,
    };
    assert_eq!(
        svc.finish_export(e.id, again).await.unwrap_err().code,
        codes::EXPORT_ALREADY_FINISHED
    );

    clock.advance(Duration::seconds(1));
    let second = svc.start_export(p.id, start()).await.unwrap();
    let list = svc.list_exports(p.id).await.unwrap();
    assert_eq!(list.iter().map(|e| e.id).collect::<Vec<_>>(), [second.id, e.id]);
    assert_eq!(
        svc.start_export(uuid::Uuid::nil(), start()).await.unwrap_err().code,
        codes::PROJECT_NOT_FOUND
    );
}

/// The same flow through `bootstrap::open` on a real SQLite file, as the app uses it.
#[tokio::test]
async fn end_to_end_on_sqlite() {
    let dir = std::env::temp_dir().join(format!("tinicut-store-{}", uuid::Uuid::now_v7()));
    std::fs::create_dir_all(&dir).unwrap();
    let url = format!("sqlite://{}?mode=rwc", dir.join("studio.db").display());

    let svc = tinicut_store::bootstrap::open(&url).await.unwrap();
    let p = svc.create_project(create("Trip")).await.unwrap();
    svc.save_project(p.id, save("{doc}", vec![media("/m/a.mp4", MediaKind::Video)]))
        .await
        .unwrap();
    let e = svc
        .start_export(
            p.id,
            StartExportRequest {
                output_path: "/out/t.mp4".into(),
                format: FormatInput::default(),
            },
        )
        .await
        .unwrap();
    svc.finish_export(
        e.id,
        FinishExportRequest {
            status: ExportStatus::Failed,
            error: Some("boom".into()),
        },
    )
    .await
    .unwrap();
    drop(svc);

    // Reopen: migrations are idempotent and the data is still there.
    let svc = tinicut_store::bootstrap::open(&url).await.unwrap();
    let opened = svc.open_project(p.id).await.unwrap();
    assert_eq!((opened.project.document.as_str(), opened.media.len()), ("{doc}", 1));
    assert_eq!(svc.list_exports(p.id).await.unwrap()[0].error.as_deref(), Some("boom"));

    svc.trash_project(p.id).await.unwrap();
    svc.delete_project(p.id).await.unwrap();
    assert!(
        svc.list_projects(ListProjectsQuery {
            trashed: true,
            ..Default::default()
        })
        .await
        .unwrap()
        .is_empty()
    );
    std::fs::remove_dir_all(&dir).ok();
}
