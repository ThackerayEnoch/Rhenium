use rhenium_auth::authz::ContestPolicy;
use rhenium_auth::AuthSession;
use rhenium_core::{AppError, AppResult, ContestId, ErrorCode, ProblemId, UserId, UtcDateTime};
use sqlx::{PgConnection, PgPool};

use super::dto::*;
use crate::shared::{
    check_visibility, lock_access, read_access, record_admin_operation, require_enrolled,
    validate_text, validation_error, Audit, ContestPhase, ContestStaffRole,
};

pub(super) async fn list(
    pool: &PgPool,
    id: ContestId,
    actor: &AuthSession,
    query: ClarificationsQuery,
) -> AppResult<Vec<ClarificationThreadDto>> {
    let access = read_access(pool, id, Some(actor), ContestPolicy::ClarificationList).await?;
    let mut conn = pool.acquire().await.map_err(AppError::internal)?;
    let role = access.role(Some(actor));
    access.content(Some(actor), UtcDateTime::now())?;
    if role == ContestStaffRole::None {
        require_enrolled(true, access.enrolled)?;
    }
    if let Some(status) = query.status {
        validate_status(status)?;
    }
    sqlx::query_as(
        "SELECT t.id, t.contest_id, t.user_id, t.problem_id, t.title, t.status, t.admin_unread_count,
            t.user_unread_count, t.last_replied_by, t.last_message_at, t.created_at, t.updated_at
         FROM contest_clarification_thread t
         WHERE t.contest_id = $1 AND ($2 OR t.user_id = $3)
           AND ($4::smallint IS NULL OR t.status = $4)
           AND ($5::int IS NULL OR EXISTS(SELECT 1 FROM contest_problem cp
                 WHERE cp.contest_id=t.contest_id AND cp.problem_id=t.problem_id AND cp.display_seq=$5))
         ORDER BY t.last_message_at DESC, t.id DESC",
    ).bind(id).bind(role != ContestStaffRole::None).bind(actor.user_id)
        .bind(query.status).bind(query.problem_seq).fetch_all(&mut *conn).await.map_err(AppError::internal)
}

pub(super) async fn create(
    pool: &PgPool,
    id: ContestId,
    actor: &AuthSession,
    request: CreateClarificationRequest,
) -> AppResult<ClarificationDetailDto> {
    ContestPolicy::ClarificationCreate
        .cached(Some(actor), id)
        .await?;
    let mut tx = pool.begin().await.map_err(AppError::internal)?;
    let (access, principal) = lock_access(&mut tx, id, actor).await?;
    check_visibility(access.is_visible, access.role(Some(&principal)))?;
    require_enrolled(true, access.enrolled)?;
    require_running(access.phase(UtcDateTime::now()))?;
    let title = validate_text(&request.title, 128, true)?;
    let content = validate_text(&request.content, 10_000, false)?;
    let problem: Option<ProblemId> = if let Some(seq) = request.problem_seq {
        Some(
            sqlx::query_scalar(
                "SELECT problem_id FROM contest_problem WHERE contest_id=$1 AND display_seq=$2",
            )
            .bind(id)
            .bind(seq)
            .fetch_optional(&mut *tx)
            .await
            .map_err(AppError::internal)?
            .ok_or_else(|| validation_error("竞赛题目序号无效"))?,
        )
    } else {
        None
    };
    let thread: ClarificationThreadDto = sqlx::query_as(
        "INSERT INTO contest_clarification_thread
          (contest_id, user_id, problem_id, title, status, admin_unread_count, user_unread_count, last_replied_by)
         VALUES ($1,$2,$3,$4,0,1,0,$2)
         RETURNING id, contest_id, user_id, problem_id, title, status, admin_unread_count,
                   user_unread_count, last_replied_by, last_message_at, created_at, updated_at",
    ).bind(id).bind(actor.user_id).bind(problem).bind(title).fetch_one(&mut *tx).await.map_err(AppError::internal)?;
    let initial = insert_message(&mut tx, thread.id, actor.user_id, false, content).await?;
    tx.commit().await.map_err(AppError::internal)?;
    Ok(ClarificationDetailDto {
        thread,
        messages: vec![initial],
    })
}

