//! TiniCut's storage, built on the shared libs (`kernel`, `ddd`, `db`).
//!
//! Layers, the same as the main app but as modules of one crate:
//!
//! - [`domain`]: aggregates (`Project`, `MediaAsset`, `Export`) and repository traits. No SeaORM.
//! - [`application`]: `StudioService` (use cases), validated requests, the error catalog.
//! - [`infra`]: SeaORM entities and repositories wrapping `db::SeaRepository`.
//! - [`migration`]: the schema, written with the schema builder only.
//! - [`bootstrap`]: the one place that names concrete types.
//!
//! What lives where (like a desktop video editor's drafts folder):
//!
//! ```text
//! projects        one row per project: name, format, cover, timeline document (JSON), trash state
//! media           every imported file once (unique path), with probed size / duration / dimensions
//! project_media   a project's media bin: (project, media) pairs, in the order they were added
//! exports         export history per project: output file, format, status, timing
//! ```

pub mod application;
pub mod bootstrap;
pub mod domain;
pub mod infra;
pub mod migration;
#[cfg(feature = "testing")]
pub mod testing;

pub use application::{StudioService, errors, requests};
pub use domain::{Export, ExportStatus, Format, MediaAsset, MediaKind, MediaProbe, Project, ProjectDetails};
