mod catalog;
mod dto;
mod management;
mod participants;
mod roster_routes;
mod service;
mod validation;
mod views;

pub use dto::*;
pub use management::*;
pub use roster_routes::*;
pub use validation::{validate_contest, validate_language_intersection, validate_lineup};

use crate::shared::{gated_permission, gated_permission_prefix, EmptyResponse};
use axum::{
    extract::{FromRef, Path, Query, Request, State},
    middleware::Next,
    response::Response,
    routing::{delete, get, post, put},
    Json, Router,
};
use rhenium_auth::{perm, AuthSession, CurrentUser, OptionalUser, PolicyGuard};
use rhenium_core::{ApiResponse, AppError, AppResult, ContestId, ErrorCode, PageData};
use rhenium_infra::{cache::CacheClient, db::PgPool};

pub(crate) fn optional_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
{
    Router::new()
        .route("/contests", get(hall))
        .route("/contests/{id}", get(overview))
}

pub(crate) fn authenticated_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
{
    Router::new().route("/contests/{id}/join", post(join))
}

pub(crate) fn admin_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
{
    gated_contest_admin_read(
        Router::new()
            .route("/contests", get(admin_list))
            .route("/contests/{id}", get(admin_detail))
            .route("/contests/{id}/participants", get(list_participants)),
    )
    .merge(gated_contest_admin_write(
        Router::new().route("/contests/users/resolve", post(resolve_users)),
    ))
    .merge(gated_permission(
        Router::new().route("/contests", post(create)),
        perm::CONTEST_CREATE,
    ))
    .merge(gated_permission_prefix(
        Router::new()
            .route("/contests/{id}", put(update))
            .route("/contests/{id}/participants", post(add_participants))
            .route(
                "/contests/{id}/participants/{user_id}",
                delete(remove_participant),
            )
            .route("/contests/{id}/collaborators", put(replace_collaborators)),
        perm::CONTEST_UPDATE,
    ))
}

pub(crate) fn gated_contest_admin_read<S>(router: Router<S>) -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    router.route_layer(axum::middleware::from_fn(allow_contest_admin_read))
}

pub(crate) fn gated_contest_admin_write<S>(router: Router<S>) -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    router.route_layer(axum::middleware::from_fn(allow_contest_admin_write))
}

async fn allow_contest_admin_read(request: Request, next: Next) -> AppResult<Response> {
    let actor = contest_admin_actor(&request)?;
    let allowed = PolicyGuard::has_permission(actor, perm::CONTEST_CREATE)
        || PolicyGuard::has_permission_prefix(actor, perm::CONTEST_UPDATE)
        || PolicyGuard::has_permission(actor, perm::CONTEST_VIEW_ALL);
    ensure_contest_admin_permission(allowed)?;
    Ok(next.run(request).await)
}

async fn allow_contest_admin_write(request: Request, next: Next) -> AppResult<Response> {
    let actor = contest_admin_actor(&request)?;
    let allowed = PolicyGuard::has_permission(actor, perm::CONTEST_CREATE)
        || PolicyGuard::has_permission_prefix(actor, perm::CONTEST_UPDATE);
    ensure_contest_admin_permission(allowed)?;
    Ok(next.run(request).await)
}

fn contest_admin_actor(request: &Request) -> AppResult<&AuthSession> {
    request
        .extensions()
        .get::<AuthSession>()
        .ok_or_else(|| AppError::biz(ErrorCode::AuthUnauthorized, "请先登录"))
}

fn ensure_contest_admin_permission(allowed: bool) -> AppResult<()> {
    if allowed {
        Ok(())
    } else {
        Err(AppError::biz(ErrorCode::PermForbidden, "无权执行此操作"))
    }
}

#[utoipa::path(
    get, path = "/api/contests", tag = "contest",
    security((), ("bearer_auth" = []), ("cookie_auth" = [])),
    params(ContestHallQuery),
    responses((status = 200, body = ApiResponse<PageData<ContestListItemDto>>))
)]
pub async fn hall(
    State(pool): State<PgPool>,
    OptionalUser(actor): OptionalUser,
    Query(query): Query<ContestHallQuery>,
) -> AppResult<ApiResponse<PageData<ContestListItemDto>>> {
    Ok(ApiResponse::ok(
        catalog::hall(&pool, actor.as_ref(), query).await?,
    ))
}

#[utoipa::path(
    get, path = "/api/contests/{id}", tag = "contest",
    security((), ("bearer_auth" = []), ("cookie_auth" = [])),
    params(("id" = ContestId, Path)),
    responses((status = 200, body = ApiResponse<ContestOverviewDto>))
)]
pub async fn overview(
    State(pool): State<PgPool>,
    OptionalUser(actor): OptionalUser,
    Path(id): Path<ContestId>,
) -> AppResult<ApiResponse<ContestOverviewDto>> {
    Ok(ApiResponse::ok(
        views::overview(&pool, id, actor.as_ref()).await?,
    ))
}

#[utoipa::path(
    post, path = "/api/contests/{id}/join", tag = "contest",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("id" = ContestId, Path)),
    request_body = Option<JoinContestRequest>,
    responses((status = 200, body = EmptyResponse))
)]
pub async fn join(
    CurrentUser(actor): CurrentUser,
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    Path(id): Path<ContestId>,
    request: Option<Json<JoinContestRequest>>,
) -> AppResult<ApiResponse<()>> {
    service::join(
        &pool,
        &cache,
        id,
        &actor,
        request.map(|Json(request)| request).unwrap_or_default(),
    )
    .await?;
    Ok(ApiResponse::empty())
}
