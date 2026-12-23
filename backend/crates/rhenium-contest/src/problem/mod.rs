mod dto;
mod service;

pub use dto::*;

use axum::{
    extract::{FromRef, Path, State},
    routing::get,
    Router,
};
use rhenium_auth::{CurrentUser, OptionalUser};
use rhenium_core::{ApiResponse, AppResult, ContestId};
use rhenium_infra::{cache::CacheClient, db::PgPool};

pub(crate) fn optional_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
{
    Router::new()
        .route("/contests/{id}/problems", get(lineup))
        .route(
            "/contests/{id}/problems/statistics",
            get(contest_problem_statistics),
        )
        .route("/contests/{id}/problems/{seq}", get(contest_problem_detail))
}

#[utoipa::path(
    get, path = "/api/contests/{id}/problems", tag = "contest",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("id" = ContestId, Path)),
    responses((status = 200, body = ApiResponse<Vec<ContestProblemDto>>))
)]
pub async fn lineup(
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    OptionalUser(actor): OptionalUser,
    Path(id): Path<ContestId>,
) -> AppResult<ApiResponse<Vec<ContestProblemDto>>> {
    Ok(ApiResponse::ok(
        service::lineup(&pool, &cache, id, actor.as_ref()).await?,
    ))
}

#[utoipa::path(
    get, path = "/api/contests/{id}/problems/{seq}", tag = "contest",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("id" = ContestId, Path), ("seq" = i32, Path)),
    responses((status = 200, body = ApiResponse<ContestProblemDetailDto>))
)]
pub async fn contest_problem_detail(
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    OptionalUser(actor): OptionalUser,
    Path((id, seq)): Path<(ContestId, i32)>,
) -> AppResult<ApiResponse<ContestProblemDetailDto>> {
    Ok(ApiResponse::ok(
        service::detail(&pool, &cache, id, seq, actor.as_ref()).await?,
    ))
}

#[utoipa::path(
    get, path = "/api/contests/{id}/problems/statistics", tag = "contest",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("id" = ContestId, Path)),
    responses(
        (status = 200, body = ApiResponse<Vec<ContestProblemStatisticsItemDto>>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Contest content unavailable"),
        (status = 404, description = "Contest not found")
    )
)]
pub async fn contest_problem_statistics(
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    CurrentUser(actor): CurrentUser,
    Path(id): Path<ContestId>,
) -> AppResult<ApiResponse<Vec<ContestProblemStatisticsItemDto>>> {
    Ok(ApiResponse::ok(
        service::statistics(&pool, &cache, id, &actor).await?,
    ))
}
