use super::{dto::*, participants};
use crate::shared::{Audit, EmptyResponse};
use axum::{
    extract::{Path, State},
    Extension, Json,
};
use rhenium_auth::CurrentUser;
use rhenium_core::{ApiResponse, AppResult, ContestId, RequestContext, UserId};
use rhenium_infra::{cache::CacheClient, db::PgPool};

#[utoipa::path(
    post, path = "/api/admin/contests/users/resolve", tag = "contest",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    request_body = ResolveContestUsersRequest,
    responses((status = 200, body = ApiResponse<ResolveContestUsersDto>))
)]
pub async fn resolve_users(
    State(pool): State<PgPool>,
    CurrentUser(_actor): CurrentUser,
    Json(request): Json<ResolveContestUsersRequest>,
) -> AppResult<ApiResponse<ResolveContestUsersDto>> {
    Ok(ApiResponse::ok(
        participants::resolve(&pool, request).await?,
    ))
}

#[utoipa::path(
    get, path = "/api/admin/contests/{id}/participants", tag = "contest",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("id" = ContestId, Path)),
    responses((status = 200, body = ApiResponse<Vec<ContestUserDto>>))
)]
pub async fn list_participants(
    State(pool): State<PgPool>,
    CurrentUser(actor): CurrentUser,
    Path(id): Path<ContestId>,
) -> AppResult<ApiResponse<Vec<ContestUserDto>>> {
    Ok(ApiResponse::ok(
        participants::list(&pool, id, &actor).await?,
    ))
}

#[utoipa::path(
    post, path = "/api/admin/contests/{id}/participants", tag = "contest",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("id" = ContestId, Path)),
    request_body = ContestUsersRequest,
    responses((status = 200, body = EmptyResponse))
)]
pub async fn add_participants(
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    CurrentUser(actor): CurrentUser,
    Path(id): Path<ContestId>,
    Extension(context): Extension<RequestContext>,
    Json(request): Json<ContestUsersRequest>,
) -> AppResult<ApiResponse<()>> {
    participants::add(
        &pool,
        &cache,
        id,
        Audit {
            actor: &actor,
            context: &context,
        },
        &request.user_ids,
    )
    .await?;
    Ok(ApiResponse::empty())
}

#[utoipa::path(
    post, path = "/api/admin/contests/{id}/participants/batch-remove", tag = "contest",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("id" = ContestId, Path)),
    request_body = ContestUsersRequest,
    responses((status = 200, body = EmptyResponse))
)]
pub async fn remove_participants(
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    CurrentUser(actor): CurrentUser,
    Path(id): Path<ContestId>,
    Extension(context): Extension<RequestContext>,
    Json(request): Json<ContestUsersRequest>,
) -> AppResult<ApiResponse<()>> {
    participants::remove_many(
        &pool,
        &cache,
        id,
        Audit {
            actor: &actor,
            context: &context,
        },
        &request.user_ids,
    )
    .await?;
    Ok(ApiResponse::empty())
}

#[utoipa::path(
    delete, path = "/api/admin/contests/{id}/participants/{user_id}", tag = "contest",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("id" = ContestId, Path), ("user_id" = UserId, Path)),
    responses((status = 200, body = EmptyResponse))
)]
pub async fn remove_participant(
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    CurrentUser(actor): CurrentUser,
    Path((id, user_id)): Path<(ContestId, UserId)>,
    Extension(context): Extension<RequestContext>,
) -> AppResult<ApiResponse<()>> {
    participants::remove(
        &pool,
        &cache,
        id,
        Audit {
            actor: &actor,
            context: &context,
        },
        user_id,
    )
    .await?;
    Ok(ApiResponse::empty())
}

#[utoipa::path(
    put, path = "/api/admin/contests/{id}/collaborators", tag = "contest",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("id" = ContestId, Path)),
    request_body = ContestUsersRequest,
    responses((status = 200, body = EmptyResponse))
)]
pub async fn replace_collaborators(
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    CurrentUser(actor): CurrentUser,
    Path(id): Path<ContestId>,
    Extension(context): Extension<RequestContext>,
    Json(request): Json<ContestUsersRequest>,
) -> AppResult<ApiResponse<()>> {
    participants::replace_collaborators(
        &pool,
        &cache,
        id,
        Audit {
            actor: &actor,
            context: &context,
        },
        &request.user_ids,
    )
    .await?;
    Ok(ApiResponse::empty())
}
