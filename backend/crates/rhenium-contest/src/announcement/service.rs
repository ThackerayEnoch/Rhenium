use rhenium_auth::authz::ContestPolicy;
use rhenium_auth::AuthSession;
use rhenium_core::{AppError, AppResult, ContestId, ErrorCode, UtcDateTime};
use rhenium_infra::cache::{CacheClient, RedisKey};
use sqlx::PgPool;

use super::dto::*;
use crate::shared::{lock_access, read_access, record_admin_operation, validate_text, Audit};

pub(super) async fn list(
    pool: &PgPool,
    id: ContestId,
    actor: Option<&AuthSession>,
) -> AppResult<Vec<ContestAnnouncementDto>> {
    read_access(pool, id, actor, ContestPolicy::ContentRead)
        .await?
        .content(actor, UtcDateTime::now())?;
    let mut conn = pool.acquire().await.map_err(AppError::internal)?;
    sqlx::query_as(
        "SELECT id, contest_id, author_id, title, content, created_at, updated_at
         FROM contest_notification WHERE contest_id = $1 ORDER BY created_at DESC, id DESC",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(AppError::internal)
}

pub(super) async fn save(
    pool: &PgPool,
    cache: &CacheClient,
    id: ContestId,
    announcement_id: Option<i64>,
    audit: Audit<'_>,
    request: SaveContestAnnouncementRequest,
) -> AppResult<ContestAnnouncementDto> {
    ContestPolicy::StaffManage
        .cached(Some(audit.actor), id)
        .await?;
    let mut tx = pool.begin().await.map_err(AppError::internal)?;
    let (access, principal) = lock_access(&mut tx, id, audit.actor).await?;
    rhenium_auth::PolicyGuard::require_permission_prefix(
        &principal,
        rhenium_auth::perm::CONTEST_UPDATE,
    )?;
    access.role(Some(&principal)).require_manage()?;
    if let Some(announcement_id) = announcement_id {
        sqlx::query_scalar::<_, i64>(
            "SELECT id FROM contest_notification WHERE contest_id=$1 AND id=$2 FOR UPDATE",
        )
        .bind(id)
        .bind(announcement_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(AppError::internal)?
        .ok_or_else(not_found)?;
    }
    let title = validate_text(&request.title, 255, true)?;
    let content = validate_text(&request.content, 20_000, false)?;
    let (op, row): (_, ContestAnnouncementDto) = if let Some(announcement_id) = announcement_id {
        (
            "UPDATE",
            sqlx::query_as(
                "UPDATE contest_notification SET title=$3, content=$4 WHERE contest_id=$1 AND id=$2
             RETURNING id, contest_id, author_id, title, content, created_at, updated_at",
            )
            .bind(id)
            .bind(announcement_id)
            .bind(title)
            .bind(content)
            .fetch_one(&mut *tx)
            .await
            .map_err(AppError::internal)?,
        )
    } else {
        ("CREATE", sqlx::query_as(
            "INSERT INTO contest_notification (contest_id, author_id, title, content) VALUES ($1,$2,$3,$4)
             RETURNING id, contest_id, author_id, title, content, created_at, updated_at",
        ).bind(id).bind(audit.actor.user_id).bind(title).bind(content).fetch_one(&mut *tx).await.map_err(AppError::internal)?)
    };
    record_admin_operation(
        &mut tx,
        audit,
        op,
        "CONTEST_NOTIFICATION",
        Some(row.id),
        "保存竞赛公告",
        None,
    )
    .await?;
    rhenium_infra::db::bump_cache_epoch(&mut tx, "contest_announcements", id.get()).await?;
    tx.commit().await.map_err(AppError::internal)?;
    cache.invalidate_many(&[RedisKey::ContestInfo(id)]).await;
    Ok(row)
}

pub(super) async fn remove(
    pool: &PgPool,
    cache: &CacheClient,
    id: ContestId,
    announcement_id: i64,
    audit: Audit<'_>,
) -> AppResult<()> {
    ContestPolicy::StaffManage
        .cached(Some(audit.actor), id)
        .await?;
    let mut tx = pool.begin().await.map_err(AppError::internal)?;
    let (access, principal) = lock_access(&mut tx, id, audit.actor).await?;
    rhenium_auth::PolicyGuard::require_permission_prefix(
        &principal,
        rhenium_auth::perm::CONTEST_UPDATE,
    )?;
    access.role(Some(&principal)).require_manage()?;
    let result = sqlx::query("DELETE FROM contest_notification WHERE contest_id=$1 AND id=$2")
        .bind(id)
        .bind(announcement_id)
        .execute(&mut *tx)
        .await
        .map_err(AppError::internal)?;
    if result.rows_affected() == 0 {
        return Err(not_found());
    }
    record_admin_operation(
        &mut tx,
        audit,
        "DELETE",
        "CONTEST_NOTIFICATION",
        Some(announcement_id),
        "删除竞赛公告",
        None,
    )
    .await?;
    rhenium_infra::db::bump_cache_epoch(&mut tx, "contest_announcements", id.get()).await?;
    tx.commit().await.map_err(AppError::internal)?;
    cache.invalidate_many(&[RedisKey::ContestInfo(id)]).await;
    Ok(())
}

fn not_found() -> AppError {
    AppError::biz(ErrorCode::ContestNotificationNotFound, "竞赛公告不存在")
}
