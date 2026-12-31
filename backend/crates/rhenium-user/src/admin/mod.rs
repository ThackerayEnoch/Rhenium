use crate::shared::{gated_permission, validation_error, EmptyResponse};
mod batch;
pub mod dto;
pub mod import;
mod service;

use self::dto::AdminUserListQuery;
use axum::extract::{rejection::JsonRejection, FromRef, Path, Query, State};
use axum::http::{header::CACHE_CONTROL, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Extension, Json, Router};
use rhenium_auth::{perm, CurrentUser, PasswordPolicyConfig, PolicyGuard, SessionStore};
use rhenium_core::{ApiResponse, AppResult, PageData, RequestContext, UserId};
use rhenium_infra::cache::CacheClient;
use rhenium_infra::db::PgPool;

pub fn routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    PasswordPolicyConfig: FromRef<S>,
    CacheClient: FromRef<S>,
    SessionStore: FromRef<S>,
{
    gated_permission(
        Router::new().route("/users", get(list_users)),
        perm::USER_VIEW_ALL,
    )
    .merge(gated_permission(
        Router::new()
            .route("/users", post(create_user))
            .route("/users/import", post(import_users))
            .route("/users/import/check", post(check_import_users)),
        perm::USER_CREATE,
    ))
    .merge(gated_permission(
        Router::new()
            .route("/users/{id}", put(update_user))
            .route("/users/default-password", get(get_default_password)),
        perm::USER_UPDATE,
    ))
}

#[utoipa::path(get, path = "/api/admin/users", tag = "admin", security(("bearer_auth" = []), ("cookie_auth" = [])), params(("page" = Option<u32>, Query), ("page_size" = Option<u32>, Query), ("keyword" = Option<String>, Query)), responses((status = 200, body = ApiResponse<PageData<dto::AdminUserDto>>)))]
pub async fn list_users(
    State(pool): State<PgPool>,
    CurrentUser(actor): CurrentUser,
    Query(query): Query<AdminUserListQuery>,
) -> AppResult<ApiResponse<PageData<dto::AdminUserDto>>> {
    PolicyGuard::require_permission(&actor, perm::USER_VIEW_ALL)?;
    Ok(ApiResponse::ok(
        service::list_users(pool, actor, query).await?,
    ))
}

#[utoipa::path(post, path = "/api/admin/users", tag = "admin", security(("bearer_auth" = []), ("cookie_auth" = [])), request_body = dto::AdminCreateUserRequest, responses((status = 201, body = ApiResponse<dto::AdminUserDto>)))]
pub async fn create_user(
    State(pool): State<PgPool>,
    State(policy): State<PasswordPolicyConfig>,
    CurrentUser(actor): CurrentUser,
    context: RequestContext,
    Json(request): Json<dto::AdminCreateUserRequest>,
) -> AppResult<(StatusCode, Json<ApiResponse<dto::AdminUserDto>>)> {
    PolicyGuard::require_permission(&actor, perm::USER_CREATE)?;
    Ok((
        StatusCode::CREATED,
        Json(ApiResponse::ok(
            service::create_user(pool, policy, actor, context, request).await?,
        )),
    ))
}

#[utoipa::path(post, path = "/api/admin/users/import", tag = "admin", security(("bearer_auth" = []), ("cookie_auth" = [])), request_body = dto::BatchImportUsersRequest,
    responses(
        (status = 201, body = ApiResponse<dto::BatchImportUsersResponse>, headers(("Cache-Control" = String, description = "no-store"))),
        (status = 400, body = EmptyResponse, description = "Invalid batch or INITIAL_PASSWORD_MODE_UNAVAILABLE"),
        (status = 401, body = EmptyResponse, description = "Authentication required"),
        (status = 403, body = EmptyResponse, description = "Requires user:create and unrestricted session"),
        (status = 409, body = EmptyResponse, description = "Duplicate account identifiers")
    ))]
pub async fn import_users(
    State(pool): State<PgPool>,
    State(policy): State<PasswordPolicyConfig>,
    CurrentUser(actor): CurrentUser,
    context: RequestContext,
    fixed: Option<Extension<import::FixedInitialPassword>>,
    Json(request): Json<dto::BatchImportUsersRequest>,
) -> AppResult<Response> {
    PolicyGuard::require_permission(&actor, perm::USER_CREATE)?;
    Ok((
        StatusCode::CREATED,
        [(CACHE_CONTROL, "no-store")],
        Json(ApiResponse::ok(
            batch::import_users(
                pool,
                policy,
                actor,
                context,
                request,
                fixed.map(|Extension(value)| value).unwrap_or_default(),
            )
            .await?,
        )),
    )
        .into_response())
}

