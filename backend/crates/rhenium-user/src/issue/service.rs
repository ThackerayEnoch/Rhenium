use std::collections::BTreeMap;

use rhenium_auth::{authz::tx_check, perm, AuthSession, PolicyGuard};
use rhenium_core::{
    AppError, AppResult, ErrorCode, IssueId, PageData, PageQuery, UserId, UtcDateTime,
};
use rhenium_infra::db::{bump_cache_epoch, in_transaction, PgPool};
use sqlx::{PgConnection, PgExecutor};

use super::dto::{
    CreateCommentRequest, CreateIssueRequest, IssueCommentDto, IssueDetailDto, IssueDto,
    IssueEditRole, IssueListQuery, IssueTagDto, UpdateIssueRequest,
};
use super::{cached_issue_role, IssuePolicy};
use crate::shared::{
    escape_like_pattern, record_admin_operation, validation_error, AdminOperationContext,
    AuthorSummaryDto,
};

const CLOSED_STATUS: i16 = 4;
const MAX_DISTINCT_TAGS: usize = 10;
const MAX_REQUESTED_TAGS: usize = 100;

pub fn can_view_issue(actor: Option<&AuthSession>, author_id: UserId, is_visible: bool) -> bool {
    is_visible
        || actor.is_some_and(|session| {
            session.user_id == author_id
                || PolicyGuard::has_permission(session, perm::ISSUE_VIEW_ALL)
        })
}

pub fn can_update_issue(
    actor: &AuthSession,
    author_id: UserId,
    current_status: i16,
) -> AppResult<IssueEditRole> {
    let role = issue_edit_role(actor, author_id)?;
    if role == IssueEditRole::Owner && current_status == CLOSED_STATUS {
        return Err(AppError::biz(ErrorCode::BadRequest, "已关闭工单不可修改"));
    }
    Ok(role)
}

pub(super) fn issue_edit_role(actor: &AuthSession, author_id: UserId) -> AppResult<IssueEditRole> {
    if PolicyGuard::has_permission(actor, perm::ISSUE_MANAGE) {
        return Ok(IssueEditRole::Manager);
    }
    PolicyGuard::require_owner_or_permission(actor, author_id, perm::ISSUE_MANAGE)?;
    Ok(IssueEditRole::Owner)
}

pub fn validate_issue_status(status: i16) -> AppResult<()> {
    if !(0..=CLOSED_STATUS).contains(&status) {
        return Err(validation_error("工单状态无效"));
    }
    Ok(())
}

fn validate_priority(priority: i16) -> AppResult<()> {
    if !(0..=2).contains(&priority) {
        return Err(validation_error("工单优先级无效"));
    }
    Ok(())
}

fn normalize_tags(mut tag_ids: Vec<i64>) -> AppResult<Vec<i64>> {
    if tag_ids.len() > MAX_REQUESTED_TAGS {
        return Err(validation_error("工单标签数量过多"));
    }
    tag_ids.sort_unstable();
    tag_ids.dedup();
    if tag_ids.len() > MAX_DISTINCT_TAGS || tag_ids.first().is_some_and(|id| *id <= 0) {
        return Err(validation_error("工单标签无效"));
    }
    Ok(tag_ids)
}

pub fn validate_issue(
    title: &str,
    description: Option<&str>,
    priority: i16,
    tag_ids: &[i64],
) -> AppResult<()> {
    validate_issue_fields(Some(title), description, Some(priority))?;
    normalize_tags(tag_ids.to_vec())?;
    Ok(())
}

fn validate_issue_fields(
    title: Option<&str>,
    description: Option<&str>,
    priority: Option<i16>,
) -> AppResult<()> {
    if title
        .map(str::trim)
        .is_some_and(|text| text.is_empty() || text.chars().count() > 64 || text.contains('\0'))
        || description.is_some_and(|text| text.chars().count() > 10_000 || text.contains('\0'))
    {
        return Err(validation_error("工单标题或描述无效"));
    }
    if let Some(priority) = priority {
        validate_priority(priority)?;
    }
    Ok(())
}