pub(super) async fn detail(
    pool: &PgPool,
    id: ContestId,
    thread_id: i64,
    actor: &AuthSession,
) -> AppResult<ClarificationDetailDto> {
    let mut tx = pool.begin().await.map_err(AppError::internal)?;
    let (access, principal) = lock_access(&mut tx, id, actor).await?;
    let role = access.role(Some(&principal));
    check_visibility(access.is_visible, role)?;
    if role == ContestStaffRole::None {
        if !access.enrolled {
            return Err(not_found());
        }
        if access.phase(UtcDateTime::now()) == ContestPhase::Upcoming {
            return Err(AppError::biz(ErrorCode::ContestNotStarted, "竞赛尚未开始"));
        }
    }
    let mut thread = lock_thread(&mut tx, id, thread_id).await?;
    let owner = thread.user_id == actor.user_id;
    if !owner && role == ContestStaffRole::None {
        return Err(not_found());
    }
    let clear_user = owner && thread.user_unread_count != 0;
    let clear_admin = role.can_manage() && thread.admin_unread_count != 0;
    if clear_user || clear_admin {
        thread = sqlx::query_as(
            "UPDATE contest_clarification_thread
             SET user_unread_count = CASE WHEN $3 THEN 0 ELSE user_unread_count END,
                 admin_unread_count = CASE WHEN $4 THEN 0 ELSE admin_unread_count END
             WHERE contest_id=$1 AND id=$2
             RETURNING id, contest_id, user_id, problem_id, title, status, admin_unread_count,
                       user_unread_count, last_replied_by, last_message_at, created_at, updated_at",
        )
        .bind(id)
        .bind(thread_id)
        .bind(clear_user)
        .bind(clear_admin)
        .fetch_one(&mut *tx)
        .await
        .map_err(AppError::internal)?;
    }
    let messages = sqlx::query_as(
        "SELECT id, thread_id, sender_id, is_from_admin, content, created_at
         FROM contest_clarification_message WHERE thread_id=$1 ORDER BY created_at, id",
    )
    .bind(thread_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(AppError::internal)?;
    tx.commit().await.map_err(AppError::internal)?;
    Ok(ClarificationDetailDto { thread, messages })
}

pub(super) async fn set_status(
    pool: &PgPool,
    id: ContestId,
    thread_id: i64,
    audit: Audit<'_>,
    request: SetClarificationStatusRequest,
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
    lock_thread(&mut tx, id, thread_id).await?;
    validate_status(request.status)?;
    sqlx::query("UPDATE contest_clarification_thread SET status=$3 WHERE contest_id=$1 AND id=$2")
        .bind(id)
        .bind(thread_id)
        .bind(request.status)
        .execute(&mut *tx)
        .await
        .map_err(AppError::internal)?;
    record_admin_operation(
        &mut tx,
        audit,
        "UPDATE",
        "CONTEST_CLARIFICATION",
        Some(thread_id),
        "更新竞赛答疑状态",
        Some(serde_json::json!({"status": request.status})),
    )
    .await?;
    tx.commit().await.map_err(AppError::internal)
}

fn validate_status(status: i16) -> AppResult<()> {
    if !(0..=2).contains(&status) {
        return Err(validation_error("竞赛答疑状态无效"));
    }
    Ok(())
}

pub(super) async fn lock_thread(
    conn: &mut PgConnection,
    id: ContestId,
    thread_id: i64,
) -> AppResult<ClarificationThreadDto> {
    sqlx::query_as(
        "SELECT id, contest_id, user_id, problem_id, title, status, admin_unread_count,
                user_unread_count, last_replied_by, last_message_at, created_at, updated_at
         FROM contest_clarification_thread WHERE contest_id=$1 AND id=$2 FOR UPDATE",
    )
    .bind(id)
    .bind(thread_id)
    .fetch_optional(conn)
    .await
    .map_err(AppError::internal)?
    .ok_or_else(not_found)
}

pub(super) async fn insert_message(
    conn: &mut PgConnection,
    thread_id: i64,
    sender: UserId,
    admin: bool,
    content: &str,
) -> AppResult<ClarificationMessageDto> {
    sqlx::query_as(
        "INSERT INTO contest_clarification_message (thread_id, sender_id, is_from_admin, content)
         VALUES ($1,$2,$3,$4) RETURNING id, thread_id, sender_id, is_from_admin, content, created_at",
    ).bind(thread_id).bind(sender).bind(admin).bind(content).fetch_one(conn).await.map_err(AppError::internal)
}

pub(super) fn require_running(phase: ContestPhase) -> AppResult<()> {
    match phase {
        ContestPhase::Upcoming => Err(AppError::biz(ErrorCode::ContestNotStarted, "竞赛尚未开始")),
        ContestPhase::Running => Ok(()),
        ContestPhase::Ended => Err(AppError::biz(ErrorCode::ContestEnded, "竞赛已结束")),
    }
}

pub(super) fn not_found() -> AppError {
    AppError::biz(ErrorCode::ClarificationNotFound, "竞赛答疑不存在")
}
