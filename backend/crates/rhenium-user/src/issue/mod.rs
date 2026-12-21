pub mod dto;
mod service;
use crate::shared::gated_permission;
use axum::extract::{Extension, FromRef, Path, Query, State};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
pub use dto::IssueEditRole;
use rhenium_auth::authz::AuthzContext;
use rhenium_auth::{perm, AuthSession, CurrentUser, OptionalUser, PolicyGuard};
use rhenium_core::{
    ApiResponse, AppError, AppResult, ErrorCode, IssueId, PageData, RequestContext, UserId,
};
use rhenium_infra::authz_read::AuthzResource;
use rhenium_infra::db::PgPool;
pub use service::{
    can_update_issue, can_view_issue, validate_comment, validate_issue, validate_issue_status,
};

#[derive(Clone, Copy)]
enum IssuePolicy {
    View,
    Update,
    Comment,
}

async fn cached_issue_role(
    actor: Option<&AuthSession>,
    id: IssueId,
    policy: IssuePolicy,
) -> AppResult<Option<bool>> {
    let name = match policy {
        IssuePolicy::View => "issue:view",
        IssuePolicy::Update => "issue:edit_role",
        IssuePolicy::Comment => "issue:comment_role",
    };
    AuthzContext::resource(
        actor,
        name,
        AuthzResource::Issue(id),
        move |conn, actor, _, _| {
            Box::pin(async move {
                let not_found = || AppError::biz(ErrorCode::IssueNotFound, "工单不存在");
                let (owner, visible): (UserId, bool) =
                    sqlx::query_as("SELECT user_id, is_visible FROM issue WHERE id = $1")
                        .bind(id)
                        .fetch_optional(conn)
                        .await
                        .map_err(AppError::internal)?
                        .ok_or_else(not_found)?;
                if matches!(policy, IssuePolicy::Update) {
                    return service::issue_edit_role(actor, owner)
                        .map(|role| role == IssueEditRole::Manager);
                }
                if !can_view_issue(Some(actor), owner, visible) {
                    return Err(not_found());
                }
                Ok(matches!(policy, IssuePolicy::Comment)
                    && PolicyGuard::has_permission(actor, perm::ISSUE_MANAGE))
            })
        },
    )
    .await
}

