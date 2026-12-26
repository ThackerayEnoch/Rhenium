use crate::shared::{gated_permission, max_role_rank};
pub mod dto;
mod service;

use crate::shared::{EmptyResponse, RoleBadgeDto};
use axum::extract::{FromRef, Path, Query, State};
use axum::middleware;
use axum::routing::{get, put};
use axum::{Json, Router};
use rhenium_auth::{perm, role, AuthSession, CurrentUser, PolicyGuard, SessionStore};
use rhenium_core::{ApiResponse, AppResult, PageData, PageQuery, RequestContext, UserId};
use rhenium_infra::cache::CacheClient;
use rhenium_infra::db::PgPool;
use std::collections::HashSet;

pub fn routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
    SessionStore: FromRef<S>,
{
    gated_prefix(
        Router::new().route("/roles", get(list_roles)),
        perm::ROLE_VIEW,
    )
    .merge(gated_permission(
        Router::new().route("/roles/{id}/permissions", get(get_role_permissions)),
        perm::ROLE_VIEW_ALL,
    ))
    .merge(gated_permission(
        Router::new().route("/roles/{id}/permissions", put(update_role_permissions)),
        perm::ROLE_UPDATE,
    ))
    .merge(gated_permission(
        Router::new().route("/roles/{id}/users", get(list_role_users)),
        perm::ROLE_VIEW_ALL,
    ))
    .merge(gated_permission(
        Router::new().route("/users/{id}/roles", put(update_user_roles)),
        perm::ROLE_ASSIGN,
    ))
    .merge(gated_permission(
        Router::new().route("/permissions", get(list_permissions)),
        perm::PERM_VIEW,
    ))
}

fn gated_prefix<S>(router: Router<S>, prefix: &'static str) -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    router.route_layer(middleware::from_fn_with_state(
        prefix,
        rhenium_auth::require_permission_prefix_middleware,
    ))
}

#[utoipa::path(get, path = "/api/admin/roles", tag = "admin", security(("bearer_auth" = []), ("cookie_auth" = [])), responses((status = 200, body = ApiResponse<Vec<dto::RoleDto>>)))]
pub async fn list_roles(
    State(pool): State<PgPool>,
    CurrentUser(actor): CurrentUser,
) -> AppResult<ApiResponse<Vec<dto::RoleDto>>> {
    PolicyGuard::require_permission_prefix(&actor, perm::ROLE_VIEW)?;
    Ok(ApiResponse::ok(service::list_roles(pool, actor).await?))
}

#[utoipa::path(get, path = "/api/admin/roles/{id}/permissions", tag = "admin", security(("bearer_auth" = []), ("cookie_auth" = [])), params(("id" = i64, Path)), responses((status = 200, body = ApiResponse<Vec<dto::PermissionDto>>)))]
pub async fn get_role_permissions(
    State(pool): State<PgPool>,
    CurrentUser(actor): CurrentUser,
    Path(id): Path<i64>,
) -> AppResult<ApiResponse<Vec<dto::PermissionDto>>> {
    PolicyGuard::require_permission(&actor, perm::ROLE_VIEW_ALL)?;
    Ok(ApiResponse::ok(
        service::get_role_permissions(pool, id).await?,
    ))
}

#[utoipa::path(put, path = "/api/admin/roles/{id}/permissions", tag = "admin", security(("bearer_auth" = []), ("cookie_auth" = [])), params(("id" = i64, Path)), request_body = dto::UpdateRolePermissionsRequest, responses((status = 200, body = ApiResponse<Vec<dto::PermissionDto>>)))]
pub async fn update_role_permissions(
    Path(id): Path<i64>,
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    State(sessions): State<SessionStore>,
    CurrentUser(actor): CurrentUser,
    context: RequestContext,
    Json(request): Json<dto::UpdateRolePermissionsRequest>,
) -> AppResult<ApiResponse<Vec<dto::PermissionDto>>> {
    PolicyGuard::require_permission(&actor, perm::ROLE_UPDATE)?;
    Ok(ApiResponse::ok(
        service::update_role_permissions(pool, cache, sessions, actor, context, id, request)
            .await?,
    ))
}

