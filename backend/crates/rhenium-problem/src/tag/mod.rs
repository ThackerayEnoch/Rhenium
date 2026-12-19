mod dto;
mod service;

pub use dto::{AdminTagDto, TagDto, TagWrite};
pub use service::validate_tag;
pub(crate) use service::EnabledTag;

use axum::{
    extract::{FromRef, Path, Query, State},
    routing::{get, put},
    Json, Router,
};
use rhenium_auth::{perm, CurrentUser};
use rhenium_core::{ApiResponse, AppResult, RequestContext};
use rhenium_infra::cache::CacheClient;
use rhenium_infra::db::PgPool;
use serde::Deserialize;

pub(crate) fn public_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
{
    Router::new().route("/tags", get(list_public))
}

pub(crate) fn admin_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
{
    crate::shared::gated_permission(
        Router::new()
            .route("/tags", get(list_admin).post(create))
            .route("/tags/{id}", put(update).delete(remove)),
        perm::TAG_MANAGE,
    )
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct TagSearch {
    pub keyword: Option<String>,
}

#[utoipa::path(get, operation_id = "tag_list_public", path = "/api/tags", tag = "problem", security(("bearer_auth" = []), ("cookie_auth" = [])), params(TagSearch), responses((status = 200, body = ApiResponse<Vec<dto::TagDto>>)))]
pub async fn list_public(
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    Query(query): Query<TagSearch>,
) -> AppResult<Json<ApiResponse<Vec<dto::TagDto>>>> {
    Ok(Json(ApiResponse::ok(
        service::list(&pool, &cache, query.keyword.as_deref(), true).await?,
    )))
}

#[utoipa::path(get, operation_id = "tag_list_admin", path = "/api/admin/tags", tag = "problem", security(("bearer_auth" = []), ("cookie_auth" = [])), params(TagSearch), responses((status = 200, body = ApiResponse<Vec<dto::AdminTagDto>>)))]
pub async fn list_admin(
    State(pool): State<PgPool>,
    Query(query): Query<TagSearch>,
) -> AppResult<Json<ApiResponse<Vec<dto::AdminTagDto>>>> {
    Ok(Json(ApiResponse::ok(
        service::list_admin(&pool, query.keyword.as_deref()).await?,
    )))
}

#[utoipa::path(post, operation_id = "tag_create", path = "/api/admin/tags", tag = "problem", security(("bearer_auth" = []), ("cookie_auth" = [])), request_body = dto::TagWrite, responses((status = 201, body = ApiResponse<dto::AdminTagDto>)))]
pub async fn create(
    State(pool): State<PgPool>,
    CurrentUser(actor): CurrentUser,
    axum::Extension(context): axum::Extension<RequestContext>,
    Json(request): Json<dto::TagWrite>,
) -> AppResult<(axum::http::StatusCode, Json<ApiResponse<dto::AdminTagDto>>)> {
    let row = service::create(&pool, &actor, &context, request).await?;
    Ok((axum::http::StatusCode::CREATED, Json(ApiResponse::ok(row))))
}

#[utoipa::path(put, operation_id = "tag_update", path = "/api/admin/tags/{id}", tag = "problem", security(("bearer_auth" = []), ("cookie_auth" = [])), params(("id" = i64, Path)), request_body = dto::TagWrite, responses((status = 200, body = ApiResponse<dto::AdminTagDto>)))]
pub async fn update(
    State(pool): State<PgPool>,
    Path(id): Path<i64>,
    CurrentUser(actor): CurrentUser,
    axum::Extension(context): axum::Extension<RequestContext>,
    Json(request): Json<dto::TagWrite>,
) -> AppResult<Json<ApiResponse<dto::AdminTagDto>>> {
    Ok(Json(ApiResponse::ok(
        service::update(&pool, &actor, &context, id, request).await?,
    )))
}

#[utoipa::path(delete, operation_id = "tag_remove", path = "/api/admin/tags/{id}", tag = "problem", security(("bearer_auth" = []), ("cookie_auth" = [])), params(("id" = i64, Path)), responses((status = 200, body = crate::shared::EmptyResponse)))]
pub async fn remove(
    State(pool): State<PgPool>,
    Path(id): Path<i64>,
    CurrentUser(actor): CurrentUser,
    axum::Extension(context): axum::Extension<RequestContext>,
) -> AppResult<Json<crate::shared::EmptyResponse>> {
    service::remove(&pool, &actor, &context, id).await?;
    Ok(Json(ApiResponse::empty().into()))
}
