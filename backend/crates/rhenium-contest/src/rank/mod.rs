mod dto;
mod scoreboard;
mod service;

pub use dto::*;
pub use scoreboard::{compute_acm_scoreboard, RankSubmission};

use crate::contest::gated_contest_admin_read;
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
    Router::new().route("/contests/{id}/rank", get(rank))
}

pub(crate) fn admin_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
{
    gated_contest_admin_read(Router::new().route("/contests/{id}/statistics", get(statistics)))
}

#[utoipa::path(
    get, operation_id = "contest_rank", path = "/api/contests/{id}/rank", tag = "contest",
    security((), ("bearer_auth" = []), ("cookie_auth" = [])),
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
        service::statistics(&pool, id, &actor).await?,
    ))
}
