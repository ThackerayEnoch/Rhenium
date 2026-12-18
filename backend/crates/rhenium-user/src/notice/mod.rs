pub mod dto;
mod service;

use crate::shared::gated_permission;
use axum::extract::{Extension, FromRef, Path, Query, State};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use rhenium_auth::{perm, CurrentUser};
use rhenium_core::{ApiResponse, AppResult, NoticeId, PageData, PageQuery, RequestContext};
use rhenium_infra::cache::CacheClient;
use rhenium_infra::db::PgPool;
pub use service::validate_notice;

pub(super) fn public_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
{
    Router::new()
        .route("/notices", get(list_public))
        .route("/notices/{id}", get(get_public))
}
pub fn admin_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
{
    gated_permission(
        Router::new().route("/notices", get(list_admin)),
        perm::NOTICE_VIEW,
    )
    .merge(gated_permission(
        Router::new().route("/notices", post(create)),
        perm::NOTICE_MANAGE,
    ))
    .merge(gated_permission(
        Router::new().route("/notices/{id}", put(update).delete(remove)),
        perm::NOTICE_MANAGE,
    ))
}
#[utoipa::path(get, operation_id = "notice_list_public", path="/api/notices", tag="site_notices", security(("bearer_auth" = []), ("cookie_auth" = [])), params(("page"=Option<u32>,Query),("page_size"=Option<u32>,Query)), responses((status=200,body=ApiResponse<PageData<dto::NoticeDto>>)))]
pub async fn list_public(
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    Query(page): Query<PageQuery>,
) -> AppResult<ApiResponse<PageData<dto::NoticeDto>>> {
    Ok(ApiResponse::ok(
        service::list_public(pool, cache, page).await?,
    ))
}
#[utoipa::path(get, operation_id = "notice_get_public", path="/api/notices/{id}", tag="site_notices", security(("bearer_auth" = []), ("cookie_auth" = [])), params(("id"=NoticeId,Path)), responses((status=200,body=ApiResponse<dto::NoticeDto>)))]
pub async fn get_public(
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    Path(id): Path<NoticeId>,
) -> AppResult<ApiResponse<dto::NoticeDto>> {
    Ok(ApiResponse::ok(service::get_public(pool, cache, id).await?))
}
#[utoipa::path(get,operation_id = "notice_list_admin", path="/api/admin/notices",tag="admin",security(("bearer_auth"=[]),("cookie_auth"=[])),params(("page"=Option<u32>,Query),("page_size"=Option<u32>,Query),("keyword"=Option<String>,Query)),responses((status=200,body=ApiResponse<PageData<dto::NoticeDto>>)))]
pub async fn list_admin(
    State(pool): State<PgPool>,
    Query(query): Query<dto::AdminNoticeQuery>,
) -> AppResult<ApiResponse<PageData<dto::NoticeDto>>> {
    Ok(ApiResponse::ok(service::list_admin(pool, query).await?))
}
#[utoipa::path(post,operation_id = "notice_create", path="/api/admin/notices",tag="admin",security(("bearer_auth"=[]),("cookie_auth"=[])),request_body=dto::CreateNoticeRequest,responses((status=201,body=ApiResponse<dto::NoticeDto>)))]
pub async fn create(
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    CurrentUser(actor): CurrentUser,
    Extension(context): Extension<RequestContext>,
    Json(request): Json<dto::CreateNoticeRequest>,
) -> AppResult<(axum::http::StatusCode, Json<ApiResponse<dto::NoticeDto>>)> {
    let ip_address = context.client_ip.map(|address| address.to_string());
    let item = service::create(pool, cache, actor, request, ip_address).await?;
    Ok((axum::http::StatusCode::CREATED, Json(ApiResponse::ok(item))))
}
#[utoipa::path(put,operation_id = "notice_update", path="/api/admin/notices/{id}",tag="admin",security(("bearer_auth"=[]),("cookie_auth"=[])),params(("id"=NoticeId,Path)),request_body=dto::UpdateNoticeRequest,responses((status=200,body=ApiResponse<dto::NoticeDto>)))]
pub async fn update(
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    CurrentUser(actor): CurrentUser,
    Path(id): Path<NoticeId>,
    Extension(context): Extension<RequestContext>,
    Json(request): Json<dto::UpdateNoticeRequest>,
) -> AppResult<ApiResponse<dto::NoticeDto>> {
    let ip_address = context.client_ip.map(|address| address.to_string());
    Ok(ApiResponse::ok(
        service::update(pool, cache, actor, id, request, ip_address).await?,
    ))
}
#[utoipa::path(delete,operation_id = "notice_remove", path="/api/admin/notices/{id}",tag="admin",security(("bearer_auth"=[]),("cookie_auth"=[])),params(("id"=NoticeId,Path)),responses((status=200,body=crate::shared::EmptyResponse)))]
pub async fn remove(
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    CurrentUser(actor): CurrentUser,
    Path(id): Path<NoticeId>,
    Extension(context): Extension<RequestContext>,
) -> AppResult<ApiResponse<()>> {
    let ip_address = context.client_ip.map(|address| address.to_string());
    service::remove(pool, cache, actor, id, ip_address).await?;
    Ok(ApiResponse::empty())
}
