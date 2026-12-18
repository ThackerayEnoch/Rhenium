pub mod dto;
mod service;

pub use service::validate_system_config_value;

use crate::shared::gated_permission;
use axum::extract::{Extension, FromRef, Path, State};
use axum::routing::{get, put};
use axum::{Json, Router};
use rhenium_auth::{perm, CurrentUser};
use rhenium_core::{ApiResponse, AppResult, RequestContext};
use rhenium_infra::cache::CacheClient;
use rhenium_infra::db::PgPool;
use serde_json::Value;
use std::collections::BTreeMap;

pub(super) fn public_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
{
    Router::new().route("/system/config", get(list_public))
}

pub fn admin_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
{
    gated_permission(
        Router::new().route("/system-configs", get(list_admin)),
        perm::SYSTEM_CONFIG_VIEW,
    )
    .merge(gated_permission(
        Router::new().route("/system-configs/{key}", put(update)),
        perm::SYSTEM_CONFIG_UPDATE,
    ))
}

#[utoipa::path(get, operation_id = "config_list_public", path = "/api/system/config", tag = "system_configuration", security(("bearer_auth" = []), ("cookie_auth" = [])), responses((status = 200, body = dto::PublicSystemConfigResponse)))]
pub async fn list_public(
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
) -> AppResult<ApiResponse<BTreeMap<String, Value>>> {
    Ok(ApiResponse::ok(service::list_public(pool, cache).await?))
}

#[utoipa::path(get, operation_id = "config_list_admin", path = "/api/admin/system-configs", tag = "system_configuration", security(("bearer_auth" = []), ("cookie_auth" = [])), responses((status = 200, body = ApiResponse<Vec<dto::SystemConfigDto>>)))]
pub async fn list_admin(
    State(pool): State<PgPool>,
) -> AppResult<ApiResponse<Vec<dto::SystemConfigDto>>> {
    Ok(ApiResponse::ok(service::list_admin(pool).await?))
}

#[utoipa::path(put, operation_id = "config_update", path = "/api/admin/system-configs/{key}", tag = "system_configuration", security(("bearer_auth" = []), ("cookie_auth" = [])), params(("key" = String, Path)), request_body = dto::UpdateSystemConfigRequest, responses((status = 200, body = ApiResponse<dto::SystemConfigDto>)))]
pub async fn update(
    State(pool): State<PgPool>,
    Path(key): Path<String>,
    State(cache): State<CacheClient>,
    CurrentUser(actor): CurrentUser,
    Extension(context): Extension<RequestContext>,
    Json(request): Json<dto::UpdateSystemConfigRequest>,
) -> AppResult<ApiResponse<dto::SystemConfigDto>> {
    let ip_address = context.client_ip.map(|address| address.to_string());
    Ok(ApiResponse::ok(
        service::update(pool, cache, actor, key, request, ip_address).await?,
    ))
}
