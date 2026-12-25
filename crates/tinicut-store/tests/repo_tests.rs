//! Repository tests on every test database (SQLite always, Postgres with TEST_POSTGRES_URL).

use chrono::{DateTime, Duration, TimeZone, Utc};
use db::testing::{TestDb, test_databases};
use ddd::{PageRequest, Repository};
use sea_orm_migration::MigratorTrait;
use tinicut_store::domain::{ExportRepository, MediaRepository, ProjectContent, ProjectFilter, ProjectRepository};
use tinicut_store::infra::{SeaExportRepository, SeaMediaRepository, SeaProjectRepository};
use tinicut_store::migration::Migrator;
use tinicut_store::{Export, ExportStatus, Format, MediaAsset, MediaKind, MediaProbe, Project};

struct Repos {
    db: TestDb,
    projects: SeaProjectRepository,
    media: SeaMediaRepository,
    exports: SeaExportRepository,
}

async fn repos() -> Vec<Repos> {
    let mut out = Vec::new();
    for db in test_databases().await {
        Migrator::up(&db.conn, None).await.expect("migrate");
        out.push(Repos {
            projects: SeaProjectRepository::new(db.conn.clone()),
            media: SeaMediaRepository::new(db.conn.clone()),
            exports: SeaExportRepository::new(db.conn.clone()),
            db,
        });
    }
    out
}

fn t(s: i64) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap() + Duration::seconds(s) + Duration::nanoseconds(123_456_789)
}

const ALL: PageRequest = PageRequest { offset: 0, limit: 100 };

#[tokio::test]
async fn project_roundtrips_every_field() {
    for r in repos().await {
        let mut p = Project::new(
            "Trip",
            Format {
                width: 1080,
                height: 1920,
                fps: 60,
            },
            t(0),
        );
        p.save(
            ProjectContent {
                format: Format {
                    width: 1080,
                    height: 1920,
                    fps: 60,
                },
                duration_ms: 12_500,
                cover_path: Some("/m/a.mp4".into()),
                document: "{\"layers\":[]}".repeat(500),
            },
            t(1),
        );
        p.source_path = Some("/p/trip.json".into());
        p.mark_opened(t(2));
        p.trash(t(3));
        assert!(r.projects.try_insert(&p).await.unwrap(), "{}", r.db.name);
        assert_eq!(
            r.projects.find_by_id(p.id).await.unwrap(),
            Some(p.clone()),
            "{}",
            r.db.name
        );
        assert_eq!(
            r.projects.find_by_source("/p/trip.json").await.unwrap(),
            Some(p),
            "{}",
            r.db.name
        );
    }
}

#[tokio::test]
async fn source_path_is_unique_but_null_is_not() {
    for r in repos().await {
        let mut a = Project::new("A", Format::default(), t(0));
        a.source_path = Some("/p/x.json".into());
        let mut b = Project::new("B", Format::default(), t(0));
        b.source_path = a.source_path.clone();
        assert!(r.projects.try_insert(&a).await.unwrap());
        assert!(!r.projects.try_insert(&b).await.unwrap(), "{}", r.db.name);
        for name in ["C", "D"] {
            assert!(
                r.projects
                    .try_insert(&Project::new(name, Format::default(), t(0)))
                    .await
                    .unwrap(),
                "{}",
                r.db.name
            );
        }
        assert_eq!(r.projects.count().await.unwrap(), 3);
    }
}

#[tokio::test]
async fn list_recent_filters_and_sorts() {
    for r in repos().await {
        let mut old = Project::new("Holiday 2025", Format::default(), t(0));
        let new = Project::new("Product demo", Format::default(), t(10));
        let mut trashed = Project::new("holiday draft", Format::default(), t(5));
        trashed.trash(t(6));
        let mut odd = Project::new("100%_done", Format::default(), t(1));
        old.rename("Holiday 2025", t(20)); // most recent edit
        odd.rename("100%_done", t(2));
        for p in [&old, &new, &trashed, &odd] {
            r.projects.try_insert(p).await.unwrap();
        }

        let names = |list: Vec<Project>| list.into_iter().map(|p| p.name).collect::<Vec<_>>();
        let regular = r.projects.list_recent(&ProjectFilter::default(), ALL).await.unwrap();
        assert_eq!(
            names(regular),
            ["Holiday 2025", "Product demo", "100%_done"],
            "{}",
            r.db.name
        );

        let trash = ProjectFilter {
            trashed: true,
            ..Default::default()
        };
        assert_eq!(
            names(r.projects.list_recent(&trash, ALL).await.unwrap()),
            ["holiday draft"]
        );

        let search = ProjectFilter {
            name_contains: Some("HOLIDAY".into()),
            ..Default::default()
        };
        assert_eq!(
            names(r.projects.list_recent(&search, ALL).await.unwrap()),
            ["Holiday 2025"],
            "{}",
            r.db.name
        );

        // LIKE wildcards in the term are literal.
        let percent = ProjectFilter {
            name_contains: Some("0%_".into()),
            ..Default::default()
        };
        assert_eq!(
            names(r.projects.list_recent(&percent, ALL).await.unwrap()),
            ["100%_done"],
            "{}",
            r.db.name
        );
        let underscore = ProjectFilter {
            name_contains: Some("y_".into()),
            ..Default::default()
        };
        assert!(
            r.projects.list_recent(&underscore, ALL).await.unwrap().is_empty(),
            "{}",
            r.db.name
        );

        let page2 = r
            .projects
            .list_recent(&ProjectFilter::default(), PageRequest::new(2, 2))
            .await
            .unwrap();
        assert_eq!(names(page2), ["100%_done"]);
    }
}

