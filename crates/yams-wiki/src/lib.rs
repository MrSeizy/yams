//! Structural schema and mutation support for the shared memory wiki.

mod brief;
mod capabilities;
mod check;
mod durable;
mod graph;
mod health;
mod index;
mod init;
mod lock;
mod read;
mod schema;
mod write;

/// Safety ceiling for reading existing wiki files (16 MiB) so oversized stored
/// pages (> `yams_core::MAX_FILE_BYTES`) can still be updated without risking OOM.
pub(crate) const MAX_STORED_FILE_BYTES: u64 = 16 * 1024 * 1024;

pub use brief::{
    BriefError, BriefOptions, BriefReport, DEFAULT_BRIEF_BYTES, MAX_BRIEF_BYTES, MIN_BRIEF_BYTES,
    brief_snapshot, brief_wiki,
};
pub use capabilities::{Capabilities, CapabilityContracts, capabilities};
pub use check::{
    CapturedPage, CapturedPageOutcome, CheckError, WikiCheckReport, WikiCompatReport, WikiSnapshot,
    capture_wiki, check_wiki, compat_wiki, validate_wiki,
};
pub use durable::{
    CanonicalDigest, DurableError, ReindexOptions, ReindexResult, canonical_index_digest,
    reindex_wiki,
};
pub use graph::{GraphError, GraphExpansion, GraphPage, expand_snapshot, expand_wiki};
pub use health::{
    DEFAULT_STALE_DAYS, HealthError, HealthFinding, HealthKind, HealthOptions, HealthReport,
    health_snapshot, health_wiki,
};
pub use index::{
    BEGIN_MARKER, END_MARKER, IndexCheck, IndexError, IndexPage, adopt_legacy, check_index,
    parse_index_page, rebuild_index,
};
pub use init::{
    AGENT_POLICY, ApplyExitClass, ApplyOutcome, ApplyResult, INDEX_TEMPLATE, InitConflict,
    InitError, InitInspection, InitManifest, InitMode, InitOperation, InitPlanRequest,
    LAYOUT_VERSION, LayoutClass, MEMORY_GITIGNORE, ManifestEnvelope, NodeKind, NodePrestate,
    OperationKind, PAGE_TEMPLATE, PolicyInspection, ProjectPageRequest, SCHEMA, apply_manifest,
    apply_manifest_classified, canonical_manifest_bytes, inspect_policy, inspect_repository,
    plan_repository, plan_request_from_inspection, sha256,
};
pub use lock::{
    LOCK_NAME, LOCK_TIMEOUT, LockError, LockGuard, LockLease, LockMode, Unisolated,
    UnisolatedReason, acquire_lock, acquire_lock_with_timeout,
};
pub use read::PageReadError;
pub use schema::{
    CreateRequest, Owner, PageType, ParsedWikiPage, RenderedUpdate, SchemaError, Status,
    SupersedeRequest, UpdateRequest, parse_wiki_page, render_create, render_supersede,
    render_update, slugify,
};
pub use write::{WriteResult, write_json};
