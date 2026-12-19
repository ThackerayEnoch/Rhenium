use rhenium_auth::authz::ContestPolicy;
use rhenium_auth::AuthSession;
use rhenium_core::{AppError, AppResult, ContestId, ErrorCode, UtcDateTime};
use sqlx::PgPool;

use super::{
    dto::{ClarificationMessageDto, ReplyClarificationRequest},
    service::{insert_message, lock_thread, not_found, require_running},
};
use crate::shared::{check_visibility, lock_access, validate_text, ContestPhase, ContestStaffRole};

pub fn reply_as_admin(
    staff: ContestStaffRole,
    owner: bool,
    enrolled: bool,
    phase: ContestPhase,
    status: i16,
) -> AppResult<bool> {
    let staff_reply = staff.can_manage();
    if !staff_reply && !(owner && enrolled) {
        return Err(not_found());
    }
    if status == 2 {
        return Err(AppError::biz(ErrorCode::BadRequest, "竞赛答疑已关闭"));
    }
    if !staff_reply {
        require_running(phase)?;
    }
    Ok(staff_reply)
}

pub(super) async fn reply(
    pool: &PgPool,
    id: ContestId,
    thread_id: i64,
    actor: &AuthSession,
    request: ReplyClarificationRequest,
) -> AppResult<ClarificationMessageDto> {
    ContestPolicy::ClarificationReply
        .cached(Some(actor), id)
        .await?;
    let mut tx = pool.begin().await.map_err(AppError::internal)?;
    let (access, initial_principal) = lock_access(&mut tx, id, actor).await?;
    check_visibility(access.is_visible, access.role(Some(&initial_principal)))?;
    let thread = lock_thread(&mut tx, id, thread_id).await?;
    let principal = rhenium_auth::authz::tx_check::actor(&mut tx, actor).await?;
    let role = access.role(Some(&principal));
    check_visibility(access.is_visible, role)?;
    if !role.can_manage() && !access.enrolled {
        return Err(not_found());
    }
    let staff_reply = reply_as_admin(
        role,
        thread.user_id == actor.user_id,
        access.enrolled,
        access.phase(UtcDateTime::now()),
        thread.status,
    )?;
    let content = validate_text(&request.content, 10_000, false)?;
    let message = insert_message(&mut tx, thread_id, actor.user_id, staff_reply, content).await?;
    sqlx::query(
        "UPDATE contest_clarification_thread
         SET status = CASE WHEN $3 THEN 1 ELSE 0 END,
             last_replied_by = $4, last_message_at = $5,
             user_unread_count = CASE WHEN $3 THEN user_unread_count + 1 ELSE 0 END,
             admin_unread_count = CASE WHEN $3 THEN 0 ELSE admin_unread_count + 1 END
         WHERE contest_id = $1 AND id = $2",
    )
    .bind(id)
    .bind(thread_id)
    .bind(staff_reply)
    .bind(actor.user_id)
    .bind(message.created_at)
    .execute(&mut *tx)
    .await
    .map_err(AppError::internal)?;
    tx.commit().await.map_err(AppError::internal)?;
    Ok(message)
}
