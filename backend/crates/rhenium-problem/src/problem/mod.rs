mod catalog;
mod dto;
mod service;
mod statistics;

pub use dto::{
    AdminProblemDetailDto, AdminProblemListItemDto, AdminProblemListQuery, AdminProblemPageDto,
    ProblemDetailDto, ProblemExampleDto, ProblemListItemDto, ProblemListQuery, ProblemPageDto,
    ProblemStatisticsDto, ProblemWrite,
};
pub(crate) use service::cached_owner;
pub use service::{judge_configuration_changed, validate_problem};

use axum::{
    extract::{FromRef, Path, State},
    routing::get,
    Extension, Json, Router,
};
use rhenium_auth::{perm, CurrentUser, OptionalUser};
use rhenium_core::{ApiResponse, AppError, AppResult, ErrorCode, ProblemId, RequestContext};
use rhenium_infra::{cache::CacheClient, db::PgPool};

pub(crate) fn optional_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
{
    Router::new()
        .route("/problems", get(list_public))
        .route("/problems/{id}", get(get_public))
        .route("/problems/{id}/statistics", get(problem_statistics))
}

pub fn admin_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
{
    crate::shared::gated_permission(
        Router::new()
            .route("/problems", get(list_admin))
            .route("/problems/{id}", get(get_admin)),
        perm::PROBLEM_VIEW_ALL,
    )
    .merge(crate::shared::gated_permission(
        Router::new().route("/problems", axum::routing::post(create)),
        perm::PROBLEM_CREATE,
    ))
    .merge(crate::shared::gated_permission_prefix(
        Router::new().route("/problems/{id}", axum::routing::put(update::<S>)),
        perm::PROBLEM_UPDATE,
    ))
}

#[utoipa::path(get, operation_id = "problem_list_public", path = "/api/problems", tag = "problem", security(("bearer_auth" = []), ("cookie_auth" = [])), params(dto::ProblemListQuery), responses((status = 200, body = ApiResponse<dto::ProblemPageDto>)))]
pub async fn list_public(
    State(pool): State<PgPool>,
    OptionalUser(actor): OptionalUser,
    axum::extract::Query(query): axum::extract::Query<dto::ProblemListQuery>,
) -> AppResult<Json<ApiResponse<dto::ProblemPageDto>>> {
    let can_see_all = actor.as_ref().is_some_and(|actor| {
        rhenium_auth::PolicyGuard::has_permission(actor, perm::PROBLEM_VIEW_ALL)
    });
    Ok(Json(ApiResponse::ok(
        catalog::list(&pool, can_see_all, query, actor.map(|user| user.user_id)).await?,
    )))
}

#[utoipa::path(get, operation_id = "problem_get_public", path = "/api/problems/{id}", tag = "problem", security(("bearer_auth" = []), ("cookie_auth" = [])), params(("id" = i64, Path)), responses((status = 200, body = ApiResponse<dto::ProblemDetailDto>)))]
pub async fn get_public(
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    Path(id): Path<i64>,
    OptionalUser(actor): OptionalUser,
) -> AppResult<Json<ApiResponse<dto::ProblemDetailDto>>> {
    let id = ProblemId::try_from(id)
        .map_err(|_| AppError::biz(ErrorCode::ProblemNotFound, "题目不存在"))?;
    let can_see_all = match service::cached_view(actor.as_ref(), id).await {
        Ok(Some(allowed)) => allowed,
        Ok(None) => actor.as_ref().is_some_and(|actor| {
            rhenium_auth::PolicyGuard::has_permission(actor, perm::PROBLEM_VIEW_ALL)
        }),
        Err(
            error @ AppError::Business {
                code: ErrorCode::ProblemNotFound,
                ..
            },
        ) => {
            // Confirm the shared subject-independent miss independently of the authz cache.
            let _ = catalog::static_detail(&pool, &cache, id).await;
            return Err(error);
        }
        Err(error) => return Err(error),
    };
    Ok(Json(ApiResponse::ok(
        catalog::detail(
            &pool,
            &cache,
            id,
            actor.map(|user| user.user_id),
            can_see_all,
        )
        .await?,
    )))
}

