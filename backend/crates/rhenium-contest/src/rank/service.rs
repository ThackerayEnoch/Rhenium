use rhenium_auth::authz::ContestPolicy;
use std::collections::HashSet;

use rhenium_auth::{role::SYSADMIN, AuthSession};
use rhenium_core::{AppError, AppResult, ContestId, ErrorCode, UserId, UtcDateTime};
use rhenium_infra::cache::{Block1CacheFamily, CacheClient};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;

use super::{
    dto::*,
    scoreboard::{compute_acm_scoreboard, RankSubmission},
};
use crate::shared::{load_access, read_access};

#[derive(Clone, Serialize, Deserialize)]
struct CachedRank {
    problems: Vec<RankProblemDto>,
    rows: Vec<RankRowDto>,
}

pub(super) async fn rank(
    pool: &PgPool,
    cache: &CacheClient,
    id: ContestId,
    actor: Option<&AuthSession>,
) -> AppResult<ContestRankDto> {
    read_access(pool, id, actor, ContestPolicy::ContentRead)
        .await?
        .content(actor, UtcDateTime::now())?;
    let tag = format!(
        "{}_{}",
        Block1CacheFamily::ContestRank.tag_prefix(),
        id.get()
    );
    let cached = cache
        .get_or_load_versioned(
            pool,
            &[("contest_rank", id.get()), ("sysadmin_members", 0)],
            &tag,
            15_000,
            (ErrorCode::ContestNotFound, "竞赛不存在"),
            |conn| Box::pin(async move { Ok(Some(load_rank(conn, id).await?)) }),
        )
        .await?;
    Ok(ContestRankDto {
        server_time: UtcDateTime::now(),
        problems: cached.problems,
        rows: cached.rows,
    })
}

async fn load_rank(conn: &mut sqlx::PgConnection, id: ContestId) -> AppResult<CachedRank> {
    let access = load_access(conn, id, None).await?;
    let problems = sqlx::query_as(
        "SELECT cp.problem_id, cp.display_seq, p.title FROM contest_problem cp
         JOIN problem p ON p.id = cp.problem_id WHERE cp.contest_id = $1 ORDER BY cp.display_seq",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(AppError::internal)?;
    let participants = sqlx::query_scalar("SELECT user_id FROM contest_user WHERE contest_id = $1")
        .bind(id)
        .fetch_all(&mut *conn)
        .await
        .map_err(AppError::internal)?;
    let submissions: Vec<RankSubmission> = sqlx::query_as(
        "SELECT s.id, s.user_id, s.problem_id, s.status, s.created_at FROM submission s
         JOIN contest_problem cp ON cp.contest_id = s.contest_id AND cp.problem_id = s.problem_id
         WHERE s.contest_id = $1 AND s.created_at BETWEEN $2 AND $3",
    )
    .bind(id)
    .bind(access.start_time)
    .bind(access.end_time)
    .fetch_all(&mut *conn)
    .await
    .map_err(AppError::internal)?;
    let mut excluded = HashSet::new();
    if access.hide_admin_in_rank {
        let users: Vec<UserId> = sqlx::query_scalar(
            "SELECT user_id FROM contest_collaborator WHERE contest_id = $1
             UNION SELECT ur.user_id FROM user_role ur JOIN role r ON r.id = ur.role_id WHERE r.code = $2",
        ).bind(id).bind(SYSADMIN).fetch_all(&mut *conn).await.map_err(AppError::internal)?;
        excluded.extend(users);
        excluded.insert(access.creator_id);
    }
    let rows = compute_acm_scoreboard(
        access.start_time,
        access.end_time,
        &problems,
        &participants,
        &submissions,
        &excluded,
    );
    Ok(CachedRank { problems, rows })
}

pub(super) async fn statistics(
    pool: &PgPool,
    id: ContestId,
    actor: &AuthSession,
) -> AppResult<ContestStatisticsDto> {
    let access = read_access(pool, id, Some(actor), ContestPolicy::StaffView).await?;
    let mut conn = pool.acquire().await.map_err(AppError::internal)?;
    let role = access.role(Some(actor));
    role.require_view()?;
    let problems = sqlx::query_as(
        "SELECT cp.problem_id, cp.display_seq, p.title,
           COUNT(s.id) AS submission_count, COUNT(s.id) FILTER (WHERE s.status = 0) AS ac_count,
           COUNT(s.id) FILTER (WHERE s.status = -1) AS wa_count, COUNT(s.id) FILTER (WHERE s.status = 1) AS tle_count,
           COUNT(s.id) FILTER (WHERE s.status = 2) AS mle_count, COUNT(s.id) FILTER (WHERE s.status = 3) AS re_count,
           COUNT(s.id) FILTER (WHERE s.status = -2) AS ce_count,
           COUNT(s.id) FILTER (WHERE s.status NOT IN (0,-1,1,2,3,-2)) AS other_count,
           COUNT(DISTINCT s.user_id) AS distinct_submitters
         FROM contest_problem cp JOIN problem p ON p.id = cp.problem_id
         LEFT JOIN submission s ON s.contest_id = cp.contest_id AND s.problem_id = cp.problem_id
           AND s.created_at BETWEEN $2 AND $3 WHERE cp.contest_id = $1
         GROUP BY cp.problem_id, cp.display_seq, p.id ORDER BY cp.display_seq",
    ).bind(id).bind(access.start_time).bind(access.end_time).fetch_all(&mut *conn).await.map_err(AppError::internal)?;
    let totals = sqlx::query_as(
        "SELECT (SELECT COUNT(*) FROM contest_user WHERE contest_id = $1) AS registered_count,
           COUNT(DISTINCT s.user_id) AS active_submitter_count,
           COUNT(*) AS total_submissions, COUNT(*) FILTER (WHERE s.status = 0) AS total_ac
         FROM submission s JOIN contest_problem cp
           ON cp.contest_id = s.contest_id AND cp.problem_id = s.problem_id
         WHERE s.contest_id = $1 AND s.created_at BETWEEN $2 AND $3",
    )
    .bind(id)
    .bind(access.start_time)
    .bind(access.end_time)
    .fetch_one(&mut *conn)
    .await
    .map_err(AppError::internal)?;
    Ok(ContestStatisticsDto { totals, problems })
}
