use rhenium_auth::authz::ContestPolicy;
use rhenium_auth::AuthSession;
use rhenium_core::{AppError, AppResult, ContestId, ErrorCode, ProblemId, UtcDateTime};
use sqlx::{types::Json, PgPool};

use super::dto::*;
use crate::shared::read_access;

#[derive(sqlx::FromRow)]
struct LineupRow {
    problem_id: ProblemId,
    display_seq: i32,
    title: String,
    time_limit_ms: i32,
    memory_limit_mb: i32,
    stack_limit_mb: i32,
    submission_count: i64,
    ac_count: i64,
    accepted: bool,
    attempted: bool,
}

pub(super) async fn lineup(
    pool: &PgPool,
    id: ContestId,
    actor: Option<&AuthSession>,
) -> AppResult<Vec<ContestProblemDto>> {
    let access = read_access(pool, id, actor, ContestPolicy::ContentRead).await?;
    let mut conn = pool.acquire().await.map_err(AppError::internal)?;
    access.content(actor, UtcDateTime::now())?;
    let rows: Vec<LineupRow> = sqlx::query_as(
        "SELECT cp.problem_id, cp.display_seq, p.title,
          COALESCE(cp.time_limit_ms, p.time_limit_ms) AS time_limit_ms,
          COALESCE(cp.memory_limit_mb, p.memory_limit_mb) AS memory_limit_mb,
          COALESCE(cp.stack_limit_mb, p.stack_limit_mb) AS stack_limit_mb,
          COUNT(s.id) AS submission_count, COUNT(s.id) FILTER (WHERE s.status = 0) AS ac_count,
          COUNT(s.id) FILTER (WHERE s.user_id = $4 AND s.status = 0) > 0 AS accepted,
          COUNT(s.id) FILTER (WHERE s.user_id = $4) > 0 AS attempted
         FROM contest_problem cp JOIN problem p ON p.id = cp.problem_id
         LEFT JOIN submission s ON s.contest_id = cp.contest_id AND s.problem_id = cp.problem_id
           AND s.created_at BETWEEN $2 AND $3
         WHERE cp.contest_id = $1
         GROUP BY cp.problem_id, cp.display_seq, cp.time_limit_ms, cp.memory_limit_mb, cp.stack_limit_mb, p.id
         ORDER BY cp.display_seq",
    ).bind(id).bind(access.start_time).bind(access.end_time).bind(actor.map(|actor| actor.user_id))
        .fetch_all(&mut *conn).await.map_err(AppError::internal)?;
    Ok(rows
        .into_iter()
        .map(|row| ContestProblemDto {
            problem_id: row.problem_id,
            display_seq: row.display_seq,
            title: row.title,
            time_limit_ms: row.time_limit_ms,
            memory_limit_mb: row.memory_limit_mb,
            stack_limit_mb: row.stack_limit_mb,
            submission_count: row.submission_count,
            ac_count: row.ac_count,
            progress: if row.accepted {
                Some(ContestProblemProgress::Accepted)
            } else if row.attempted {
                Some(ContestProblemProgress::Attempted)
            } else {
                None
            },
        })
        .collect())
}

#[derive(sqlx::FromRow)]
struct DetailRow {
    problem_id: ProblemId,
    title: String,
    description: Option<String>,
    input_desc: Option<String>,
    output_desc: Option<String>,
    examples: Json<Vec<ContestProblemExample>>,
    hint: Option<String>,
    time_limit_ms: i32,
    memory_limit_mb: i32,
    stack_limit_mb: i32,
}

pub(super) async fn detail(
    pool: &PgPool,
    id: ContestId,
    seq: i32,
    actor: Option<&AuthSession>,
) -> AppResult<ContestProblemDetailDto> {
    read_access(pool, id, actor, ContestPolicy::ContentRead)
        .await?
        .content(actor, UtcDateTime::now())?;
    let mut conn = pool.acquire().await.map_err(AppError::internal)?;
    let row: DetailRow = sqlx::query_as(
        "SELECT cp.problem_id, p.title, p.description, p.input_desc, p.output_desc, p.examples, p.hint,
          COALESCE(cp.time_limit_ms, p.time_limit_ms) AS time_limit_ms,
          COALESCE(cp.memory_limit_mb, p.memory_limit_mb) AS memory_limit_mb,
          COALESCE(cp.stack_limit_mb, p.stack_limit_mb) AS stack_limit_mb
         FROM contest_problem cp JOIN problem p ON p.id = cp.problem_id
         WHERE cp.contest_id = $1 AND cp.display_seq = $2",
    ).bind(id).bind(seq).fetch_optional(&mut *conn).await.map_err(AppError::internal)?
        .ok_or_else(|| AppError::biz(ErrorCode::ProblemNotFound, "竞赛题目不存在"))?;
    let languages = sqlx::query_as(
        "SELECT l.id, l.name, l.description, l.starter_code FROM contest_language cl
         JOIN problem_language pl ON pl.problem_id = $2 AND pl.language_id = cl.language_id
         JOIN language l ON l.id = cl.language_id AND l.is_enabled
         WHERE cl.contest_id = $1 ORDER BY l.sort_order, l.id",
    )
    .bind(id)
    .bind(row.problem_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(AppError::internal)?;
    Ok(ContestProblemDetailDto {
        problem_id: row.problem_id,
        display_seq: seq,
        title: row.title,
        description: row.description,
        input_desc: row.input_desc,
        output_desc: row.output_desc,
        examples: row.examples.0,
        hint: row.hint,
        time_limit_ms: row.time_limit_ms,
        memory_limit_mb: row.memory_limit_mb,
        stack_limit_mb: row.stack_limit_mb,
        languages,
    })
}
