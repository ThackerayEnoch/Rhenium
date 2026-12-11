mod detail;
mod dto;
mod list;

use axum::extract::{Path, Query, State};
use rhenium_auth::OptionalUser;
use rhenium_core::{ApiResponse, AppResult, CursorPageData, SubmissionId};
use rhenium_infra::cache::CacheClient;
use sqlx::PgPool;

pub use dto::{
    SubmissionCaseDto, SubmissionDetailDto, SubmissionListItemDto, SubmissionListQuery,
    SubmissionStatusDto,
};

#[utoipa::path(
    get, path = "/api/submissions", tag = "submission", params(SubmissionListQuery),
    security((), ("bearer_auth" = []), ("cookie_auth" = [])),
    responses(
        (status = 200, description = "Submission page", body = ApiResponse<CursorPageData<SubmissionListItemDto>>),
        (status = 400, description = "Invalid filters or cursor"),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Contest access forbidden"),
        (status = 404, description = "Contest missing"),
        (status = 500, description = "Internal error")
    )
)]
pub async fn list_submissions(
    OptionalUser(actor): OptionalUser,
    State(pool): State<PgPool>,
    Query(query): Query<SubmissionListQuery>,
) -> AppResult<ApiResponse<CursorPageData<SubmissionListItemDto>>> {
    Ok(ApiResponse::ok(
        list::list(&pool, actor.as_ref(), query).await?,
    ))
}

#[utoipa::path(
    get, path = "/api/submissions/{id}", tag = "submission", params(("id" = SubmissionId, Path)),
    security((), ("bearer_auth" = []), ("cookie_auth" = [])),
    responses(
        (status = 200, description = "Submission detail", body = ApiResponse<SubmissionDetailDto>),
        (status = 400, description = "Invalid submission ID"),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Submission access forbidden"),
        (status = 404, description = "Submission or contest missing"),
        (status = 500, description = "Internal error")
    )
)]
pub async fn submission_detail(
    OptionalUser(actor): OptionalUser,
    State(pool): State<PgPool>,
    Path(id): Path<SubmissionId>,
) -> AppResult<ApiResponse<SubmissionDetailDto>> {
    Ok(ApiResponse::ok(
        detail::detail(&pool, actor.as_ref(), id).await?,
    ))
}

#[utoipa::path(
    get, path = "/api/submissions/{id}/status", tag = "submission", params(("id" = SubmissionId, Path)),
    security((), ("bearer_auth" = []), ("cookie_auth" = [])),
    responses(
        (status = 200, description = "Submission progress", body = ApiResponse<SubmissionStatusDto>),
        (status = 400, description = "Invalid submission ID"),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Submission access forbidden"),
        (status = 404, description = "Submission or contest missing"),
        (status = 500, description = "Internal error")
    )
)]
pub async fn submission_status(
    OptionalUser(actor): OptionalUser,
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    Path(id): Path<SubmissionId>,
) -> AppResult<ApiResponse<SubmissionStatusDto>> {
    Ok(ApiResponse::ok(
        detail::status(&pool, &cache, actor.as_ref(), id).await?,
    ))
}
