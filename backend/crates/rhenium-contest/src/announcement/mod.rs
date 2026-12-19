mod dto;
mod service;

pub use dto::*;

use axum::{
    extract::{FromRef, Path, State},
    http::StatusCode,
    routing::{get, post, put},
    Extension, Json, Router,
};
use rhenium_auth::{perm, CurrentUser, OptionalUser};
use rhenium_core::{ApiResponse, AppResult, ContestId, RequestContext};
use rhenium_infra::{cache::CacheClient, db::PgPool};

use crate::shared::{gated_permission_prefix, Audit, EmptyResponse};

pub(crate) fn optional_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
{
    Router::new().route(
        "/contests/{id}/announcements",
        get(list_contest_announcements),
    )
}

pub(crate) fn admin_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
{
    gated_permission_prefix(
        Router::new()
            .route(
                "/contests/{id}/announcements",
                post(create_contest_announcement),
            )
            .route(
                "/contests/{id}/announcements/{announcement_id}",
                put(update_contest_announcement).delete(delete_contest_announcement),
            ),
        perm::CONTEST_UPDATE,
    )
}

#[utoipa::path(
    get, path = "/api/contests/{id}/announcements", tag = "contest",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("id" = ContestId, Path)),
    responses((status = 200, body = ApiResponse<Vec<ContestAnnouncementDto>>))
)]
pub async fn list_contest_announcements(
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    OptionalUser(actor): OptionalUser,
    Path(id): Path<ContestId>,
) -> AppResult<ApiResponse<Vec<ContestAnnouncementDto>>> {
    Ok(ApiResponse::ok(
        service::list(&pool, &cache, id, actor.as_ref()).await?,
    ))
}

#[utoipa::path(
    post, path = "/api/admin/contests/{id}/announcements", tag = "contest",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("id" = ContestId, Path)),
    request_body = SaveContestAnnouncementRequest,
    responses((status = 201, body = ApiResponse<ContestAnnouncementDto>))
)]
pub async fn create_contest_announcement(
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    CurrentUser(actor): CurrentUser,
    Path(id): Path<ContestId>,
    Extension(context): Extension<RequestContext>,
    Json(request): Json<SaveContestAnnouncementRequest>,
) -> AppResult<(StatusCode, Json<ApiResponse<ContestAnnouncementDto>>)> {
    Ok((
        StatusCode::CREATED,
        Json(ApiResponse::ok(
            service::save(
                &pool,
                &cache,
                id,
                None,
                Audit {
                    actor: &actor,
                    context: &context,
                },
                request,
            )
            .await?,
        )),
    ))
}

#[utoipa::path(
    put, path = "/api/admin/contests/{id}/announcements/{announcement_id}", tag = "contest",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("id" = ContestId, Path), ("announcement_id" = i64, Path)),
    request_body = SaveContestAnnouncementRequest,
    responses((status = 200, body = ApiResponse<ContestAnnouncementDto>))
)]
pub async fn update_contest_announcement(
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    CurrentUser(actor): CurrentUser,
    Path((id, announcement_id)): Path<(ContestId, i64)>,
    Extension(context): Extension<RequestContext>,
    Json(request): Json<SaveContestAnnouncementRequest>,
) -> AppResult<ApiResponse<ContestAnnouncementDto>> {
    Ok(ApiResponse::ok(
        service::save(
            &pool,
            &cache,
            id,
            Some(announcement_id),
            Audit {
                actor: &actor,
                context: &context,
            },
            request,
        )
        .await?,
    ))
}

#[utoipa::path(
    delete, path = "/api/admin/contests/{id}/announcements/{announcement_id}", tag = "contest",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("id" = ContestId, Path), ("announcement_id" = i64, Path)),
    responses((status = 200, body = EmptyResponse))
)]
pub async fn delete_contest_announcement(
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    CurrentUser(actor): CurrentUser,
    Path((id, announcement_id)): Path<(ContestId, i64)>,
    Extension(context): Extension<RequestContext>,
) -> AppResult<ApiResponse<()>> {
    service::remove(
        &pool,
        &cache,
        id,
        announcement_id,
        Audit {
            actor: &actor,
            context: &context,
        },
    )
    .await?;
    Ok(ApiResponse::empty())
}
