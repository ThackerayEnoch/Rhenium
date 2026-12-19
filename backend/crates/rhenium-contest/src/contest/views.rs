use rhenium_auth::authz::ContestPolicy;
use rhenium_auth::AuthSession;
use rhenium_core::{AppError, AppResult, ContestId, UserId, UtcDateTime};
use sqlx::{PgConnection, PgPool};

use super::dto::*;
use crate::shared::{
    check_visibility, read_access, require_enrolled, ContestAccessMode, ContestPhase,
    ContestStaffRole,
};

#[derive(sqlx::FromRow)]
struct OverviewRow {
    title: String,
    description: Option<String>,
    has_password: bool,
    participant_count: i64,
    creator_username: String,
    creator_nickname: String,
    problem_count: i64,
    solved_count: i64,
    hide_admin_in_rank: bool,
    open_case_result: bool,
    code_share: bool,
}

async fn overview_row(
    conn: &mut PgConnection,
    id: ContestId,
    actor_id: Option<UserId>,
    start_time: UtcDateTime,
    end_time: UtcDateTime,
) -> AppResult<OverviewRow> {
    sqlx::query_as(
        "SELECT c.title, c.description, c.password_hash IS NOT NULL AS has_password, c.hide_admin_in_rank,
          open_case_result, code_share,
          COALESCE(u.username, '') AS creator_username,
          COALESCE(u.nickname, '') AS creator_nickname,
          (SELECT COUNT(*) FROM contest_problem cp WHERE cp.contest_id = c.id) AS problem_count,
          (SELECT COUNT(DISTINCT cp.problem_id) FROM contest_problem cp
             JOIN submission s ON s.contest_id = cp.contest_id AND s.problem_id = cp.problem_id
            WHERE cp.contest_id = c.id AND s.user_id = $2 AND s.status = 0
              AND s.created_at BETWEEN $3 AND $4) AS solved_count,
          (SELECT COUNT(*) FROM contest_user cu WHERE cu.contest_id = c.id) AS participant_count
         FROM contest c LEFT JOIN user_account u ON u.id = c.creator_id WHERE c.id = $1",
    )
    .bind(id)
    .bind(actor_id)
    .bind(start_time)
    .bind(end_time)
    .fetch_one(conn)
    .await
    .map_err(AppError::internal)
}

pub(super) async fn overview(
    pool: &PgPool,
    id: ContestId,
    actor: Option<&AuthSession>,
) -> AppResult<ContestOverviewDto> {
    let access = read_access(pool, id, actor, ContestPolicy::Overview).await?;
    let mut conn = pool.acquire().await.map_err(AppError::internal)?;
    let role = access.role(actor);
    check_visibility(access.is_visible, role)?;
    let mode = ContestAccessMode::from_db(&access.access_mode)?;
    if mode == ContestAccessMode::Private && role == ContestStaffRole::None {
        require_enrolled(actor.is_some(), access.enrolled)?;
    }
    let now = UtcDateTime::now();
    let row = overview_row(
        &mut conn,
        id,
        actor.map(|actor| actor.user_id),
        access.start_time,
        access.end_time,
    )
    .await?;
    let redact =
        mode == ContestAccessMode::Protected && !access.enrolled && role == ContestStaffRole::None;
    let languages = if redact {
        Vec::new()
    } else {
        sqlx::query_as(
            "SELECT l.id, l.name, l.description, l.starter_code FROM contest_language cl
             JOIN language l ON l.id = cl.language_id AND l.is_enabled
             WHERE cl.contest_id = $1 ORDER BY l.sort_order, l.id",
        )
        .bind(id)
        .fetch_all(&mut *conn)
        .await
        .map_err(AppError::internal)?
    };
    let can_join = access.is_visible
        && !access.enrolled
        && mode != ContestAccessMode::Private
        && access.phase(now) != ContestPhase::Ended;
    Ok(ContestOverviewDto {
        contest: ContestListItemDto {
            id,
            creator_id: access.creator_id,
            creator_username: row.creator_username,
            creator_nickname: row.creator_nickname,
            title: row.title,
            access_mode: mode,
            is_visible: access.is_visible,
            start_time: access.start_time,
            end_time: access.end_time,
            phase: access.phase(now),
            has_password: row.has_password,
            is_registered: access.enrolled,
            participant_count: row.participant_count,
            problem_count: row.problem_count,
            solved_count: row.solved_count,
            can_manage: role.can_manage(),
            can_edit_core: role.can_edit_core(),
            server_time: now,
        },
        description: if redact { None } else { row.description },
        languages,
        can_join,
        open_case_result: row.open_case_result,
        code_share: row.code_share,
    })
}

pub(super) async fn admin_detail(
    pool: &PgPool,
    id: ContestId,
    actor: &AuthSession,
) -> AppResult<AdminContestDetailDto> {
    let access = read_access(pool, id, Some(actor), ContestPolicy::StaffView).await?;
    let mut conn = pool.acquire().await.map_err(AppError::internal)?;
    let role = access.role(Some(actor));
    role.require_view()?;
    let now = UtcDateTime::now();
    let row = overview_row(
        &mut conn,
        id,
        Some(actor.user_id),
        access.start_time,
        access.end_time,
    )
    .await?;
    let problems = sqlx::query_as(
        "SELECT problem_id, display_seq, time_limit_ms, memory_limit_mb, stack_limit_mb
         FROM contest_problem WHERE contest_id = $1 ORDER BY display_seq",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(AppError::internal)?;
    let language_ids = sqlx::query_scalar(
        "SELECT language_id FROM contest_language WHERE contest_id = $1 ORDER BY language_id",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(AppError::internal)?;
    let collaborators = sqlx::query_as(
        "SELECT u.id AS user_id, u.username, u.nickname, u.student_no FROM contest_collaborator cc
         JOIN user_account u ON u.id = cc.user_id WHERE cc.contest_id = $1 ORDER BY u.id",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(AppError::internal)?;
    Ok(AdminContestDetailDto {
        contest: ContestListItemDto {
            id,
            creator_id: access.creator_id,
            creator_username: row.creator_username,
            creator_nickname: row.creator_nickname,
            title: row.title,
            access_mode: ContestAccessMode::from_db(&access.access_mode)?,
            is_visible: access.is_visible,
            start_time: access.start_time,
            end_time: access.end_time,
            phase: access.phase(now),
            has_password: row.has_password,
            is_registered: access.enrolled,
            participant_count: row.participant_count,
            problem_count: row.problem_count,
            solved_count: row.solved_count,
            can_manage: role.can_manage(),
            can_edit_core: role.can_edit_core(),
            server_time: now,
        },
        description: row.description,
        problems,
        language_ids,
        collaborators,
        hide_admin_in_rank: row.hide_admin_in_rank,
        open_case_result: row.open_case_result,
        code_share: row.code_share,
    })
}
