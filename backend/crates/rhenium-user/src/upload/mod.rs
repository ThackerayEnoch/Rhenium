pub mod dto;
mod service;
use crate::config::{require_feature, Feature};
use axum::body::Body;
use axum::extract::{Extension, FromRef, Path, Request, State};
use axum::http::{header, HeaderValue};
use axum::middleware::Next;
use axum::response::Response;
use axum::routing::{get, post};
use axum::{middleware, Json, Router};
use rhenium_auth::authz::{require_policy, AuthzPolicyId, CompositePolicy};
use rhenium_auth::CurrentUser;
use rhenium_core::{ApiResponse, AppResult, RequestContext};
use rhenium_infra::cache::CacheClient;
use rhenium_infra::db::PgPool;
use rhenium_infra::storage::{StoragePaths, UploadCategory};
pub use service::extract_local_avatar_filename;
use service::ImageUpload;

pub(super) fn public_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    StoragePaths: FromRef<S>,
{
    Router::new().route("/uploads/{category}/{filename}", get(serve))
}
pub(super) fn authenticated_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    StoragePaths: FromRef<S>,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
{
    Router::new()
        .route("/users/me/avatar", post(avatar))
        .route("/uploads/issue", post(issue_upload))
        .merge(
            Router::new()
                .route("/admin/uploads/site", post(site_upload))
                .route_layer(middleware::from_fn(require_site_upload_permission)),
        )
}

async fn require_site_upload_permission(request: Request<Body>, next: Next) -> AppResult<Response> {
    require_policy(
        &request,
        AuthzPolicyId::Composite(CompositePolicy::SiteUpload),
    )
    .await?;
    Ok(next.run(request).await)
}
#[utoipa::path(get,path="/api/uploads/{category}/{filename}",tag="media_uploads", security(("bearer_auth" = []), ("cookie_auth" = [])),params(("category"=String,Path),("filename"=String,Path)),responses((status=200,body=String)))]
pub async fn serve(
    State(storage): State<StoragePaths>,
    Path((category, filename)): Path<(String, String)>,
) -> AppResult<axum::response::Response> {
    let (bytes, format) = service::read_upload(storage, &category, &filename).await?;
    let mut response = axum::http::Response::new(axum::body::Body::from(bytes));
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(format.mime_type()),
    );
    response.headers_mut().insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    Ok(response)
}
#[utoipa::path(post,path="/api/uploads/issue",tag="media_uploads",request_body(content=dto::ImageUploadForm,content_type="multipart/form-data"),security(("bearer_auth"=[]),("cookie_auth"=[])),responses(
    (status=201,body=ApiResponse<dto::UploadMediaDto>),
    (status=401,body=crate::shared::EmptyResponse,description="Authentication required"),
    (status=403,body=ApiResponse<crate::config::FeatureDisabledDetails>,description="Normal session required, or FEATURE_DISABLED with feature=issue_feedback"),
    (status=503,body=crate::shared::EmptyResponse,description="SERVICE_UNAVAILABLE: issue feedback policy unreadable")
))]
pub async fn issue_upload(
    State(pool): State<PgPool>,
    _actor: CurrentUser,
    upload: ImageUpload,
) -> AppResult<(
    axum::http::StatusCode,
    Json<ApiResponse<dto::UploadMediaDto>>,
)> {
    require_feature(&pool, Feature::IssueFeedback).await?;
    let result = upload.store(UploadCategory::Issue).await?;
    Ok((
        axum::http::StatusCode::CREATED,
        Json(ApiResponse::ok(result)),
    ))
}
#[utoipa::path(post,path="/api/admin/uploads/site",tag="admin",request_body(content=dto::ImageUploadForm,content_type="multipart/form-data"),security(("bearer_auth"=[]),("cookie_auth"=[])),responses((status=201,body=ApiResponse<dto::UploadMediaDto>)))]
pub async fn site_upload(
    State(pool): State<PgPool>,
    CurrentUser(actor): CurrentUser,
    Extension(context): Extension<RequestContext>,
    upload: ImageUpload,
) -> AppResult<(
    axum::http::StatusCode,
    Json<ApiResponse<dto::UploadMediaDto>>,
)> {
    let ip_address = context.client_ip.map(|address| address.to_string());
    let result = service::upload_site(pool, actor, upload, ip_address).await?;
    Ok((
        axum::http::StatusCode::CREATED,
        Json(ApiResponse::ok(result)),
    ))
}
#[utoipa::path(post,path="/api/users/me/avatar",tag="media_uploads",request_body(content=dto::ImageUploadForm,content_type="multipart/form-data"),security(("bearer_auth"=[]),("cookie_auth"=[])),responses(
    (status=200,body=ApiResponse<dto::UploadMediaDto>),
    (status=403,body=ApiResponse<crate::config::FeatureDisabledDetails>,description="Normal session required, or avatar upload disabled (FEATURE_DISABLED with feature=avatar_upload)"),
    (status=503,body=crate::shared::EmptyResponse,description="Self-service policy unavailable")
))]
pub async fn avatar(
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    CurrentUser(actor): CurrentUser,
    upload: ImageUpload,
) -> AppResult<ApiResponse<dto::UploadMediaDto>> {
    let result = service::upload_avatar(pool, cache, actor, upload).await?;
    Ok(ApiResponse::ok(result))
}
