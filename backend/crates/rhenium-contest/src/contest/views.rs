use rhenium_auth::authz::ContestPolicy;
use rhenium_auth::AuthSession;
use rhenium_core::{AppError, AppResult, ContestId, ErrorCode, UserId, UtcDateTime};
use rhenium_infra::cache::{CacheClient, SharedCacheFamily};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};

use super::dto::*;
use crate::shared::{
    check_visibility, contest_not_found, read_access, require_enrolled, ContestAccessMode,
    ContestPhase, ContestStaffRole,
};

#[derive(Serialize, Deserialize, sqlx::FromRow)]
struct ContestInfoRow {
    title: String,
    description: Option<String>,
    has_password: bool,
    creator_id: UserId,
    creator_username: String,
    creator_nickname: String,
    access_mode: String,
    is_visible: bool,
    start_time: UtcDateTime,
    end_time: UtcDateTime,
    updated_at: UtcDateTime,
    problem_count: i64,
    hide_admin_in_rank: bool,
    open_case_result: bool,
    code_share: bool,
}

#[derive(Serialize, Deserialize, sqlx::FromRow)]
pub(crate) struct StaticContestLanguage {
    id: i64,
    name: String,
    description: Option<String>,
    starter_code: Option<String>,
}

impl From<StaticContestLanguage> for ContestLanguageDto {
    fn from(language: StaticContestLanguage) -> Self {
        Self {
            id: language.id,
            name: language.name,
            description: language.description,
            starter_code: language.starter_code,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct ContestInfoStatic {
    row: ContestInfoRow,
    languages: Vec<StaticContestLanguage>,
}

async fn info_row(conn: &mut PgConnection, id: ContestId) -> AppResult<Option<ContestInfoRow>> {
    sqlx::query_as(
        "SELECT c.title, c.description, c.password_hash IS NOT NULL AS has_password, c.hide_admin_in_rank,
          c.open_case_result, c.code_share, c.creator_id, c.access_mode, c.is_visible, c.start_time, c.end_time, c.updated_at,
          COALESCE(u.username, '') AS creator_username,
          COALESCE(u.nickname, '') AS creator_nickname,
          (SELECT COUNT(*) FROM contest_problem cp WHERE cp.contest_id = c.id) AS problem_count
         FROM contest c LEFT JOIN user_account u ON u.id = c.creator_id WHERE c.id = $1",
    )
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(AppError::internal)
}

async fn static_info(
    pool: &PgPool,
    cache: &CacheClient,
    id: ContestId,
) -> AppResult<ContestInfoStatic> {
    let prefix = SharedCacheFamily::ContestInfoStatic.tag_prefix();
    cache
        .get_or_load_versioned(
            pool,
            &[
                ("contest_create", 0),
                ("contest_meta", id.get()),
                ("languages_global", 0),
            ],
            &format!("{prefix}:{id}:"),
            900_000,
            (ErrorCode::ContestNotFound, "竞赛不存在"),
            move |conn| {
                Box::pin(async move {
                    let Some(row) = info_row(conn, id).await? else {
                        return Ok(None);
                    };
                    ContestAccessMode::from_db(&row.access_mode)?;
                    let languages = sqlx::query_as(
                "SELECT l.id, l.name, l.description, l.starter_code FROM contest_language cl
                 JOIN language l ON l.id = cl.language_id AND l.is_enabled
                 WHERE cl.contest_id = $1 ORDER BY l.sort_order, l.id",
            )
            .bind(id)
            .fetch_all(conn)
            .await
            .map_err(AppError::internal)?;
                    Ok(Some(ContestInfoStatic { row, languages }))
                })
            },
        )
        .await
}

async fn activity_counts(
    conn: &mut PgConnection,
    id: ContestId,
    actor_id: Option<UserId>,
    start_time: UtcDateTime,
    end_time: UtcDateTime,
) -> AppResult<(i64, i64)> {
    sqlx::query_as(
        "SELECT (SELECT COUNT(*) FROM contest_user cu WHERE cu.contest_id = $1),
                (SELECT COUNT(DISTINCT cp.problem_id) FROM contest_problem cp
                   JOIN submission s ON s.contest_id = cp.contest_id AND s.problem_id = cp.problem_id
                  WHERE cp.contest_id = $1 AND s.user_id = $2 AND s.status = 0
                    AND s.created_at BETWEEN $3 AND $4)",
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
    cache: &CacheClient,
    id: ContestId,
    actor: Option<&AuthSession>,
) -> AppResult<ContestOverviewDto> {
    let access = match read_access(pool, id, actor, ContestPolicy::Overview).await {
        Ok(access) => access,
        Err(
            error @ AppError::Business {
                code: ErrorCode::ContestNotFound,
                ..
            },
        ) => {
            // Only the loader's independent existence check can publish a shared negative.
            let _ = static_info(pool, cache, id).await;
            return Err(error);
        }
        Err(error) => return Err(error),
    };
    let role = access.role(actor);
    check_visibility(access.is_visible, role)?;
    let authorized_mode = ContestAccessMode::from_db(&access.access_mode)?;
    if authorized_mode == ContestAccessMode::Private && role == ContestStaffRole::None {
        require_enrolled(actor.is_some(), access.enrolled)?;
    }
    let ContestInfoStatic { row, languages } = static_info(pool, cache, id).await?;
    let mode = ContestAccessMode::from_db(&row.access_mode)?;
    check_visibility(row.is_visible, role)?;
    if mode == ContestAccessMode::Private && role == ContestStaffRole::None {
        require_enrolled(actor.is_some(), access.enrolled)?;
    }
    let mut conn = pool.acquire().await.map_err(AppError::internal)?;
    let (participant_count, solved_count) = activity_counts(
        &mut conn,
        id,
        actor.map(|actor| actor.user_id),
        row.start_time,
        row.end_time,
    )
    .await?;
    let now = UtcDateTime::now();
    let phase = ContestPhase::at(now, row.start_time, row.end_time);
    let redact = (mode == ContestAccessMode::Protected
        || authorized_mode == ContestAccessMode::Protected)
        && !access.enrolled
        && role == ContestStaffRole::None;
    let can_join = row.is_visible
        && !access.enrolled
        && mode != ContestAccessMode::Private
        && phase != ContestPhase::Ended;
    Ok(ContestOverviewDto {
        contest: ContestListItemDto {
            id,
            creator_id: row.creator_id,
            creator_username: row.creator_username,
            creator_nickname: row.creator_nickname,
            title: row.title,
            access_mode: mode,
            is_visible: row.is_visible,
            start_time: row.start_time,
            end_time: row.end_time,
            updated_at: row.updated_at,
            phase,
            has_password: row.has_password,
            is_registered: access.enrolled,
            participant_count,
            problem_count: row.problem_count,
            solved_count,
            can_manage: role.can_manage(),
            can_edit_core: role.can_edit_core(),
            server_time: now,
        },
        description: if redact { None } else { row.description },
        languages: if redact {
            Vec::new()
        } else {
            languages.into_iter().map(Into::into).collect()
        },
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
    let row = info_row(&mut conn, id)
        .await?
        .ok_or_else(contest_not_found)?;
    let (participant_count, solved_count) = activity_counts(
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
        "SELECT u.id AS user_id, u.username, u.nickname, u.student_no, u.is_disabled,
                (u.expire_at IS NOT NULL AND u.expire_at <= NOW()) AS is_expired
         FROM contest_collaborator cc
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
            updated_at: row.updated_at,
            phase: access.phase(now),
            has_password: row.has_password,
            is_registered: access.enrolled,
            participant_count,
            problem_count: row.problem_count,
            solved_count,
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
