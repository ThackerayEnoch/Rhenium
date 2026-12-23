mod archive_handlers;
mod dto;
mod mutation_handlers;
mod read_handlers;
mod service;
mod service_helpers;

pub use dto::{
    DownloadQuery, TestcaseDto, TestcasePreviewDto, TestcaseReorderRequest,
    TestcaseReplaceFilesForm, TestcaseUpdate, TestcaseWrite, TestcaseZipUploadForm, UploadQuery,
};

pub use service::{
    export_zip, extract_zip, natural_cmp, next_preview_boundary, preview_bytes,
    validate_testcase_filename, TESTCASE_INLINE_MAX_BYTES, TESTCASE_PREVIEW_MAX_BYTES,
    TESTCASE_ZIP_MAX_ENTRIES,
};

use axum::{
    body::Body,
    extract::{FromRef, Multipart, Path, Query, State},
    http::{header, HeaderValue},
    response::Response,
    routing::{get, post, put},
    Extension, Json, Router,
};
use rhenium_auth::{perm, AuthSession, CurrentUser, PolicyGuard};
use rhenium_core::{ApiResponse, AppError, AppResult, ErrorCode, ProblemId, RequestContext};
use rhenium_infra::{db::PgPool, storage::StoragePaths};

pub use archive_handlers::{__path_replace_files, __path_upload_zip};
pub use archive_handlers::{replace_files, upload_zip};
pub use mutation_handlers::{__path_create, __path_remove, __path_reorder, __path_update};
pub use mutation_handlers::{create, remove, reorder, update};
pub use read_handlers::{__path_download, __path_export, __path_list, __path_preview};
pub use read_handlers::{download, export, list, preview};
pub(crate) use service_helpers::testcase_file_error;

pub(crate) fn admin_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    StoragePaths: FromRef<S>,
{
    crate::shared::gated_permission_prefix(
        Router::new()
            .route("/problems/{id}/testcases", get(list).post(create))
            .route("/problems/{id}/testcases/reorder", put(reorder))
            .route(
                "/problems/{id}/testcases/{case_id}",
                get(preview).put(update).delete(remove),
            )
            .route("/problems/{id}/testcases/{case_id}/download", get(download))
            .route("/problems/{id}/testcases/export", get(export)),
        perm::PROBLEM_TESTCASE_MANAGE,
    )
}

pub(crate) fn upload_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    StoragePaths: FromRef<S>,
{
    crate::shared::gated_permission_prefix(
        Router::new()
            .route("/admin/problems/{id}/testcases/upload", post(upload_zip))
            .route(
                "/admin/problems/{id}/testcases/{case_id}/files",
                put(replace_files),
            ),
        perm::PROBLEM_TESTCASE_MANAGE,
    )
}