pub fn validate_comment(content: &str, status: i16, manager: bool) -> AppResult<String> {
    if status == CLOSED_STATUS && !manager {
        return Err(AppError::biz(ErrorCode::BadRequest, "已关闭工单不可评论"));
    }
    let text = content.trim();
    if text.is_empty() || text.chars().count() > 10_000 || text.contains('\0') {
        return Err(validation_error("评论长度或格式无效"));
    }
    Ok(text.to_owned())
}

#[derive(sqlx::FromRow)]
struct IssueRow {
    id: IssueId,
    user_id: UserId,
    title: String,
    description: Option<String>,
    status: i16,
    is_visible: bool,
    priority: i16,
    created_at: UtcDateTime,
    updated_at: UtcDateTime,
    username: Option<String>,
    nickname: Option<String>,
    comment_count: i64,
}

impl IssueRow {
    fn into_dto(self, tags: Vec<IssueTagDto>) -> IssueDto {
        IssueDto {
            id: self.id,
            user_id: self.user_id,
            title: self.title,
            description: self.description,
            status: self.status,
            is_visible: self.is_visible,
            priority: self.priority,
            created_at: self.created_at,
            updated_at: self.updated_at,
            tags,
            author: AuthorSummaryDto {
                id: self.user_id,
                username: self.username,
                nickname: self.nickname,
            },
            comment_count: self.comment_count,
        }
    }
}

#[derive(sqlx::FromRow)]
struct TaggedIssue {
    issue_id: IssueId,
    #[sqlx(flatten)]
    tag: IssueTagDto,
}

fn not_found() -> AppError {
    AppError::biz(ErrorCode::IssueNotFound, "工单不存在")
}

async fn load_tags<'e>(
    executor: impl PgExecutor<'e>,
    ids: &[i64],
) -> AppResult<BTreeMap<i64, Vec<IssueTagDto>>> {
    if ids.is_empty() {
        return Ok(BTreeMap::new());
    }
    let rows: Vec<TaggedIssue> = sqlx::query_as(
        "SELECT it.issue_id, t.id, t.name, t.color FROM issue_tag it JOIN tag t ON t.id = it.tag_id
         WHERE it.issue_id = ANY($1) ORDER BY it.issue_id, t.id",
    )
    .bind(ids)
    .fetch_all(executor)
    .await
    .map_err(AppError::internal)?;
    let mut tags: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for row in rows {
        tags.entry(row.issue_id.get()).or_default().push(row.tag);
    }
    Ok(tags)
}