pub(super) fn optional_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
{
    Router::new()
        .route("/issues", get(list))
        .route("/issues/{id}", get(detail))
}
pub(super) fn authenticated_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
{
    Router::new()
        .route("/issues", post(create))
        .route("/issues/{id}", put(update))
        .route("/issues/{id}/comments", post(comment))
}
pub fn admin_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
{
    gated_permission(
        Router::new().route("/issues/{id}", delete(remove)),
        perm::ISSUE_MANAGE,
    )
    .merge(gated_permission(
        Router::new().route("/issues/{id}/comments/{comment_id}", delete(remove_comment)),
        perm::ISSUE_MANAGE,
    ))
}
#[utoipa::path(get,operation_id = "issue_list", path="/api/issues",tag="issue_tracker",security(("bearer_auth"=[]),("cookie_auth"=[])),params(("page"=Option<u32>,Query),("page_size"=Option<u32>,Query),("status"=Option<i16>,Query),("priority"=Option<i16>,Query),("tag_id"=Option<i64>,Query),("keyword"=Option<String>,Query),("mine"=Option<bool>,Query),("exclude_closed"=Option<bool>,Query)),responses((status=200,body=ApiResponse<PageData<dto::IssueDto>>)))]
pub async fn list(
    State(pool): State<PgPool>,
    OptionalUser(actor): OptionalUser,
    Query(query): Query<dto::IssueListQuery>,
) -> AppResult<ApiResponse<PageData<dto::IssueDto>>> {
    Ok(ApiResponse::ok(service::list(pool, actor, query).await?))
}
#[utoipa::path(get,path="/api/issues/{id}",tag="issue_tracker",security(("bearer_auth"=[]),("cookie_auth"=[])),params(("id"=IssueId,Path)),responses((status=200,body=ApiResponse<dto::IssueDetailDto>)))]
pub async fn detail(
    State(pool): State<PgPool>,
    OptionalUser(actor): OptionalUser,
    Path(id): Path<IssueId>,
) -> AppResult<ApiResponse<dto::IssueDetailDto>> {
    Ok(ApiResponse::ok(service::detail(pool, actor, id).await?))
}
#[utoipa::path(post,operation_id = "issue_create", path="/api/issues",tag="issue_tracker",security(("bearer_auth"=[]),("cookie_auth"=[])),request_body=dto::CreateIssueRequest,responses(
    (status=201,body=ApiResponse<dto::IssueDto>),
    (status=401,body=crate::shared::EmptyResponse,description="Authentication required"),
    (status=403,body=ApiResponse<crate::config::FeatureDisabledDetails>,description="Normal session required, or FEATURE_DISABLED with feature=issue_feedback"),
    (status=503,body=crate::shared::EmptyResponse,description="SERVICE_UNAVAILABLE: issue feedback policy unreadable")
))]
pub async fn create(
    State(pool): State<PgPool>,
    CurrentUser(actor): CurrentUser,
    Json(request): Json<dto::CreateIssueRequest>,
) -> AppResult<(axum::http::StatusCode, Json<ApiResponse<dto::IssueDto>>)> {
    Ok((
        axum::http::StatusCode::CREATED,
        Json(ApiResponse::ok(
            service::create(pool, actor, request).await?,
        )),
    ))
}
#[utoipa::path(put,operation_id = "issue_update", path="/api/issues/{id}",tag="issue_tracker",security(("bearer_auth"=[]),("cookie_auth"=[])),params(("id"=IssueId,Path)),request_body=dto::UpdateIssueRequest,responses(
    (status=200,body=ApiResponse<dto::IssueDto>),
    (status=401,body=crate::shared::EmptyResponse,description="Authentication required"),
    (status=403,body=ApiResponse<crate::config::FeatureDisabledDetails>,description="Normal session or edit permission required, or FEATURE_DISABLED for owner edits with feature=issue_feedback"),
    (status=404,body=crate::shared::EmptyResponse,description="ISSUE_NOT_FOUND under existing resource access rules"),
    (status=503,body=crate::shared::EmptyResponse,description="SERVICE_UNAVAILABLE: issue feedback policy unreadable")
))]
pub async fn update(
    State(pool): State<PgPool>,
    CurrentUser(actor): CurrentUser,
    Path(id): Path<IssueId>,
    Extension(context): Extension<RequestContext>,
    Json(request): Json<dto::UpdateIssueRequest>,
) -> AppResult<ApiResponse<dto::IssueDto>> {
    let ip_address = context.client_ip.map(|address| address.to_string());
    Ok(ApiResponse::ok(
        service::update(pool, actor, id, request, ip_address).await?,
    ))
}
#[utoipa::path(delete,operation_id = "issue_remove", path="/api/admin/issues/{id}",tag="admin",security(("bearer_auth"=[]),("cookie_auth"=[])),params(("id"=IssueId,Path)),responses((status=200,body=crate::shared::EmptyResponse)))]
pub async fn remove(
    State(pool): State<PgPool>,
    CurrentUser(actor): CurrentUser,
    Path(id): Path<IssueId>,
    Extension(context): Extension<RequestContext>,
) -> AppResult<ApiResponse<()>> {
    let ip_address = context.client_ip.map(|address| address.to_string());
    service::remove(pool, actor, id, ip_address).await?;
    Ok(ApiResponse::empty())
}
#[utoipa::path(post,path="/api/issues/{id}/comments",tag="issue_tracker",security(("bearer_auth"=[]),("cookie_auth"=[])),params(("id"=IssueId,Path)),request_body=dto::CreateCommentRequest,responses(
    (status=201,body=ApiResponse<dto::IssueCommentDto>),
    (status=401,body=crate::shared::EmptyResponse,description="Authentication required"),
    (status=403,body=ApiResponse<crate::config::FeatureDisabledDetails>,description="Normal session required, or FEATURE_DISABLED for ordinary replies with feature=issue_feedback"),
    (status=404,body=crate::shared::EmptyResponse,description="ISSUE_NOT_FOUND under existing resource access rules"),
    (status=503,body=crate::shared::EmptyResponse,description="SERVICE_UNAVAILABLE: issue feedback policy unreadable")
))]
pub async fn comment(
    State(pool): State<PgPool>,
    CurrentUser(actor): CurrentUser,
    Path(id): Path<IssueId>,
    Json(request): Json<dto::CreateCommentRequest>,
) -> AppResult<(
    axum::http::StatusCode,
    Json<ApiResponse<dto::IssueCommentDto>>,
)> {
    let comment = service::comment(pool, actor, id, request).await?;
    Ok((
        axum::http::StatusCode::CREATED,
        Json(ApiResponse::ok(comment)),
    ))
}
#[utoipa::path(delete,path="/api/admin/issues/{id}/comments/{comment_id}",tag="admin",security(("bearer_auth"=[]),("cookie_auth"=[])),params(("id"=IssueId,Path),("comment_id"=i64,Path)),responses((status=200,body=crate::shared::EmptyResponse)))]
pub async fn remove_comment(
    State(pool): State<PgPool>,
    CurrentUser(actor): CurrentUser,
    Path((id, comment_id)): Path<(IssueId, i64)>,
    Extension(context): Extension<RequestContext>,
) -> AppResult<ApiResponse<()>> {
    let ip_address = context.client_ip.map(|address| address.to_string());
    service::remove_comment(pool, actor, id, comment_id, ip_address).await?;
    Ok(ApiResponse::empty())
}
