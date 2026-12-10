use super::dto::{AdminNoticeQuery, CreateNoticeRequest, NoticeDto, UpdateNoticeRequest};
use crate::shared::{record_admin_operation, validation_error, AdminOperationContext};
use rhenium_auth::AuthSession;
use rhenium_core::{AppError, AppResult, ErrorCode, NoticeId, PageData, PageQuery};
use rhenium_infra::cache::{CacheClient, RedisKey};
use rhenium_infra::db::{in_transaction, PgPool};
use serde_json::json;

#[derive(sqlx::FromRow)]
struct NoticeRow {
    id: NoticeId,
    title: String,
    content: String,
    author_id: rhenium_core::UserId,
    is_visible: bool,
    is_pinned: bool,
    pin_priority: i32,
    created_at: rhenium_core::UtcDateTime,
    updated_at: rhenium_core::UtcDateTime,
    username: Option<String>,
    nickname: Option<String>,
}
impl From<NoticeRow> for NoticeDto {
    fn from(row: NoticeRow) -> Self {
        let author = Some(crate::shared::AuthorSummaryDto {
            id: row.author_id,
            username: row.username,
            nickname: row.nickname,
        });
        Self {
            id: row.id,
            title: row.title,
            content: row.content,
            author_id: row.author_id,
            author,
            is_visible: row.is_visible,
            is_pinned: row.is_pinned,
            pin_priority: row.pin_priority,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}
pub fn validate_notice(
    raw_title: &str,
    content: &str,
    is_pinned: bool,
    pin_priority: i32,
) -> AppResult<(String, String, i32)> {
    let title = raw_title.trim();
    if title.is_empty()
        || title.chars().count() > 128
        || title.contains(char::from(0))
        || content.trim().is_empty()
        || content.chars().count() > 100_000
        || content.contains(char::from(0))
    {
        return Err(validation_error("公告标题或正文长度无效"));
    }
    if is_pinned && pin_priority < 0 {
        return Err(validation_error("置顶优先级不能为负数"));
    }
    Ok((
        title.to_owned(),
        content.to_owned(),
        if is_pinned { pin_priority } else { 0 },
    ))
}
fn map_title_conflict(error: sqlx::Error) -> AppError {
    if let sqlx::Error::Database(database) = &error {
        if database.constraint() == Some("uk_notice_title") {
            return AppError::biz(ErrorCode::NoticeAlreadyExists, "公告标题已存在");
        }
    }
    AppError::internal(error)
}
pub(super) async fn list_public(
    pool: PgPool,
    cache: CacheClient,
    page: PageQuery,
) -> AppResult<PageData<NoticeDto>> {
    let page = page.validate()?;
    if page.page == 1 && page.page_size == 20 {
        if let Some(data) = cache.get_json(RedisKey::NoticeList).await {
            return Ok(data);
        }
    }
    let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM notice WHERE is_visible=TRUE")
        .fetch_one(&pool)
        .await
        .map_err(AppError::internal)?;
    let rows: Vec<NoticeRow> = sqlx::query_as("SELECT n.id,n.title,n.content,n.author_id,n.is_visible,n.is_pinned,n.pin_priority,n.created_at,n.updated_at,u.username,u.nickname FROM notice n LEFT JOIN user_account u ON u.id=n.author_id WHERE n.is_visible=TRUE ORDER BY n.is_pinned DESC,n.pin_priority DESC,n.created_at DESC,n.id DESC LIMIT $1 OFFSET $2")
        .bind(page.limit)
        .bind(page.offset)
        .fetch_all(&pool)
        .await
        .map_err(AppError::internal)?;
    let data = PageData::new(
        rows.into_iter().map(Into::into).collect(),
        total,
        page.page,
        page.page_size,
    );
    if page.page == 1 && page.page_size == 20 {
        cache.set_json(RedisKey::NoticeList, &data).await?;
    }
    Ok(data)
}
pub(super) async fn get_public(
    pool: PgPool,
    cache: CacheClient,
    id: NoticeId,
) -> AppResult<NoticeDto> {
    if let Some(data) = cache.get_json(RedisKey::NoticeInfo(id)).await {
        return Ok(data);
    }
    let row: Option<NoticeRow> = sqlx::query_as("SELECT n.id,n.title,n.content,n.author_id,n.is_visible,n.is_pinned,n.pin_priority,n.created_at,n.updated_at,u.username,u.nickname FROM notice n LEFT JOIN user_account u ON u.id=n.author_id WHERE n.id=$1 AND n.is_visible=TRUE")
        .bind(id)
        .fetch_optional(&pool)
        .await
        .map_err(AppError::internal)?;
    let dto = row
        .map(Into::into)
        .ok_or_else(|| AppError::biz(ErrorCode::NoticeNotFound, "公告不存在"))?;
    cache.set_json(RedisKey::NoticeInfo(id), &dto).await?;
    Ok(dto)
}
pub(super) async fn list_admin(
    pool: PgPool,
    query: AdminNoticeQuery,
) -> AppResult<PageData<NoticeDto>> {
    let defaults = PageQuery::default();
    let page = PageQuery {
        page: query.page.unwrap_or(defaults.page),
        page_size: query.page_size.unwrap_or(defaults.page_size),
    }
    .validate()?;
    let keyword = query
        .keyword
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if keyword.is_some_and(|value| value.contains('\0')) {
        return Err(validation_error("搜索关键词格式无效"));
    }
    let keyword = keyword.map(|value| format!("%{}%", crate::shared::escape_like_pattern(value)));
    let total: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM notice WHERE $1::text IS NULL OR title ILIKE $1 OR content ILIKE $1",
    )
    .bind(&keyword)
    .fetch_one(&pool)
    .await
    .map_err(AppError::internal)?;
    let rows: Vec<NoticeRow> = sqlx::query_as(
        "SELECT n.id, n.title, n.content, n.author_id, n.is_visible, n.is_pinned, n.pin_priority,
                n.created_at, n.updated_at, u.username, u.nickname
         FROM notice n LEFT JOIN user_account u ON u.id = n.author_id
         WHERE $1::text IS NULL OR n.title ILIKE $1 OR n.content ILIKE $1
         ORDER BY n.is_pinned DESC, n.pin_priority DESC, n.created_at DESC, n.id DESC LIMIT $2 OFFSET $3",
    )
        .bind(keyword)
        .bind(page.limit)
        .bind(page.offset)
        .fetch_all(&pool)
        .await
        .map_err(AppError::internal)?;
    Ok(PageData::new(
        rows.into_iter().map(Into::into).collect(),
        total,
        page.page,
        page.page_size,
    ))
}
pub(super) async fn create(
    pool: PgPool,
    cache: CacheClient,
    actor: AuthSession,
    request: CreateNoticeRequest,
    ip_address: Option<String>,
) -> AppResult<NoticeDto> {
    let (title, content, pin_priority) = validate_notice(
        &request.title,
        &request.content,
        request.is_pinned,
        request.pin_priority,
    )?;
    let item = in_transaction(&pool, move |tx| {
        Box::pin(async move {
            let row: NoticeRow = sqlx::query_as(
                "WITH inserted AS (
                    INSERT INTO notice (title, content, author_id, is_visible, is_pinned, pin_priority)
                    VALUES ($1, $2, $3, $4, $5, $6)
                    RETURNING id, title, content, author_id, is_visible, is_pinned, pin_priority,
                              created_at, updated_at
                ) SELECT n.*, u.username, u.nickname FROM inserted n
                  LEFT JOIN user_account u ON u.id = n.author_id",
            )
            .bind(&title)
            .bind(content)
            .bind(actor.user_id)
            .bind(request.is_visible)
            .bind(request.is_pinned)
            .bind(pin_priority)
            .fetch_one(&mut **tx)
            .await
            .map_err(map_title_conflict)?;
            record_admin_operation(
                tx,
                actor.user_id,
                "notice.create",
                "notice",
                Some(row.id.get()),
                AdminOperationContext {
                    summary: "创建公告",
                    detail: Some(&json!({"title": title})),
                    ip_address: ip_address.as_deref(),
                },
            )
            .await?;
            Ok(row.into())
        })
    }).await?;
    cache.invalidate_many(&[RedisKey::NoticeList]).await;
    Ok(item)
}
pub(super) async fn update(
    pool: PgPool,
    cache: CacheClient,
    actor: AuthSession,
    id: NoticeId,
    request: UpdateNoticeRequest,
    ip_address: Option<String>,
) -> AppResult<NoticeDto> {
    let item = in_transaction(&pool, move |tx| {
        Box::pin(async move {
            let (visible, pinned, priority): (bool, bool, i32) = sqlx::query_as(
                "SELECT is_visible, is_pinned, pin_priority FROM notice WHERE id = $1 FOR UPDATE",
            )
            .bind(id)
            .fetch_optional(&mut **tx)
            .await
            .map_err(AppError::internal)?
            .ok_or_else(|| AppError::biz(ErrorCode::NoticeNotFound, "公告不存在"))?;
            let pinned = request.is_pinned.unwrap_or(pinned);
            let (title, content, pin_priority) = validate_notice(
                &request.title,
                &request.content,
                pinned,
                request.pin_priority.unwrap_or(priority),
            )?;
            let row: NoticeRow = sqlx::query_as(
                "WITH updated AS (
                    UPDATE notice SET title = $2, content = $3, is_visible = $4, is_pinned = $5,
                        pin_priority = $6, updated_by = $7 WHERE id = $1
                    RETURNING id, title, content, author_id, is_visible, is_pinned, pin_priority,
                              created_at, updated_at
                ) SELECT n.*, u.username, u.nickname FROM updated n
                  LEFT JOIN user_account u ON u.id = n.author_id",
            )
            .bind(id)
            .bind(title)
            .bind(content)
            .bind(request.is_visible.unwrap_or(visible))
            .bind(pinned)
            .bind(pin_priority)
            .bind(actor.user_id)
            .fetch_one(&mut **tx)
            .await
            .map_err(map_title_conflict)?;
            record_admin_operation(
                tx,
                actor.user_id,
                "notice.update",
                "notice",
                Some(id.get()),
                AdminOperationContext {
                    summary: "更新公告",
                    detail: None,
                    ip_address: ip_address.as_deref(),
                },
            )
            .await?;
            Ok(row.into())
        })
    })
    .await?;
    cache
        .invalidate_many(&[RedisKey::NoticeInfo(id), RedisKey::NoticeList])
        .await;
    Ok(item)
}
pub(super) async fn remove(
    pool: PgPool,
    cache: CacheClient,
    actor: AuthSession,
    id: NoticeId,
    ip_address: Option<String>,
) -> AppResult<()> {
    in_transaction(&pool, move |tx| {
        Box::pin(async move {
            let result = sqlx::query("DELETE FROM notice WHERE id=$1")
                .bind(id)
                .execute(&mut **tx)
                .await
                .map_err(AppError::internal)?;
            if result.rows_affected() == 0 {
                return Err(AppError::biz(ErrorCode::NoticeNotFound, "公告不存在"));
            }
            record_admin_operation(
                tx,
                actor.user_id,
                "notice.delete",
                "notice",
                Some(id.get()),
                AdminOperationContext {
                    summary: "删除公告",
                    detail: None,
                    ip_address: ip_address.as_deref(),
                },
            )
            .await
        })
    })
    .await?;
    cache
        .invalidate_many(&[RedisKey::NoticeInfo(id), RedisKey::NoticeList])
        .await;
    Ok(())
}
