use rhenium_auth::authz::ContestPolicy;
use rhenium_auth::AuthSession;
use rhenium_core::{AppError, AppResult, ContestId, ErrorCode, ProblemId, UtcDateTime};
use rhenium_infra::cache::{CacheClient, SharedCacheFamily};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};

use super::dto::*;
use crate::{contest::StaticContestLanguage, shared::read_access};

#[derive(Serialize, Deserialize, sqlx::FromRow)]
struct LineupStatic {
    problem_id: ProblemId,
    display_seq: i32,
    title: String,
    time_limit_ms: i32,
    memory_limit_mb: i32,
    stack_limit_mb: i32,
    #[sqlx(rename = "language_ids")]
    #[serde(rename = "language_ids")]
    _language_ids: Vec<i64>,
}

#[derive(Default)]
struct LineupProgress {
    submission_count: i64,
    ac_count: i64,
    accepted: bool,
    attempted: bool,
}

fn epochs(id: ContestId) -> [(&'static str, i64); 3] {
    [
        ("contest_meta", id.get()),
        ("contest_problem_proj", id.get()),
        ("languages_global", 0),
    ]
}

pub(super) async fn lineup(
    pool: &PgPool,
    cache: &CacheClient,
    id: ContestId,
    actor: Option<&AuthSession>,
) -> AppResult<Vec<ContestProblemDto>> {
    let access = read_access(pool, id, actor, ContestPolicy::ContentRead).await?;
    access.content(actor, UtcDateTime::now())?;
    let prefix = SharedCacheFamily::ContestProblemListStatic.tag_prefix();
    let rows: Vec<LineupStatic> = cache
        .get_or_load_versioned(
            pool,
            &epochs(id),
            &format!("{prefix}:{id}:"),
            900_000,
            (ErrorCode::ContestNotFound, "竞赛不存在"),
            move |conn| {
                Box::pin(async move {
                    let rows = sqlx::query_as(
                        "SELECT cp.problem_id, cp.display_seq, p.title,
                    COALESCE(cp.time_limit_ms, p.time_limit_ms) AS time_limit_ms,
                    COALESCE(cp.memory_limit_mb, p.memory_limit_mb) AS memory_limit_mb,
                    COALESCE(cp.stack_limit_mb, p.stack_limit_mb) AS stack_limit_mb,
                    ARRAY(SELECT l.id FROM contest_language cl
                          JOIN problem_language pl ON pl.problem_id=p.id AND pl.language_id=cl.language_id
                          JOIN language l ON l.id=cl.language_id AND l.is_enabled
                          WHERE cl.contest_id=cp.contest_id ORDER BY l.sort_order, l.id) AS language_ids
                 FROM contest_problem cp JOIN problem p ON p.id = cp.problem_id
                 WHERE cp.contest_id = $1 ORDER BY cp.display_seq",
                    )
                    .bind(id)
                    .fetch_all(conn)
                    .await
                    .map_err(AppError::internal)?;
                    Ok(Some(rows))
                })
            },
        )
        .await?;
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<_> = rows.iter().map(|row| row.problem_id).collect();
    let progress: Vec<(ProblemId, i64, i64, bool, bool)> = sqlx::query_as(
        "SELECT problem_id, COUNT(*) AS submission_count,
          COUNT(*) FILTER (WHERE status = 0) AS ac_count,
          COUNT(*) FILTER (WHERE user_id = $4 AND status = 0) > 0 AS accepted,
          COUNT(*) FILTER (WHERE user_id = $4) > 0 AS attempted
         FROM submission
         WHERE contest_id = $1 AND created_at BETWEEN $2 AND $3 AND problem_id = ANY($5)
         GROUP BY problem_id",
    )
    .bind(id)
    .bind(access.start_time)
    .bind(access.end_time)
    .bind(actor.map(|actor| actor.user_id))
    .bind(&ids)
    .fetch_all(pool)
    .await
    .map_err(AppError::internal)?;
    let mut progress: std::collections::HashMap<_, _> = progress
        .into_iter()
        .map(|(id, submission_count, ac_count, accepted, attempted)| {
            (
                id,
                LineupProgress {
                    submission_count,
                    ac_count,
                    accepted,
                    attempted,
                },
            )
        })
        .collect();
    Ok(rows
        .into_iter()
        .map(|row| {
            let stats = progress.remove(&row.problem_id).unwrap_or_default();
            ContestProblemDto {
                problem_id: row.problem_id,
                display_seq: row.display_seq,
                title: row.title,
                time_limit_ms: row.time_limit_ms,
                memory_limit_mb: row.memory_limit_mb,
                stack_limit_mb: row.stack_limit_mb,
                submission_count: stats.submission_count,
                ac_count: stats.ac_count,
                progress: if stats.accepted {
                    Some(ContestProblemProgress::Accepted)
                } else if stats.attempted {
                    Some(ContestProblemProgress::Attempted)
                } else {
                    None
                },
            }
        })
        .collect())
}

#[derive(Serialize, Deserialize, sqlx::FromRow)]
struct DetailRow {
    problem_id: ProblemId,
    title: String,
    description: Option<String>,
    input_desc: Option<String>,
    output_desc: Option<String>,
    #[sqlx(json)]
    examples: Vec<ContestProblemExample>,
    hint: Option<String>,
    time_limit_ms: i32,
    memory_limit_mb: i32,
    stack_limit_mb: i32,
}

pub(super) async fn detail(
    pool: &PgPool,
    cache: &CacheClient,
    id: ContestId,
    seq: i32,
    actor: Option<&AuthSession>,
) -> AppResult<ContestProblemDetailDto> {
    read_access(pool, id, actor, ContestPolicy::ContentRead)
        .await?
        .content(actor, UtcDateTime::now())?;
    let prefix = SharedCacheFamily::ContestProblemDetailStatic.tag_prefix();
    let (row, languages) = cache
        .get_or_load_versioned(
            pool,
            &epochs(id),
            &format!("{prefix}:{id}:{seq}:"),
            900_000,
            (ErrorCode::ProblemNotFound, "竞赛题目不存在"),
            move |conn| Box::pin(load_detail(conn, id, seq)),
        )
        .await?;
    Ok(ContestProblemDetailDto {
        problem_id: row.problem_id,
        display_seq: seq,
        title: row.title,
        description: row.description,
        input_desc: row.input_desc,
        output_desc: row.output_desc,
        examples: row.examples,
        hint: row.hint,
        time_limit_ms: row.time_limit_ms,
        memory_limit_mb: row.memory_limit_mb,
        stack_limit_mb: row.stack_limit_mb,
        languages: languages.into_iter().map(Into::into).collect(),
    })
}

async fn load_detail(
    conn: &mut PgConnection,
    id: ContestId,
    seq: i32,
) -> AppResult<Option<(DetailRow, Vec<StaticContestLanguage>)>> {
    let row: Option<DetailRow> = sqlx::query_as(
        "SELECT cp.problem_id, p.title, p.description, p.input_desc, p.output_desc, p.examples, p.hint,
          COALESCE(cp.time_limit_ms, p.time_limit_ms) AS time_limit_ms,
          COALESCE(cp.memory_limit_mb, p.memory_limit_mb) AS memory_limit_mb,
          COALESCE(cp.stack_limit_mb, p.stack_limit_mb) AS stack_limit_mb
         FROM contest_problem cp JOIN problem p ON p.id = cp.problem_id
         WHERE cp.contest_id = $1 AND cp.display_seq = $2",
    ).bind(id).bind(seq).fetch_optional(&mut *conn).await.map_err(AppError::internal)?;
    let Some(row) = row else {
        let linked: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM contest_problem WHERE contest_id=$1 AND display_seq=$2)",
        )
        .bind(id)
        .bind(seq)
        .fetch_one(conn)
        .await
        .map_err(AppError::internal)?;
        return if linked {
            Err(AppError::biz(ErrorCode::ProblemNotFound, "竞赛题目不存在"))
        } else {
            Ok(None)
        };
    };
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
    Ok(Some((row, languages)))
}
