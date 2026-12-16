mod dto;
mod service;

pub use dto::{ProblemImageDto, ProblemImageUploadForm};
pub use service::{remove_problem_image, store_problem_image};

use axum::{
    extract::{FromRef, Multipart, State},
    middleware,
    response::Response,
    routing::post,
    Extension, Json, Router,
};
use rhenium_auth::{perm, AuthSession, CurrentUser, PolicyGuard};
use rhenium_core::{ApiResponse, AppError, AppResult, ErrorCode, RequestContext};
use rhenium_infra::{db::PgPool, storage::StoragePaths};

pub(crate) fn authenticated_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    StoragePaths: FromRef<S>,
{
    Router::new()
        .route("/admin/uploads/problem", post(upload))
        .route_layer(middleware::from_fn(allow_problem_image_upload))
}

pub async fn allow_problem_image_upload(
    request: axum::extract::Request,
    next: middleware::Next,
) -> AppResult<Response> {
    let actor = request
        .extensions()
        .get::<AuthSession>()
        .ok_or_else(|| AppError::biz(ErrorCode::AuthUnauthorized, "请先登录"))?;
    if !PolicyGuard::has_permission(actor, perm::PROBLEM_CREATE)
        && !PolicyGuard::has_permission_prefix(actor, perm::PROBLEM_UPDATE)
    {
        return Err(AppError::biz(ErrorCode::PermForbidden, "无权上传题目图片"));
    }
    Ok(next.run(request).await)
}

#[utoipa::path(post, operation_id = "problem_image_upload", path = "/api/admin/uploads/problem", tag = "problem", security(("bearer_auth" = []), ("cookie_auth" = [])), request_body(content = dto::ProblemImageUploadForm, content_type = "multipart/form-data"), responses((status = 201, body = ApiResponse<dto::ProblemImageDto>)))]
pub async fn upload(
    State(pool): State<PgPool>,
    State(storage): State<StoragePaths>,
    CurrentUser(actor): CurrentUser,
    Extension(context): Extension<RequestContext>,
    multipart: Multipart,
) -> AppResult<(
    axum::http::StatusCode,
    Json<ApiResponse<dto::ProblemImageDto>>,
)> {
    let result = service::read_problem_image(&storage, multipart).await?;
    if let Err(error) = service::audit_upload(&pool, &actor, &context, &result.filename).await {
        service::remove_problem_image(&storage, &result.filename).await;
        return Err(error);
    }
    Ok((
        axum::http::StatusCode::CREATED,
        Json(ApiResponse::ok(result)),
    ))
}
