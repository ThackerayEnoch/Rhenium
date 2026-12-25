pub mod dto;
mod policy;
mod service;
mod validation;

pub(crate) use policy::is_profile_policy_exempt;
pub use policy::{
    read_feature_policy, read_public_site_info, read_registration_policy, require_feature, Feature,
    FeatureDisabledDetails,
};
pub use validation::validate_system_config_value;

use crate::shared::{gated_permission, EmptyResponse};
use axum::extract::{Extension, FromRef, Path, State};
use axum::http::header::CACHE_CONTROL;
use axum::response::IntoResponse;
use axum::routing::{get, put};
use axum::{Json, Router};
use rhenium_auth::{perm, CurrentUser};
use rhenium_core::{ApiResponse, AppResult, RequestContext};
use rhenium_infra::cache::CacheClient;
use rhenium_infra::db::PgPool;
use serde_json::Value;
use std::collections::BTreeMap;

const REGISTRATION: &str = "auth.policy";
const FEATURES: &str = "site.features";

pub(super) fn public_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
{
    Router::new()
        .route("/system/config", get(list_public))
        .route("/system/feature-policy", get(feature_policy))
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

#[utoipa::path(get, operation_id = "config_list_admin", path = "/api/admin/system-configs", tag = "system_configuration", security(("bearer_auth" = []), ("cookie_auth" = [])), responses(
    (status = 200, description = "Configuration values and revisions for callers with system_config:view", body = ApiResponse<Vec<dto::SystemConfigDto>>),
    (status = 401, description = "Authentication required", body = EmptyResponse),
    (status = 403, description = "system_config:view required", body = EmptyResponse)
))]
pub async fn list_admin(
    State(pool): State<PgPool>,
) -> AppResult<ApiResponse<Vec<dto::SystemConfigDto>>> {
    Ok(ApiResponse::ok(service::list_admin(pool).await?))
}

#[utoipa::path(put, operation_id = "config_update", path = "/api/admin/system-configs/{key}", tag = "system_configuration", security(("bearer_auth" = []), ("cookie_auth" = [])), params(("key" = String, Path)), request_body = dto::UpdateSystemConfigRequest, responses(
    (status = 200, description = "Updated configuration row, or for a managed key and a caller with system_config:update but without system_config:view, a receipt containing only key", body = ApiResponse<dto::ConfigUpdateResult>),
    (status = 400, description = "VALIDATION_FAILED: invalid value or missing/invalid revision", body = EmptyResponse),
    (status = 401, description = "Authentication required", body = EmptyResponse),
    (status = 403, description = "system_config:update required", body = EmptyResponse),
    (status = 404, description = "CONFIG_NOT_FOUND: unknown configuration key", body = EmptyResponse),
    (status = 409, description = "CONFIG_REVISION_CONFLICT: supplied revision is stale", body = EmptyResponse)
))]
pub async fn update(
    State(pool): State<PgPool>,
    Path(key): Path<String>,
    State(cache): State<CacheClient>,
    CurrentUser(actor): CurrentUser,
    Extension(context): Extension<RequestContext>,
    Json(request): Json<dto::UpdateSystemConfigRequest>,
) -> AppResult<ApiResponse<dto::ConfigUpdateResult>> {
    let ip_address = context.client_ip.map(|address| address.to_string());
    Ok(ApiResponse::ok(
        service::update(pool, cache, actor, key, request, ip_address).await?,
    ))
}

#[utoipa::path(get, operation_id = "auth_registration_policy", path = "/api/auth/registration-policy", tag = "auth", responses(
    (status = 200, description = "Effective public registration flags", body = ApiResponse<dto::RegistrationPolicy>,
        headers(("Cache-Control" = String, description = "no-store"))),
    (status = 503, description = "SERVICE_UNAVAILABLE: registration policy unreadable", body = EmptyResponse,
        headers(("Cache-Control" = String, description = "no-store")))
))]
pub async fn registration_policy(State(pool): State<PgPool>) -> impl IntoResponse {
    (
        [(CACHE_CONTROL, "no-store")],
        read_registration_policy(&pool).await.map(ApiResponse::ok),
    )
}

#[utoipa::path(get, operation_id = "auth_site_info", path = "/api/auth/site-info", tag = "auth", responses(
    (status = 200, description = "Public site branding for authentication pages", body = ApiResponse<dto::SitePublicInfo>,
        headers(("Cache-Control" = String, description = "no-store"))),
    (status = 503, description = "SERVICE_UNAVAILABLE: site info unreadable", body = EmptyResponse,
        headers(("Cache-Control" = String, description = "no-store")))
))]
pub async fn site_info(State(pool): State<PgPool>) -> impl IntoResponse {
    (
        [(CACHE_CONTROL, "no-store")],
        read_public_site_info(&pool).await.map(ApiResponse::ok),
    )
}

#[utoipa::path(get, operation_id = "config_feature_policy", path = "/api/system/feature-policy", tag = "system_configuration", security(("bearer_auth" = []), ("cookie_auth" = [])), responses(
    (status = 200, description = "Effective self-service feature flags", body = ApiResponse<dto::FeaturePolicy>,
        headers(("Cache-Control" = String, description = "no-store"))),
    (status = 401, description = "Authentication required", body = EmptyResponse),
    (status = 403, description = "Normal authenticated session required", body = EmptyResponse),
    (status = 503, description = "SERVICE_UNAVAILABLE: feature policy unreadable", body = EmptyResponse,
        headers(("Cache-Control" = String, description = "no-store")))
))]
pub async fn feature_policy(State(pool): State<PgPool>) -> impl IntoResponse {
    (
        [(CACHE_CONTROL, "no-store")],
        read_feature_policy(&pool).await.map(ApiResponse::ok),
    )
}