#[tokio::test]
async fn media_path_is_unique_and_probe_roundtrips() {
    for r in repos().await {
        let probe = MediaProbe {
            size_bytes: Some(1 << 40),
            duration_ms: Some(6000),
            width: Some(1920),
            height: Some(1080),
        };
        let a = MediaAsset::new("/m/a.mp4", MediaKind::Video, probe, t(0));
        assert!(r.media.try_insert(&a).await.unwrap());
        assert!(
            !r.media
                .try_insert(&MediaAsset::new("/m/a.mp4", MediaKind::Video, probe, t(0)))
                .await
                .unwrap(),
            "{}",
            r.db.name
        );
        assert_eq!(
            r.media.find_by_path("/m/a.mp4").await.unwrap(),
            Some(a.clone()),
            "{}",
            r.db.name
        );

        let mut img = MediaAsset::new("/m/b.png", MediaKind::Image, MediaProbe::default(), t(0));
        r.media.try_insert(&img).await.unwrap();
        img.merge_probe(
            MediaProbe {
                width: Some(320),
                height: Some(180),
                ..Default::default()
            },
            t(1),
        );
        assert!(r.media.update(&img).await.unwrap());
        assert_eq!(r.media.find_by_id(img.id).await.unwrap(), Some(img), "{}", r.db.name);
    }
}

#[tokio::test]
async fn bin_links_are_unique_ordered_and_cascade() {
    for r in repos().await {
        let p = Project::new("P", Format::default(), t(0));
        let q = Project::new("Q", Format::default(), t(0));
        r.projects.try_insert(&p).await.unwrap();
        r.projects.try_insert(&q).await.unwrap();
        let (a, b) = (
            MediaAsset::new("/m/a.mp4", MediaKind::Video, MediaProbe::default(), t(0)),
            MediaAsset::new("/m/b.wav", MediaKind::Audio, MediaProbe::default(), t(0)),
        );
        r.media.try_insert(&a).await.unwrap();
        r.media.try_insert(&b).await.unwrap();

        assert!(r.media.link(p.id, b.id, t(1)).await.unwrap());
        assert!(r.media.link(p.id, a.id, t(2)).await.unwrap());
        assert!(!r.media.link(p.id, a.id, t(3)).await.unwrap(), "{}", r.db.name);
        assert!(r.media.link(q.id, a.id, t(1)).await.unwrap());
        let ids = |list: Vec<MediaAsset>| list.into_iter().map(|m| m.id).collect::<Vec<_>>();
        assert_eq!(
            ids(r.media.list_by_project(p.id).await.unwrap()),
            [b.id, a.id],
            "{}",
            r.db.name
        );

        assert!(r.media.unlink(p.id, b.id).await.unwrap());
        assert!(!r.media.unlink(p.id, b.id).await.unwrap());

        // Deleting a project drops its links (foreign key cascade) but keeps the media rows.
        let export = Export::start(p.id, "/out/p.mp4", Format::default(), t(4));
        r.exports.try_insert(&export).await.unwrap();
        assert!(r.projects.delete(p.id).await.unwrap());
        assert!(r.media.list_by_project(p.id).await.unwrap().is_empty(), "{}", r.db.name);
        assert_eq!(r.exports.count().await.unwrap(), 0, "{}: exports cascade", r.db.name);
        assert_eq!(r.media.count().await.unwrap(), 2);
        assert_eq!(ids(r.media.list_by_project(q.id).await.unwrap()), [a.id]);
    }
}

#[tokio::test]
async fn link_to_missing_project_is_rejected() {
    for r in repos().await {
        let a = MediaAsset::new("/m/a.mp4", MediaKind::Video, MediaProbe::default(), t(0));
        r.media.try_insert(&a).await.unwrap();
        assert!(
            r.media.link(uuid::Uuid::nil(), a.id, t(0)).await.is_err(),
            "{}: foreign keys are on",
            r.db.name
        );
    }
}

#[tokio::test]
async fn exports_roundtrip_and_list_newest_first() {
    for r in repos().await {
        let p = Project::new("P", Format::default(), t(0));
        r.projects.try_insert(&p).await.unwrap();
        let mut first = Export::start(p.id, "/out/1.mp4", Format::default(), t(1));
        first.finish(ExportStatus::Failed, Some("encoder missing"), t(2));
        let second = Export::start(
            p.id,
            "/out/2.mp4",
            Format {
                width: 1920,
                height: 1080,
                fps: 60,
            },
            t(3),
        );
        for e in [&first, &second] {
            r.exports.try_insert(e).await.unwrap();
        }
        let list = r.exports.list_by_project(p.id, 10).await.unwrap();
        assert_eq!(list, [second.clone(), first], "{}", r.db.name);
        assert_eq!(r.exports.list_by_project(p.id, 1).await.unwrap(), [second]);
    }
}