#[utoipa::path(get, operation_id = "problem_list_admin", path = "/api/admin/problems", tag = "problem", security(("bearer_auth" = []), ("cookie_auth" = [])), params(dto::AdminProblemListQuery), responses((status = 200, body = ApiResponse<dto::AdminProblemPageDto>)))]
pub async fn list_admin(
    State(pool): State<PgPool>,
    CurrentUser(actor): CurrentUser,
    axum::extract::Query(query): axum::extract::Query<dto::AdminProblemListQuery>,
) -> AppResult<Json<ApiResponse<dto::AdminProblemPageDto>>> {
    rhenium_auth::PolicyGuard::require_permission(&actor, perm::PROBLEM_VIEW_ALL)?;
    Ok(Json(ApiResponse::ok(
        catalog::list_admin(&pool, query, Some(actor.user_id)).await?,
    )))
}

#[utoipa::path(get, path = "/api/admin/problems/{id}", tag = "problem", security(("bearer_auth" = []), ("cookie_auth" = [])), params(("id" = i64, Path)), responses((status = 200, body = ApiResponse<dto::AdminProblemDetailDto>)))]
pub async fn get_admin(
    State(pool): State<PgPool>,
    Path(id): Path<i64>,
    CurrentUser(actor): CurrentUser,
) -> AppResult<Json<ApiResponse<dto::AdminProblemDetailDto>>> {
    rhenium_auth::PolicyGuard::require_permission(&actor, perm::PROBLEM_VIEW_ALL)?;
    let id = ProblemId::try_from(id)
        .map_err(|_| AppError::biz(ErrorCode::ProblemNotFound, "题目不存在"))?;
    Ok(Json(ApiResponse::ok(
        catalog::admin_detail(&pool, id, Some(actor.user_id)).await?,
    )))
}

#[utoipa::path(post, operation_id = "problem_create", path = "/api/admin/problems", tag = "problem", security(("bearer_auth" = []), ("cookie_auth" = [])), request_body = dto::ProblemWrite, responses((status = 201, body = ApiResponse<dto::ProblemListItemDto>)))]
pub async fn create(
    State(pool): State<PgPool>,
    CurrentUser(actor): CurrentUser,
    Extension(context): Extension<RequestContext>,
    Json(request): Json<dto::ProblemWrite>,
) -> AppResult<(
    axum::http::StatusCode,
    Json<ApiResponse<dto::ProblemListItemDto>>,
)> {
    rhenium_auth::PolicyGuard::require_permission(&actor, perm::PROBLEM_CREATE)?;
    let row = service::create(&pool, &actor, &context, request).await?;
    Ok((axum::http::StatusCode::CREATED, Json(ApiResponse::ok(row))))
}

#[utoipa::path(put, operation_id = "problem_update", path = "/api/admin/problems/{id}", tag = "problem", security(("bearer_auth" = []), ("cookie_auth" = [])), params(("id" = i64, Path)), request_body = dto::ProblemWrite, responses((status = 200, body = ApiResponse<dto::ProblemListItemDto>)))]
pub async fn update<S>(
    State(state): State<S>,
    Path(id): Path<i64>,
    CurrentUser(actor): CurrentUser,
    Extension(context): Extension<RequestContext>,
    Json(request): Json<dto::ProblemWrite>,
) -> AppResult<Json<ApiResponse<dto::ProblemListItemDto>>>
where
    S: Send + Sync,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
{
    rhenium_auth::PolicyGuard::require_permission_prefix(&actor, perm::PROBLEM_UPDATE)?;
    let id = ProblemId::try_from(id)
        .map_err(|_| AppError::biz(ErrorCode::ProblemNotFound, "题目不存在"))?;
    let pool = PgPool::from_ref(&state);
    let cache = CacheClient::from_ref(&state);
    Ok(Json(ApiResponse::ok(
        service::update(&pool, &cache, id, &actor, &context, request).await?,
    )))
}

#[utoipa::path(
    get, path = "/api/problems/{id}/statistics", tag = "problem",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    params(("id" = ProblemId, Path)),
    responses(
        (status = 200, body = ApiResponse<ProblemStatisticsDto>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Problem hidden"),
        (status = 404, description = "Problem not found")
    )
)]
pub async fn problem_statistics(
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    CurrentUser(actor): CurrentUser,
    Path(id): Path<i64>,
) -> AppResult<ApiResponse<ProblemStatisticsDto>> {
    let id = ProblemId::try_from(id)
        .map_err(|_| AppError::biz(ErrorCode::ProblemNotFound, "题目不存在"))?;
    Ok(ApiResponse::ok(
        statistics::load(&pool, &cache, &actor, id).await?,
    ))
}
