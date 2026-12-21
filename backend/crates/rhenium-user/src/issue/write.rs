use rhenium_auth::{authz::tx_check, perm, AuthSession, PolicyGuard};
use rhenium_core::{AppError, AppResult, ErrorCode, IssueId, UserId};
use rhenium_infra::db::{bump_cache_epoch, in_transaction, PgPool};
use sqlx::PgConnection;

use super::super::dto::{
    CreateCommentRequest, CreateIssueRequest, IssueCommentDto, IssueDto, IssueEditRole,
    UpdateIssueRequest,
};
use super::super::service::{
    can_update_issue, can_view_issue, normalize_tags, validate_comment, validate_issue,
    validate_issue_fields, validate_issue_status,
};
use super::super::{cached_issue_role, IssuePolicy};
use super::read::{find_issue, load_tags, not_found};
use crate::config::{require_feature, Feature};

const CLOSED_STATUS: i16 = 4;
use crate::shared::{record_admin_operation, AdminOperationContext};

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
        return Err(crate::shared::validation_error("工单标签不存在或已停用"));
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

pub(crate) async fn create(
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
        &tags,
    )?;
    in_transaction(&pool, move |tx| {
        Box::pin(async move {
            tx_check::actor(tx, &actor).await?;
            require_feature(&mut **tx, Feature::IssueFeedback).await?;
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

pub(crate) async fn update(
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
        if role == IssueEditRole::Owner {
            require_feature(&mut **tx, Feature::IssueFeedback).await?;
        }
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

pub(crate) async fn remove(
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

pub(crate) async fn comment(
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
            match require_feature(&mut **tx, Feature::IssueFeedback).await {
                Err(AppError::Business {
                    code: ErrorCode::FeatureDisabled,
                    ..
                }) if manager => {}
                decision => decision?,
            }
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

pub(crate) async fn remove_comment(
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
