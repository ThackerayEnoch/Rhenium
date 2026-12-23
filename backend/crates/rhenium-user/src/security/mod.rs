use crate::shared::gated_permission;
pub mod dto;
mod ip_strategy_list;
mod service;

use crate::shared::EmptyResponse;
use axum::extract::{FromRef, Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use rhenium_auth::{perm, CurrentUser, PolicyGuard, SessionStore};
use rhenium_core::{ApiResponse, AppResult, CursorPageData, PageData, RequestContext, UserId};
use rhenium_infra::db::PgPool;

pub fn routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    SessionStore: FromRef<S>,
{
    gated_permission(
        Router::new().route("/online-users", get(list_online_users)),
        perm::ONLINE_VIEW,
    )
    .merge(gated_permission(
        Router::new().route(
            "/online-users/{user_id}",
            axum::routing::delete(kick_online_user),
        ),
        perm::ONLINE_DELETE,
    ))
    .merge(gated_permission(
        Router::new().route("/login-logs", get(list_login_logs)),
        perm::LOGIN_LOG_VIEW,
    ))
    .merge(gated_permission(
        Router::new().route("/login-logs/stats", get(login_log_stats)),
        perm::LOGIN_LOG_VIEW,
    ))
    .merge(gated_permission(
        Router::new().route("/ip-strategies", get(list_ip_strategies)),
        perm::WHITELIST_VIEW,
    ))
    .merge(gated_permission(
        Router::new().route("/users/{id}/ip-strategy", get(get_ip_strategy)),
        perm::WHITELIST_VIEW,
    ))
    .merge(gated_permission(
        Router::new().route(
            "/users/{id}/ip-strategy",
            axum::routing::put(update_ip_strategy),
        ),
        perm::WHITELIST_MANAGE,
    ))
    .merge(gated_permission(
        Router::new().route(
            "/ip-strategies/import/parse",
            post(parse_ip_strategy_import),
        ),
        perm::WHITELIST_MANAGE,
    ))
    .merge(gated_permission(
        Router::new().route("/ip-strategies/import", post(import_ip_strategies)),
        perm::WHITELIST_MANAGE,
    ))
}

#[utoipa::path(get,path="/api/admin/online-users",tag="admin",security(("bearer_auth"=[]),("cookie_auth"=[])),params(("page" = Option<u32>, Query), ("page_size" = Option<u32>, Query)),
    responses(
        (status = 200, body = ApiResponse<dto::OnlineUsersPageDto>),
        (status = 401, body = EmptyResponse, description = "Authentication required"),
        (status = 403, body = EmptyResponse, description = "Requires online:view"),
        (status = 500, body = EmptyResponse, description = "Online session snapshot unavailable")
    ))]
pub async fn list_online_users(
    State(pool): State<PgPool>,
    State(sessions): State<SessionStore>,
    CurrentUser(actor): CurrentUser,
    Query(query): Query<dto::OnlineUsersQuery>,
) -> AppResult<ApiResponse<dto::OnlineUsersPageDto>> {
    PolicyGuard::require_permission(&actor, perm::ONLINE_VIEW)?;
    Ok(ApiResponse::ok(
        service::list_online_users(pool, sessions, query).await?,
    ))
}

#[utoipa::path(delete,path="/api/admin/online-users/{user_id}",tag="admin",security(("bearer_auth"=[]),("cookie_auth"=[])),params(("user_id"=UserId,Path)),responses((status=200,body=EmptyResponse)))]
pub async fn kick_online_user(
    State(pool): State<PgPool>,
    State(sessions): State<SessionStore>,
    CurrentUser(actor): CurrentUser,
    context: RequestContext,
    Path(user_id): Path<UserId>,
) -> AppResult<ApiResponse<serde_json::Value>> {
    PolicyGuard::require_permission(&actor, perm::ONLINE_DELETE)?;
    Ok(ApiResponse::ok(
        service::kick_online_user(pool, sessions, actor, context, user_id).await?,
    ))
}

#[utoipa::path(get,path="/api/admin/login-logs",tag="admin",security(("bearer_auth"=[]),("cookie_auth"=[])),params(("cursor" = Option<i64>, Query), ("size" = Option<u32>, Query), ("username" = Option<String>, Query), ("ip" = Option<String>, Query), ("is_success" = Option<bool>, Query)),responses((status=200,body=ApiResponse<CursorPageData<dto::LoginLogDto>>)))]
pub async fn list_login_logs(
    State(pool): State<PgPool>,
    CurrentUser(actor): CurrentUser,
    Query(query): Query<dto::LoginLogQuery>,
) -> AppResult<ApiResponse<CursorPageData<dto::LoginLogDto>>> {
    PolicyGuard::require_permission(&actor, perm::LOGIN_LOG_VIEW)?;
    Ok(ApiResponse::ok(
        service::list_login_logs(pool, query).await?,
    ))
}

