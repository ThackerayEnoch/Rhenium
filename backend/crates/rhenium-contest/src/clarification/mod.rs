mod dto;
mod reply;
mod service;

pub use dto::*;
pub use reply::reply_as_admin;

use crate::shared::{gated_permission_prefix, Audit, EmptyResponse};
use crate::upload::{ContestImageDto, ContestImageUploadForm};
use axum::{
    extract::{FromRef, Multipart, Path, Query, State},
    http::StatusCode,
    routing::{get, post, put},
    Extension, Json, Router,
};
use rhenium_auth::{perm, CurrentUser};
use rhenium_core::{ApiResponse, AppResult, ContestId, RequestContext};
use rhenium_infra::{db::PgPool, storage::StoragePaths};

pub(crate) fn authenticated_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
{
    Router::new()
        .route(
            "/contests/{id}/clarifications",
            get(list_clarifications).post(create_clarification),
        )
        .route(
            "/contests/{id}/clarifications/{thread_id}",
            get(clarification_detail),
        )
        .route(
            "/contests/{id}/clarifications/{thread_id}/messages",
            post(reply_to_clarification),
        )
}

pub(crate) fn upload_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    StoragePaths: FromRef<S>,
{
    Router::new().route("/contests/{id}/clarifications/images", post(upload_image))
}

#[utoipa::path(
    post, path = "/api/contests/{id}/clarifications/images", tag = "contest",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("id" = ContestId, Path)),
    request_body(content = ContestImageUploadForm, content_type = "multipart/form-data"),
    responses(
        (status = 201, body = ApiResponse<ContestImageDto>),
        (status = 400, description = "Invalid multipart request or image"),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Contest enrollment or running phase required"),
        (status = 404, description = "Contest not found or not visible to the caller")
    )
)]
pub async fn upload_image(
    CurrentUser(actor): CurrentUser,
    State(pool): State<PgPool>,
    State(storage): State<StoragePaths>,
    Path(id): Path<ContestId>,
    multipart: Multipart,
) -> AppResult<(StatusCode, Json<ApiResponse<ContestImageDto>>)> {
    let image = service::upload_image(pool, storage, id, actor, multipart).await?;
    Ok((StatusCode::CREATED, Json(ApiResponse::ok(image))))
}

#[utoipa::path(
    post, path = "/api/contests/{id}/clarifications/{thread_id}/messages", tag = "contest",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("id" = ContestId, Path), ("thread_id" = i64, Path)),
    request_body = ReplyClarificationRequest,
    responses((status = 201, body = ApiResponse<ClarificationMessageDto>))
)]
pub async fn reply_to_clarification(
    CurrentUser(actor): CurrentUser,
    State(pool): State<PgPool>,
    Path((id, thread_id)): Path<(ContestId, i64)>,
    Json(request): Json<ReplyClarificationRequest>,
) -> AppResult<(StatusCode, Json<ApiResponse<ClarificationMessageDto>>)> {
    let message = reply::reply(&pool, id, thread_id, &actor, request).await?;
    Ok((StatusCode::CREATED, Json(ApiResponse::ok(message))))
}

pub(crate) fn admin_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
{
    gated_permission_prefix(
        Router::new().route(
            "/contests/{id}/clarifications/{thread_id}/status",
            put(set_status),
        ),
        perm::CONTEST_UPDATE,
    )
}

#[utoipa::path(
    get, path = "/api/contests/{id}/clarifications", tag = "contest",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("id" = ContestId, Path), ClarificationsQuery),
    responses((status = 200, body = ApiResponse<Vec<ClarificationThreadDto>>))
)]
pub async fn list_clarifications(
    State(pool): State<PgPool>,
    CurrentUser(actor): CurrentUser,
    Path(id): Path<ContestId>,
    Query(query): Query<ClarificationsQuery>,
) -> AppResult<ApiResponse<Vec<ClarificationThreadDto>>> {
    Ok(ApiResponse::ok(
        service::list(&pool, id, &actor, query).await?,
    ))
}

#[utoipa::path(
    post, path = "/api/contests/{id}/clarifications", tag = "contest",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("id" = ContestId, Path)),
    request_body = CreateClarificationRequest,
    responses((status = 201, body = ApiResponse<ClarificationDetailDto>))
)]
pub async fn create_clarification(
    State(pool): State<PgPool>,
    CurrentUser(actor): CurrentUser,
    Path(id): Path<ContestId>,
    Json(request): Json<CreateClarificationRequest>,
) -> AppResult<(StatusCode, Json<ApiResponse<ClarificationDetailDto>>)> {
    Ok((
        StatusCode::CREATED,
        Json(ApiResponse::ok(
            service::create(&pool, id, &actor, request).await?,
        )),
    ))
}

#[utoipa::path(
    get, path = "/api/contests/{id}/clarifications/{thread_id}", tag = "contest",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("id" = ContestId, Path), ("thread_id" = i64, Path)),
    responses((status = 200, body = ApiResponse<ClarificationDetailDto>))
)]
pub async fn clarification_detail(
    State(pool): State<PgPool>,
    CurrentUser(actor): CurrentUser,
    Path((id, thread_id)): Path<(ContestId, i64)>,
) -> AppResult<ApiResponse<ClarificationDetailDto>> {
    Ok(ApiResponse::ok(
        service::detail(&pool, id, thread_id, &actor).await?,
    ))
}

#[utoipa::path(
    put, path = "/api/admin/contests/{id}/clarifications/{thread_id}/status", tag = "contest",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("id" = ContestId, Path), ("thread_id" = i64, Path)),
    request_body = SetClarificationStatusRequest,
    responses((status = 200, body = EmptyResponse))
)]
pub async fn set_status(
    State(pool): State<PgPool>,
    CurrentUser(actor): CurrentUser,
    Path((id, thread_id)): Path<(ContestId, i64)>,
    Extension(context): Extension<RequestContext>,
    Json(request): Json<SetClarificationStatusRequest>,
) -> AppResult<ApiResponse<()>> {
    service::set_status(
        &pool,
        id,
        thread_id,
        Audit {
            actor: &actor,
            context: &context,
        },
        request,
    )
    .await?;
    Ok(ApiResponse::empty())
}