pub(super) async fn list(
    pool: PgPool,
    actor: Option<AuthSession>,
    query: IssueListQuery,
) -> AppResult<PageData<IssueDto>> {
    let defaults = PageQuery::default();
    let page = PageQuery {
        page: query.page.unwrap_or(defaults.page),
        page_size: query.page_size.unwrap_or(defaults.page_size),
    }
    .validate()?;
    let actor_id = actor.as_ref().map(|session| session.user_id);
    let mine = if query.mine == Some(true) {
        Some(actor_id.ok_or_else(|| AppError::biz(ErrorCode::AuthUnauthorized, "请先登录"))?)
    } else {
        None
    };
    if let Some(status) = query.status {
        validate_issue_status(status)?;
    }
    if let Some(priority) = query.priority {
        validate_priority(priority)?;
    }
    let all = actor
        .as_ref()
        .is_some_and(|session| PolicyGuard::has_permission(session, perm::ISSUE_VIEW_ALL));
    let keyword = query
        .keyword
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty());
    if keyword.is_some_and(|text| text.contains('\0')) {
        return Err(validation_error("搜索关键词格式无效"));
    }
    let keyword = keyword.map(|text| format!("%{}%", escape_like_pattern(text)));
    let total = sqlx::query_scalar(
        "SELECT COUNT(*) FROM issue i
         WHERE (i.is_visible OR i.user_id = $1 OR $2) AND ($3::bigint IS NULL OR i.user_id = $3)
             AND ($4::smallint IS NULL OR i.status = $4) AND ($5::smallint IS NULL OR i.priority = $5)
             AND ($6::bigint IS NULL OR EXISTS (SELECT 1 FROM issue_tag it WHERE it.issue_id = i.id AND it.tag_id = $6))
             AND ($7::text IS NULL OR i.title ILIKE $7 OR i.description ILIKE $7)
             AND (NOT COALESCE($8::bool, FALSE) OR i.status <> 4)",
    ).bind(actor_id).bind(all).bind(mine).bind(query.status).bind(query.priority).bind(query.tag_id).bind(&keyword).bind(query.exclude_closed)
        .fetch_one(&pool).await.map_err(AppError::internal)?;
    let rows: Vec<IssueRow> = sqlx::query_as(
        "WITH page AS (
            SELECT i.id, i.user_id, i.title, i.description, i.status, i.is_visible, i.priority, i.created_at, i.updated_at
            FROM issue i
            WHERE (i.is_visible OR i.user_id = $1 OR $2) AND ($3::bigint IS NULL OR i.user_id = $3)
                AND ($4::smallint IS NULL OR i.status = $4) AND ($5::smallint IS NULL OR i.priority = $5)
                AND ($6::bigint IS NULL OR EXISTS (SELECT 1 FROM issue_tag it WHERE it.issue_id = i.id AND it.tag_id = $6))
                AND ($7::text IS NULL OR i.title ILIKE $7 OR i.description ILIKE $7)
                AND (NOT COALESCE($8::bool, FALSE) OR i.status <> 4)
            ORDER BY i.created_at DESC, i.id DESC LIMIT $9 OFFSET $10
        ), comment_counts AS (
            SELECT c.issue_id, COUNT(*) AS comment_count FROM issue_comment c JOIN page p ON p.id = c.issue_id GROUP BY c.issue_id
        ) SELECT p.*, u.username, u.nickname, COALESCE(cc.comment_count, 0) AS comment_count
          FROM page p LEFT JOIN user_account u ON u.id = p.user_id
          LEFT JOIN comment_counts cc ON cc.issue_id = p.id ORDER BY p.created_at DESC, p.id DESC",
    ).bind(actor_id).bind(all).bind(mine).bind(query.status).bind(query.priority).bind(query.tag_id).bind(keyword).bind(query.exclude_closed)
        .bind(page.limit).bind(page.offset).fetch_all(&pool).await.map_err(AppError::internal)?;
    let ids: Vec<_> = rows.iter().map(|row| row.id.get()).collect();
    let mut tags = load_tags(&pool, &ids).await?;
    let items = rows
        .into_iter()
        .map(|row| {
            let issue_tags = tags.remove(&row.id.get()).unwrap_or_default();
            row.into_dto(issue_tags)
        })
        .collect();
    Ok(PageData::new(items, total, page.page, page.page_size))
}

async fn find_issue<'e>(executor: impl PgExecutor<'e>, id: IssueId) -> AppResult<IssueRow> {
    sqlx::query_as(
        "SELECT i.id, i.user_id, i.title, i.description, i.status, i.is_visible, i.priority, i.created_at, i.updated_at,
                u.username, u.nickname, (SELECT COUNT(*) FROM issue_comment c WHERE c.issue_id = i.id) AS comment_count
         FROM issue i LEFT JOIN user_account u ON u.id = i.user_id WHERE i.id = $1",
    ).bind(id).fetch_optional(executor).await.map_err(AppError::internal)?.ok_or_else(not_found)
}

pub(super) async fn detail(
    pool: PgPool,
    actor: Option<AuthSession>,
    id: IssueId,
) -> AppResult<IssueDetailDto> {
    cached_issue_role(actor.as_ref(), id, IssuePolicy::View).await?;
    let row = find_issue(&pool, id).await?;
    if !can_view_issue(actor.as_ref(), row.user_id, row.is_visible) {
        return Err(not_found());
    }
    let mut tags = load_tags(&pool, &[id.get()]).await?;
    let comments: Vec<IssueCommentDto> = sqlx::query_as(
        "SELECT id, issue_id, user_id, content, created_at, updated_at FROM issue_comment
         WHERE issue_id = $1 ORDER BY created_at ASC, id ASC",
    )
    .bind(id)
    .fetch_all(&pool)
    .await
    .map_err(AppError::internal)?;
    let mut issue = row.into_dto(tags.remove(&id.get()).unwrap_or_default());
    issue.comment_count = comments.len() as i64;
    Ok(IssueDetailDto { issue, comments })
}