#[utoipa::path(get, path = "/api/admin/roles/{id}/users", tag = "admin", security(("bearer_auth" = []), ("cookie_auth" = [])), params(("id" = i64, Path), ("page" = Option<u32>, Query), ("page_size" = Option<u32>, Query)), responses((status = 200, body = ApiResponse<PageData<dto::RoleMemberDto>>)))]
pub async fn list_role_users(
    State(pool): State<PgPool>,
    CurrentUser(actor): CurrentUser,
    Path(id): Path<i64>,
    Query(query): Query<PageQuery>,
) -> AppResult<ApiResponse<PageData<dto::RoleMemberDto>>> {
    PolicyGuard::require_permission(&actor, perm::ROLE_VIEW_ALL)?;
    Ok(ApiResponse::ok(
        service::list_role_users(pool, id, query).await?,
    ))
}

#[utoipa::path(put, path = "/api/admin/users/{id}/roles", tag = "admin", security(("bearer_auth" = []), ("cookie_auth" = [])), params(("id" = UserId, Path)), request_body = dto::UpdateUserRolesRequest,
    responses(
        (status = 200, body = ApiResponse<Vec<RoleBadgeDto>>),
        (status = 400, body = EmptyResponse, description = "Invalid role set or last active system administrator"),
        (status = 401, body = EmptyResponse, description = "Authentication required"),
        (status = 403, body = EmptyResponse, description = "Requires role:assign and authorization for the requested role change"),
        (status = 404, body = EmptyResponse, description = "Target user not found")
    ))]
pub async fn update_user_roles(
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    State(sessions): State<SessionStore>,
    CurrentUser(actor): CurrentUser,
    context: RequestContext,
    Path(id): Path<UserId>,
    Json(request): Json<dto::UpdateUserRolesRequest>,
) -> AppResult<ApiResponse<Vec<RoleBadgeDto>>> {
    PolicyGuard::require_permission(&actor, perm::ROLE_ASSIGN)?;
    Ok(ApiResponse::ok(
        service::update_user_roles(pool, cache, sessions, actor, context, id, request).await?,
    ))
}

#[utoipa::path(get, path = "/api/admin/permissions", tag = "admin", security(("bearer_auth" = []), ("cookie_auth" = [])), responses((status = 200, body = ApiResponse<Vec<dto::PermissionDto>>)))]
pub async fn list_permissions(
    State(pool): State<PgPool>,
    CurrentUser(actor): CurrentUser,
) -> AppResult<ApiResponse<Vec<dto::PermissionDto>>> {
    PolicyGuard::require_permission(&actor, perm::PERM_VIEW)?;
    Ok(ApiResponse::ok(service::list_permissions(pool).await?))
}

pub fn can_manage_role_set(
    actor: &AuthSession,
    target_id: UserId,
    current_roles: &[String],
    requested_roles: &[String],
) -> bool {
    if !PolicyGuard::has_permission(actor, perm::ROLE_ASSIGN) {
        return false;
    }
    if PolicyGuard::is_sysadmin(actor) {
        return true;
    }
    if actor.roles.iter().any(|code| code == role::ADMIN) {
        return max_role_rank(current_roles).max(max_role_rank(requested_roles)) <= 3;
    }
    if !actor.roles.iter().any(|code| code == role::TEACHER)
        || actor.user_id == target_id
        || !current_roles.iter().chain(requested_roles).all(|code| {
            matches!(
                code.as_str(),
                role::TEACHER | role::COLLABORATOR | role::USER
            )
        })
    {
        return false;
    }

    let mut current: HashSet<&str> = current_roles.iter().map(String::as_str).collect();
    let requested: HashSet<&str> = requested_roles.iter().map(String::as_str).collect();
    if current == requested {
        return true;
    }
    if current.remove(role::TEACHER) {
        if current.is_empty() {
            return requested == HashSet::from([role::USER]);
        }
    } else {
        current.insert(role::TEACHER);
    }
    requested == current
}
