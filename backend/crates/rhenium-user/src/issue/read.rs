use std::collections::BTreeMap;

use rhenium_auth::{AuthSession, PolicyGuard};
use rhenium_core::{
    AppError, AppResult, ErrorCode, IssueId, PageData, PageQuery, UserId, UtcDateTime,
};
use rhenium_infra::db::PgPool;
use sqlx::PgExecutor;

use super::super::dto::{IssueCommentDto, IssueDetailDto, IssueDto, IssueListQuery, IssueTagDto};
use super::super::service::{can_view_issue, validate_issue_status, validate_priority};
use super::super::{cached_issue_role, IssuePolicy};
use crate::shared::{escape_like_pattern, validation_error, AuthorSummaryDto};
use rhenium_auth::perm;

#[derive(sqlx::FromRow)]
pub(crate) struct IssueRow {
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
    pub(crate) fn into_dto(self, tags: Vec<IssueTagDto>) -> IssueDto {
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

pub(crate) fn not_found() -> AppError {
    AppError::biz(ErrorCode::IssueNotFound, "工单不存在")
}

pub(crate) async fn load_tags<'e>(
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

pub(crate) async fn list(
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

pub(crate) async fn find_issue<'e>(
    executor: impl PgExecutor<'e>,
    id: IssueId,
) -> AppResult<IssueRow> {
    sqlx::query_as(
        "SELECT i.id, i.user_id, i.title, i.description, i.status, i.is_visible, i.priority, i.created_at, i.updated_at,
                u.username, u.nickname, (SELECT COUNT(*) FROM issue_comment c WHERE c.issue_id = i.id) AS comment_count
         FROM issue i LEFT JOIN user_account u ON u.id = i.user_id WHERE i.id = $1",
    ).bind(id).fetch_optional(executor).await.map_err(AppError::internal)?.ok_or_else(not_found)
}

pub(crate) async fn detail(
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