#[utoipa::path(get,path="/api/admin/login-logs/stats",tag="admin",security(("bearer_auth"=[]),("cookie_auth"=[])),responses((status=200,body=ApiResponse<dto::LoginLogStatsDto>)))]
pub async fn login_log_stats(
    State(pool): State<PgPool>,
    CurrentUser(actor): CurrentUser,
) -> AppResult<ApiResponse<dto::LoginLogStatsDto>> {
    PolicyGuard::require_permission(&actor, perm::LOGIN_LOG_VIEW)?;
    Ok(ApiResponse::ok(service::login_log_stats(pool).await?))
}

#[utoipa::path(get, path = "/api/admin/ip-strategies", tag = "admin",
    description = "List saved IP strategies. Requires whitelist:view.",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("page" = Option<u32>, Query), ("page_size" = Option<u32>, Query),
        ("keyword" = Option<String>, Query), ("status" = Option<dto::IpStrategyStatus>, Query)),
    responses((status = 200, body = ApiResponse<PageData<dto::IpStrategyListItemDto>>),
        (status = 400, description = "Invalid query"), (status = 401, body = EmptyResponse),
        (status = 403, body = EmptyResponse)))]
pub async fn list_ip_strategies(
    State(pool): State<PgPool>,
    CurrentUser(actor): CurrentUser,
    Query(query): Query<dto::IpStrategyListQuery>,
) -> AppResult<ApiResponse<PageData<dto::IpStrategyListItemDto>>> {
    PolicyGuard::require_permission(&actor, perm::WHITELIST_VIEW)?;
    Ok(ApiResponse::ok(ip_strategy_list::list(&pool, query).await?))
}

#[utoipa::path(get,path="/api/admin/users/{id}/ip-strategy",tag="admin",security(("bearer_auth"=[]),("cookie_auth"=[])),params(("id"=UserId,Path)),responses((status=200,body=ApiResponse<dto::IpStrategyDto>)))]
pub async fn get_ip_strategy(
    State(pool): State<PgPool>,
    CurrentUser(actor): CurrentUser,
    Path(id): Path<UserId>,
) -> AppResult<ApiResponse<dto::IpStrategyDto>> {
    PolicyGuard::require_permission(&actor, perm::WHITELIST_VIEW)?;
    Ok(ApiResponse::ok(service::get_ip_strategy(pool, id).await?))
}

#[utoipa::path(put,path="/api/admin/users/{id}/ip-strategy",tag="admin",security(("bearer_auth"=[]),("cookie_auth"=[])),params(("id"=UserId,Path)),request_body=dto::UpsertUserIpStrategyRequest,
    responses((status=200,body=ApiResponse<dto::IpStrategyDto>), (status=400,body=EmptyResponse),
        (status=401,body=EmptyResponse),(status=403,body=EmptyResponse),(status=404,body=EmptyResponse),
        (status=409,body=EmptyResponse,description="IP_STRATEGY_VERSION_CONFLICT: reload current strategy before retrying")))]
pub async fn update_ip_strategy(
    State(pool): State<PgPool>,
    CurrentUser(actor): CurrentUser,
    context: RequestContext,
    Path(id): Path<UserId>,
    Json(request): Json<dto::UpsertUserIpStrategyRequest>,
) -> AppResult<ApiResponse<dto::IpStrategyDto>> {
    PolicyGuard::require_permission(&actor, perm::WHITELIST_MANAGE)?;
    Ok(ApiResponse::ok(
        service::update_ip_strategy(pool, actor, context, id, request).await?,
    ))
}

#[utoipa::path(post,path="/api/admin/ip-strategies/import/parse",tag="admin",security(("bearer_auth"=[]),("cookie_auth"=[])),request_body=dto::BatchIpStrategyImportRequest,responses((status=200,body=ApiResponse<dto::BatchIpStrategyParseResponse>)))]
pub async fn parse_ip_strategy_import(
    State(pool): State<PgPool>,
    CurrentUser(actor): CurrentUser,
    Json(request): Json<dto::BatchIpStrategyImportRequest>,
) -> AppResult<ApiResponse<dto::BatchIpStrategyParseResponse>> {
    PolicyGuard::require_permission(&actor, perm::WHITELIST_MANAGE)?;
    Ok(ApiResponse::ok(
        service::parse_ip_strategy_import(pool, request).await?,
    ))
}

#[utoipa::path(post,path="/api/admin/ip-strategies/import",tag="admin",security(("bearer_auth"=[]),("cookie_auth"=[])),request_body=dto::BatchIpStrategyImportRequest,responses((status=200,body=ApiResponse<dto::BatchIpStrategyImportResponse>)))]
pub async fn import_ip_strategies(
    State(pool): State<PgPool>,
    CurrentUser(actor): CurrentUser,
    context: RequestContext,
    Json(request): Json<dto::BatchIpStrategyImportRequest>,
) -> AppResult<ApiResponse<dto::BatchIpStrategyImportResponse>> {
    PolicyGuard::require_permission(&actor, perm::WHITELIST_MANAGE)?;
    Ok(ApiResponse::ok(
        service::import_ip_strategies(pool, actor, context, request).await?,
    ))
}
