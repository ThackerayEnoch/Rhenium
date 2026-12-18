pub mod dto;
mod service;
use axum::body::Body;
use axum::extract::{Extension, FromRef, Path, Request, State};
use axum::http::{header, HeaderValue};
use axum::middleware::Next;
use axum::response::Response;
use axum::routing::{get, post};
use axum::{middleware, Json, Router};
use rhenium_auth::{perm, AuthSession, CurrentUser, PolicyGuard};
use rhenium_core::{ApiResponse, AppError, AppResult, ErrorCode, RequestContext};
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
    let actor = request
        .extensions()
        .get::<AuthSession>()
        .ok_or_else(|| AppError::biz(ErrorCode::AuthUnauthorized, "请先登录"))?;
    if !PolicyGuard::has_permission(actor, perm::NOTICE_MANAGE)
        && !PolicyGuard::has_permission(actor, perm::SYSTEM_CONFIG_UPDATE)
    {
        return Err(AppError::biz(ErrorCode::PermForbidden, "无权上传站点图片"));
    }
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
#[utoipa::path(post,path="/api/uploads/issue",tag="media_uploads",request_body(content=dto::ImageUploadForm,content_type="multipart/form-data"),security(("bearer_auth"=[]),("cookie_auth"=[])),responses((status=201,body=ApiResponse<dto::UploadMediaDto>)))]
pub async fn issue_upload(
    _actor: CurrentUser,
    upload: ImageUpload,
) -> AppResult<(
    axum::http::StatusCode,
    Json<ApiResponse<dto::UploadMediaDto>>,
)> {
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
#[utoipa::path(post,path="/api/users/me/avatar",tag="media_uploads",request_body(content=dto::ImageUploadForm,content_type="multipart/form-data"),security(("bearer_auth"=[]),("cookie_auth"=[])),responses((status=200,body=ApiResponse<dto::UploadMediaDto>)))]
pub async fn avatar(
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    CurrentUser(actor): CurrentUser,
    upload: ImageUpload,
) -> AppResult<ApiResponse<dto::UploadMediaDto>> {
    let result = service::upload_avatar(pool, cache, actor, upload).await?;
    Ok(ApiResponse::ok(result))
}