async fn lock_issue(connection: &mut PgConnection, id: IssueId) -> AppResult<(UserId, i16, bool)> {
    sqlx::query_as("SELECT user_id, status, is_visible FROM issue WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(connection)
        .await
        .map_err(AppError::internal)?
        .ok_or_else(not_found)
}

async fn insert_tags(connection: &mut PgConnection, id: IssueId, ids: &[i64]) -> AppResult<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let enabled: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM tag WHERE id = ANY($1) AND is_enabled ORDER BY id FOR SHARE",
    )
    .bind(ids)
    .fetch_all(&mut *connection)
    .await
    .map_err(AppError::internal)?;
    if enabled != ids {
        return Err(validation_error("工单标签不存在或已停用"));
    }
    sqlx::query("INSERT INTO issue_tag (issue_id, tag_id) SELECT $1, UNNEST($2::bigint[])")
        .bind(id)
        .bind(ids)
        .execute(connection)
        .await
        .map_err(AppError::internal)?;
    Ok(())
}

async fn read_written_issue(connection: &mut PgConnection, id: IssueId) -> AppResult<IssueDto> {
    let row = find_issue(&mut *connection, id).await?;
    let mut tags = load_tags(connection, &[id.get()]).await?;
    Ok(row.into_dto(tags.remove(&id.get()).unwrap_or_default()))
}

pub(super) async fn create(
    pool: PgPool,
    actor: AuthSession,
    request: CreateIssueRequest,
) -> AppResult<IssueDto> {
    let tags = normalize_tags(request.tag_ids.unwrap_or_default())?;
    let priority = request.priority.unwrap_or(0);
    validate_issue(
        &request.title,
        request.description.as_deref(),
        priority,
        &[],
    )?;
    in_transaction(&pool, move |tx| {
        Box::pin(async move {
            tx_check::actor(tx, &actor).await?;
            let id = sqlx::query_scalar(
                "INSERT INTO issue (user_id, title, description, priority, is_visible)
             VALUES ($1, $2, $3, $4, $5) RETURNING id",
            )
            .bind(actor.user_id)
            .bind(request.title.trim())
            .bind(request.description)
            .bind(priority)
            .bind(request.is_visible.unwrap_or(true))
            .fetch_one(&mut **tx)
            .await
            .map_err(AppError::internal)?;
            insert_tags(tx, id, &tags).await?;
            bump_cache_epoch(tx, "issue_create", 0).await?;
            read_written_issue(tx, id).await
        })
    })
    .await
}

pub(super) async fn update(
    pool: PgPool,
    actor: AuthSession,
    id: IssueId,
    request: UpdateIssueRequest,
    ip_address: Option<String>,
) -> AppResult<IssueDto> {
    cached_issue_role(Some(&actor), id, IssuePolicy::Update).await?;
    in_transaction(&pool, move |tx| Box::pin(async move {
        let (owner, status, _) = lock_issue(tx, id).await?;
        let actor = tx_check::actor(tx, &actor).await?;
        let role = can_update_issue(&actor, owner, status)?;
        if role == IssueEditRole::Owner && (request.priority.is_some() || request.status.is_some_and(|value| value != CLOSED_STATUS)) {
            return Err(AppError::biz(ErrorCode::PermForbidden, "作者只能关闭工单，不能修改优先级或其他状态"));
        }
        let status = request.status.unwrap_or(status);
        validate_issue_status(status)?;
        validate_issue_fields(request.title.as_deref(), request.description.as_deref(), request.priority)?;
        sqlx::query(
            "UPDATE issue SET title = COALESCE($2, title), description = COALESCE($3, description),
                 status = $4, priority = COALESCE($5, priority), is_visible = COALESCE($6, is_visible) WHERE id = $1",
        ).bind(id).bind(request.title.as_deref().map(str::trim)).bind(request.description).bind(status)
            .bind(request.priority).bind(request.is_visible).execute(&mut **tx).await.map_err(AppError::internal)?;
        if let Some(ids) = request.tag_ids {
            let tags = normalize_tags(ids)?;
            sqlx::query("DELETE FROM issue_tag WHERE issue_id = $1").bind(id).execute(&mut **tx).await.map_err(AppError::internal)?;
            insert_tags(tx, id, &tags).await?;
        }
        if role == IssueEditRole::Manager {
            record_admin_operation(
                tx,
                actor.user_id,
                "issue.update",
                "issue",
                Some(id.get()),
                AdminOperationContext {
                    summary: "更新工单",
                    detail: None,
                    ip_address: ip_address.as_deref(),
                },
            )
            .await?;
        }
        bump_cache_epoch(tx, "issue_meta", id.get()).await?;
        read_written_issue(tx, id).await
    })).await
}

