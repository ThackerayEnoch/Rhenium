use rhenium_auth::{
    authz::{contest_decision, AuthzContext, ContestPolicy},
    perm, AuthSession, PolicyGuard,
};
use rhenium_core::{AppError, AppResult, JudgeStatus, SubmissionId, UtcDateTime};
use rhenium_infra::authz_read::AuthzResource;
use rhenium_infra::cache::CacheClient;
use sqlx::{PgPool, Postgres, Transaction};

use super::{list::SubmissionRow, SubmissionCaseDto, SubmissionDetailDto, SubmissionStatusDto};
use crate::shared::{
    can_view_all, decode_status, load_contest_access, problem_hidden, resolve_detail_visibility,
    submission_not_found, DetailVisibility,
};

#[derive(sqlx::FromRow)]
struct Projection {
    #[sqlx(flatten)]
    submission: SubmissionRow,
    judge_version: i64,
    judger_node: Option<String>,
    updated_at: UtcDateTime,
    visibility: Option<i16>,
    problem_code_share: Option<bool>,
    problem_open_cases: Option<bool>,
    contest_code_share: Option<bool>,
    contest_open_cases: Option<bool>,
}

async fn load(
    pool: &PgPool,
    actor: Option<&AuthSession>,
    id: SubmissionId,
) -> AppResult<(Transaction<'static, Postgres>, Projection, DetailVisibility)> {
    let decision = AuthzContext::resource(
        actor,
        "submission:detail",
        AuthzResource::Submission(id),
        |conn, actor, routing, at| {
            Box::pin(async move {
                let author = routing.author_id.ok_or_else(submission_not_found)?;
                let is_author = actor.user_id == author;
                if can_view_all(Some(actor)) {
                    return Ok((true, true, true));
                }
                let (problem_flags, contest_flags) = if let Some(contest) = routing.contest_id {
                    let decision =
                        contest_decision(conn, actor, contest, ContestPolicy::ContentRead, at)
                            .await?;
                    (
                        (false, false),
                        Some((decision.facts.code_share, decision.facts.open_case_result)),
                    )
                } else {
                    let metadata: Option<(i16, bool, bool)> = sqlx::query_as(
                    "SELECT visibility, code_share, open_case_result FROM problem WHERE id = $1",
                ).bind(routing.problem_id).fetch_optional(conn).await.map_err(AppError::internal)?;
                    let (visibility, code_share, open_cases) = metadata.unwrap_or_default();
                    if visibility != 1
                        && !is_author
                        && !PolicyGuard::has_permission(actor, perm::PROBLEM_VIEW_ALL)
                    {
                        return Err(problem_hidden());
                    }
                    ((code_share, open_cases), None)
                };
                let visibility =
                    resolve_detail_visibility(is_author, false, problem_flags, contest_flags);
                Ok((visibility.code, visibility.cases, visibility.error))
            })
        },
    )
    .await?;
    let mut tx = pool.begin().await.map_err(AppError::internal)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(AppError::internal)?;
    let row: Projection = sqlx::query_as(
        "SELECT s.id, s.problem_id, p.display_id AS problem_display_id, COALESCE(p.title, '') AS problem_title,
                s.user_id, COALESCE(u.username, '') AS username, COALESCE(u.nickname, '') AS nickname,
                s.contest_id, s.language_id, COALESCE(l.name, s.language_id::text) AS language_name, s.status,
                s.code_bytes, s.time_ms, s.memory_kb, s.created_at, s.judge_version,
                s.judger_node, s.updated_at, p.visibility, p.code_share AS problem_code_share,
                p.open_case_result AS problem_open_cases, c.code_share AS contest_code_share,
                c.open_case_result AS contest_open_cases
           FROM submission s LEFT JOIN problem p ON p.id = s.problem_id
           LEFT JOIN user_account u ON u.id = s.user_id
           LEFT JOIN language l ON l.id = s.language_id
           LEFT JOIN contest c ON c.id = s.contest_id WHERE s.id = $1",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(AppError::internal)?
    .ok_or_else(submission_not_found)?;
    if let Some((code, cases, error)) = decision {
        return Ok((tx, row, DetailVisibility { code, cases, error }));
    }
    let is_author = actor.is_some_and(|actor| actor.user_id == row.submission.user_id);
    let view_all = can_view_all(actor);
    if !view_all {
        if let Some(contest) = row.submission.contest_id {
            load_contest_access(&mut tx, contest, actor)
                .await?
                .check_content(actor)?;
        } else if row.visibility != Some(1)
            && !is_author
            && !actor
                .is_some_and(|actor| PolicyGuard::has_permission(actor, perm::PROBLEM_VIEW_ALL))
        {
            return Err(problem_hidden());
        }
    }
    let visibility = resolve_detail_visibility(
        is_author,
        view_all,
        (
            row.problem_code_share.unwrap_or_default(),
            row.problem_open_cases.unwrap_or_default(),
        ),
        row.submission.contest_id.map(|_| {
            (
                row.contest_code_share.unwrap_or_default(),
                row.contest_open_cases.unwrap_or_default(),
            )
        }),
    );
    Ok((tx, row, visibility))
}

pub(super) async fn detail(
    pool: &PgPool,
    actor: Option<&AuthSession>,
    id: SubmissionId,
) -> AppResult<SubmissionDetailDto> {
    let (mut tx, row, visibility) = load(pool, actor, id).await?;
    let (code, error_message) = if visibility.code || visibility.error {
        sqlx::query_as("SELECT CASE WHEN $2 THEN code END, CASE WHEN $3 THEN error_message END FROM submission WHERE id = $1")
            .bind(id).bind(visibility.code).bind(visibility.error).fetch_one(&mut *tx).await.map_err(AppError::internal)?
    } else {
        (None, None)
    };
    let cases = if visibility.cases {
        let rows: Vec<(i64, i32, i16, i32, i32, Option<String>)> = sqlx::query_as(
            "SELECT case_id, seq, status, time_ms, memory_kb, checker_message FROM submission_case WHERE submission_id = $1 ORDER BY seq, case_id",
        ).bind(id).fetch_all(&mut *tx).await.map_err(AppError::internal)?;
        Some(
            rows.into_iter()
                .map(
                    |(case_id, seq, status, time_ms, memory_kb, checker_message)| {
                        Ok(SubmissionCaseDto {
                            case_id,
                            seq,
                            status: decode_status(status)?,
                            time_ms,
                            memory_kb,
                            checker_message,
                        })
                    },
                )
                .collect::<AppResult<Vec<_>>>()?,
        )
    } else {
        None
    };
    tx.commit().await.map_err(AppError::internal)?;
    Ok(SubmissionDetailDto {
        submission: row.submission.into_dto()?,
        can_view_code: visibility.code,
        can_view_cases: visibility.cases,
        can_view_error: visibility.error,
        code,
        cases,
        error_message,
    })
}

pub(super) async fn status(
    pool: &PgPool,
    cache: &CacheClient,
    actor: Option<&AuthSession>,
    id: SubmissionId,
) -> AppResult<SubmissionStatusDto> {
    let (tx, row, _) = load(pool, actor, id).await?;
    tx.commit().await.map_err(AppError::internal)?;
    let status = decode_status(row.submission.status)?;
    let cached = cache
        .get_submission_status(id)
        .await
        .unwrap_or_else(|error| {
            tracing::warn!(submit_id = %id, %error, "Failed to read cached submission status");
            None
        })
        .filter(|cached| {
            cached.submit_id == id
                && cached.submission_judge_version == row.judge_version
                && cached.status == status
        });
    let mut result = SubmissionStatusDto {
        submit_id: id,
        status,
        completed_cases: None,
        passed_cases: None,
        total_cases: None,
        time_ms: Some(row.submission.time_ms),
        memory_kb: Some(row.submission.memory_kb),
        judger_node: row.judger_node,
        queue_ahead: None,
        updated_at: row.updated_at.unix_timestamp(),
    };
    if let Some(cached) = cached {
        result.completed_cases = cached.completed_cases;
        result.passed_cases = cached.passed_cases;
        result.total_cases = cached.total_cases;
        result.time_ms = cached.time_ms.or(result.time_ms);
        result.memory_kb = cached.memory_kb.or(result.memory_kb);
        result.judger_node = cached.judger_node.or(result.judger_node);
        result.updated_at = result.updated_at.max(cached.updated_at);
    }
    if status == JudgeStatus::Pending {
        result.queue_ahead = cache.pending_queue_ahead(id).await.unwrap_or_else(|error| {
            tracing::warn!(submit_id = %id, %error, "Failed to read position in judge queue");
            None
        });
    }
    Ok(result)
}
