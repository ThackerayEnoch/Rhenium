mod dto;
pub mod export;
mod scoreboard;
mod service;
mod statistics;

pub use dto::*;
pub use scoreboard::{compute_acm_scoreboard, RankSubmission};

use crate::contest::gated_contest_admin_read;
use axum::{
    extract::{rejection::QueryRejection, FromRef, Path, Query, State},
    http::header,
    response::IntoResponse,
    routing::get,
    Router,
};
use rhenium_auth::{CurrentUser, OptionalUser};
use rhenium_core::{ApiResponse, AppError, AppResult, ContestId, ErrorCode, PageQuery};
use rhenium_infra::{cache::CacheClient, db::PgPool};

pub(crate) fn optional_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
{
    Router::new().route("/contests/{id}/rank", get(rank))
}

pub(crate) fn admin_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
{
    gated_contest_admin_read(
        Router::new()
            .route("/contests/{id}/statistics", get(statistics))
            .route(
                "/contests/{id}/statistics/students",
                get(student_statistics),
            )
            .route(
                "/contests/{id}/submissions/export",
                get(export::export_submissions),
            ),
    )
}

#[utoipa::path(
    get, operation_id = "contest_rank", path = "/api/contests/{id}/rank", tag = "contest",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("id" = ContestId, Path)),
    responses((status = 200, body = ApiResponse<ContestRankDto>))
)]
pub async fn rank(
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    OptionalUser(actor): OptionalUser,
    Path(id): Path<ContestId>,
) -> AppResult<ApiResponse<ContestRankDto>> {
    Ok(ApiResponse::ok(
        service::rank(&pool, &cache, id, actor.as_ref()).await?,
    ))
}

#[utoipa::path(
    get, path = "/api/admin/contests/{id}/statistics", tag = "contest",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("id" = ContestId, Path)),
    responses((status = 200, body = ApiResponse<ContestStatisticsDto>))
)]
pub async fn statistics(
    State(pool): State<PgPool>,
    CurrentUser(actor): CurrentUser,
    Path(id): Path<ContestId>,
) -> AppResult<ApiResponse<ContestStatisticsDto>> {
    Ok(ApiResponse::ok(
        statistics::summary(&pool, id, &actor).await?,
    ))
}

#[utoipa::path(
    get, operation_id = "contest_student_statistics",
    path = "/api/admin/contests/{id}/statistics/students", tag = "contest",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(
        ("id" = ContestId, Path),
        ("page" = Option<u32>, Query, description = "Page number, default 1"),
        ("page_size" = Option<u32>, Query, description = "Page size, 1–100, default 20")
    ),
    responses(
        (status = 200, body = ApiResponse<ContestStudentStatisticsPageDto>,
            headers(("Cache-Control" = String, description = "private, no-store"))),
        (status = 400, description = "Invalid pagination"),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Contest management permission required"),
        (status = 404, description = "Contest not found")
    )
)]
pub async fn student_statistics(
    State(pool): State<PgPool>,
    CurrentUser(actor): CurrentUser,
    Path(id): Path<ContestId>,
    query: Result<Query<PageQuery>, QueryRejection>,
) -> AppResult<impl IntoResponse> {
    let Query(query) = query.map_err(|_| AppError::biz(ErrorCode::BadRequest, "分页参数无效"))?;
    let data = statistics::students(&pool, id, &actor, query.validate()?).await?;
    Ok((
        [(header::CACHE_CONTROL, "private, no-store")],
        ApiResponse::ok(data),
    ))
}