#[utoipa::path(post, path = "/api/admin/users/import/check", tag = "admin", security(("bearer_auth" = []), ("cookie_auth" = [])), request_body = dto::BatchImportConflictCheckRequest,
    responses(
        (status = 200, body = ApiResponse<dto::BatchImportConflictCheckResponse>, headers(("Cache-Control" = String, description = "no-store"))),
        (status = 400, body = EmptyResponse, description = "Invalid batch identifiers or item count"),
        (status = 401, body = EmptyResponse, description = "Authentication required"),
        (status = 403, body = EmptyResponse, description = "Requires user:create and unrestricted session")
    ))]
pub async fn check_import_users(
    State(pool): State<PgPool>,
    CurrentUser(actor): CurrentUser,
    request: Result<Json<dto::BatchImportConflictCheckRequest>, JsonRejection>,
) -> AppResult<Response> {
    PolicyGuard::require_permission(&actor, perm::USER_CREATE)?;
    let Json(request) = request.map_err(|_| validation_error("导入冲突检查请求格式无效"))?;
    Ok((
        [(CACHE_CONTROL, "no-store")],
        Json(ApiResponse::ok(
            batch::check_import_users(&pool, request).await?,
        )),
    )
        .into_response())
}

#[utoipa::path(get, path = "/api/admin/users/default-password", tag = "admin", security(("bearer_auth" = []), ("cookie_auth" = [])),
    responses(
        (status = 200, body = ApiResponse<dto::AdminDefaultPasswordDto>, headers(("Cache-Control" = String, description = "no-store"))),
        (status = 400, body = EmptyResponse, description = "INITIAL_PASSWORD_MODE_UNAVAILABLE"),
        (status = 401, body = EmptyResponse, description = "Authentication required"),
        (status = 403, body = EmptyResponse, description = "Requires user:update and unrestricted session")
    ))]
pub async fn get_default_password(
    State(policy): State<PasswordPolicyConfig>,
    CurrentUser(actor): CurrentUser,
    fixed: Option<Extension<import::FixedInitialPassword>>,
) -> AppResult<Response> {
    PolicyGuard::require_permission(&actor, perm::USER_UPDATE)?;
    let resolved = fixed
        .map(|Extension(value)| value)
        .unwrap_or_default()
        .resolve(policy)?;
    Ok((
        StatusCode::OK,
        [(CACHE_CONTROL, "no-store")],
        Json(ApiResponse::ok(dto::AdminDefaultPasswordDto {
            password: resolved.to_string(),
        })),
    )
        .into_response())
}

#[utoipa::path(put, path = "/api/admin/users/{id}", tag = "admin", security(("bearer_auth" = []), ("cookie_auth" = [])), params(("id" = UserId, Path)), request_body = dto::AdminUpdateUserRequest,
    responses(
        (status = 200, body = ApiResponse<dto::AdminUserDto>),
        (status = 400, body = EmptyResponse, description = "Invalid update or INITIAL_PASSWORD_MODE_UNAVAILABLE"),
        (status = 401, body = EmptyResponse, description = "Authentication required"),
        (status = 403, body = EmptyResponse, description = "Requires user:update and authorization under account role edit rules")
    ))]
#[allow(clippy::too_many_arguments)]
pub async fn update_user(
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    State(sessions): State<SessionStore>,
    State(policy): State<PasswordPolicyConfig>,
    CurrentUser(actor): CurrentUser,
    context: RequestContext,
    Path(id): Path<UserId>,
    fixed: Option<Extension<import::FixedInitialPassword>>,
    Json(request): Json<dto::AdminUpdateUserRequest>,
) -> AppResult<ApiResponse<dto::AdminUserDto>> {
    PolicyGuard::require_permission(&actor, perm::USER_UPDATE)?;
    Ok(ApiResponse::ok(
        service::update_user(
            pool,
            cache,
            sessions,
            policy,
            actor,
            context,
            id,
            request,
            fixed.map(|Extension(value)| value).unwrap_or_default(),
        )
        .await?,
    ))
}