pub(super) async fn remove(
    pool: PgPool,
    actor: AuthSession,
    id: IssueId,
    ip_address: Option<String>,
) -> AppResult<()> {
    in_transaction(&pool, move |tx| {
        Box::pin(async move {
            lock_issue(tx, id).await?;
            let actor = tx_check::actor(tx, &actor).await?;
            PolicyGuard::require_permission(&actor, perm::ISSUE_MANAGE)?;
            sqlx::query("DELETE FROM issue_comment WHERE issue_id = $1")
                .bind(id)
                .execute(&mut **tx)
                .await
                .map_err(AppError::internal)?;
            sqlx::query("DELETE FROM issue_tag WHERE issue_id = $1")
                .bind(id)
                .execute(&mut **tx)
                .await
                .map_err(AppError::internal)?;
            sqlx::query("DELETE FROM issue WHERE id = $1")
                .bind(id)
                .execute(&mut **tx)
                .await
                .map_err(AppError::internal)?;
            bump_cache_epoch(tx, "issue_meta", id.get()).await?;
            record_admin_operation(
                tx,
                actor.user_id,
                "issue.delete",
                "issue",
                Some(id.get()),
                AdminOperationContext {
                    summary: "删除工单",
                    detail: None,
                    ip_address: ip_address.as_deref(),
                },
            )
            .await
        })
    })
    .await
}

pub(super) async fn comment(
    pool: PgPool,
    actor: AuthSession,
    id: IssueId,
    request: CreateCommentRequest,
) -> AppResult<IssueCommentDto> {
    cached_issue_role(Some(&actor), id, IssuePolicy::Comment).await?;
    in_transaction(&pool, move |tx| {
        Box::pin(async move {
            let (author_id, status, visible) = lock_issue(tx, id).await?;
            let actor = tx_check::actor(tx, &actor).await?;
            if !can_view_issue(Some(&actor), author_id, visible) {
                return Err(not_found());
            }
            let manager = PolicyGuard::has_permission(&actor, perm::ISSUE_MANAGE);
            let content = validate_comment(&request.content, status, manager)?;
            sqlx::query_as(
                "INSERT INTO issue_comment (issue_id, user_id, content) VALUES ($1, $2, $3)
             RETURNING id, issue_id, user_id, content, created_at, updated_at",
            )
            .bind(id)
            .bind(actor.user_id)
            .bind(content)
            .fetch_one(&mut **tx)
            .await
            .map_err(AppError::internal)
        })
    })
    .await
}

pub(super) async fn remove_comment(
    pool: PgPool,
    actor: AuthSession,
    id: IssueId,
    comment_id: i64,
    ip_address: Option<String>,
) -> AppResult<()> {
    in_transaction(&pool, move |tx| {
        Box::pin(async move {
            lock_issue(tx, id).await?;
            let actor = tx_check::actor(tx, &actor).await?;
            PolicyGuard::require_permission(&actor, perm::ISSUE_MANAGE)?;
            let result = sqlx::query("DELETE FROM issue_comment WHERE id = $1 AND issue_id = $2")
                .bind(comment_id)
                .bind(id)
                .execute(&mut **tx)
                .await
                .map_err(AppError::internal)?;
            if result.rows_affected() == 0 {
                return Err(not_found());
            }
            record_admin_operation(
                tx,
                actor.user_id,
                "issue_comment.delete",
                "issue_comment",
                Some(comment_id),
                AdminOperationContext {
                    summary: "删除工单评论",
                    detail: None,
                    ip_address: ip_address.as_deref(),
                },
            )
            .await
        })
    })
    .await
}
