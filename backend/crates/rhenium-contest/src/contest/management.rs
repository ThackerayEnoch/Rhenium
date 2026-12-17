use super::{catalog, dto::*, service, views};
use crate::shared::{Audit, EmptyResponse};
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Extension, Json,
};
use rhenium_auth::CurrentUser;
use rhenium_core::{ApiResponse, AppResult, ContestId, PageData, RequestContext};
use rhenium_infra::{cache::CacheClient, db::PgPool};

#[utoipa::path(
    get, path = "/api/admin/contests", tag = "contest",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(AdminContestQuery),
    responses((status = 200, body = ApiResponse<PageData<ContestListItemDto>>))
)]
pub async fn admin_list(
    State(pool): State<PgPool>,
    CurrentUser(actor): CurrentUser,
    Query(query): Query<AdminContestQuery>,
) -> AppResult<ApiResponse<PageData<ContestListItemDto>>> {
    Ok(ApiResponse::ok(
        catalog::admin_list(&pool, &actor, query).await?,
    ))
}

#[utoipa::path(
    get, path = "/api/admin/contests/{id}", tag = "contest",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("id" = ContestId, Path)),
    responses((status = 200, body = ApiResponse<AdminContestDetailDto>))
)]
pub async fn admin_detail(
    State(pool): State<PgPool>,
    CurrentUser(actor): CurrentUser,
    Path(id): Path<ContestId>,
) -> AppResult<ApiResponse<AdminContestDetailDto>> {
    Ok(ApiResponse::ok(
        views::admin_detail(&pool, id, &actor).await?,
    ))
}

#[utoipa::path(
    post, operation_id = "contest_create", path = "/api/admin/contests", tag = "contest",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    request_body = CreateContestRequest,
    responses((status = 201, body = ApiResponse<ContestCreatedDto>))
)]
pub async fn create(
    State(pool): State<PgPool>,
    CurrentUser(actor): CurrentUser,
    Extension(context): Extension<RequestContext>,
    Json(request): Json<CreateContestRequest>,
) -> AppResult<(StatusCode, Json<ApiResponse<ContestCreatedDto>>)> {
    Ok((
        StatusCode::CREATED,
        Json(ApiResponse::ok(
            service::create(
                &pool,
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
    put, operation_id = "contest_update", path = "/api/admin/contests/{id}", tag = "contest",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("id" = ContestId, Path)),
    request_body = SaveContestRequest,
    responses((status = 200, body = EmptyResponse))
)]
pub async fn update(
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    CurrentUser(actor): CurrentUser,
    Path(id): Path<ContestId>,
    Extension(context): Extension<RequestContext>,
    Json(request): Json<SaveContestRequest>,
) -> AppResult<ApiResponse<()>> {
    service::update(
        &pool,
        &cache,
        id,
        Audit {
            actor: &actor,
            context: &context,
        },
        request,
    )
    .await?;
    Ok(ApiResponse::empty())
}
