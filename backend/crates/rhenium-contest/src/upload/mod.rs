mod dto;
mod service;

pub use dto::*;
pub(crate) use service::read_image;
pub use service::{remove_contest_image, store_contest_image};

use crate::shared::Audit;
use axum::{
    extract::{FromRef, Multipart, Request, State},
    http::StatusCode,
    middleware,
    response::Response,
    routing::post,
    Extension, Json, Router,
};
use rhenium_auth::authz::{require_policy, AuthzPolicyId, CompositePolicy};
use rhenium_auth::CurrentUser;
use rhenium_core::{ApiResponse, AppResult, RequestContext};
use rhenium_infra::{db::PgPool, storage::StoragePaths};

pub(crate) fn authenticated_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    StoragePaths: FromRef<S>,
{
    Router::new()
        .route("/admin/uploads/contest", post(upload))
        .route_layer(middleware::from_fn(allow_contest_image_upload))
}

async fn allow_contest_image_upload(
    request: Request,
    next: middleware::Next,
) -> AppResult<Response> {
    require_policy(
        &request,
        AuthzPolicyId::Composite(CompositePolicy::ContestUpload),
    )
    .await?;
    Ok(next.run(request).await)
}

#[utoipa::path(
    post, operation_id = "contest_image_upload", path = "/api/admin/uploads/contest", tag = "contest",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    request_body(content = ContestImageUploadForm, content_type = "multipart/form-data"),
    responses((status = 201, body = ApiResponse<ContestImageDto>))
)]
pub async fn upload(
    State(pool): State<PgPool>,
    State(storage): State<StoragePaths>,
    CurrentUser(actor): CurrentUser,
    Extension(context): Extension<RequestContext>,
    multipart: Multipart,
) -> AppResult<(StatusCode, Json<ApiResponse<ContestImageDto>>)> {
    let image = service::upload(
        &pool,
        &storage,
        Audit {
            actor: &actor,
            context: &context,
        },
        multipart,
    )
    .await?;
    Ok((StatusCode::CREATED, Json(ApiResponse::ok(image))))
}
