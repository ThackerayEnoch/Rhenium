use std::collections::HashSet;

use rhenium_core::{
    AppError, AppResult, InternalJudgeResult, JudgeResultState, JudgeStatus, ProblemId, UserId,
    UtcDateTime,
};
use rhenium_infra::{
    cache::{CacheClient, JudgeStatusCache},
    error_log::{ErrorService, SystemErrorLogger, SystemErrorRecord},
};
use sqlx::{PgPool, Postgres, Transaction};

use super::{stats, transition, Transition};
use crate::shared::{decode_status, invalidate_statistics, lock_statistics_inputs};

#[derive(sqlx::FromRow)]
pub(super) struct SubmissionFact {
    pub user_id: UserId,
    pub problem_id: ProblemId,
    pub created_at: UtcDateTime,
}

pub(super) async fn process(
    pool: &PgPool,
    cache: &CacheClient,
    errors: &SystemErrorLogger,
    body: &[u8],
) -> AppResult<bool> {
    let result: InternalJudgeResult = match serde_json::from_slice(body) {
        Ok(result) => result,
        Err(error) => {
            errors.record(
                SystemErrorRecord::new(ErrorService::Api, "Malformed judge result")
                    .with_detail(error.to_string()),
            );
            return Ok(false);
        }
    };
    let mut cached = JudgeStatusCache {
        submit_id: result.submit_id,
        submission_judge_version: result.submission_judge_version,
        status: result.status,
        completed_cases: result.completed_cases.or_else(|| {
            (result.state == JudgeResultState::Finished && !result.cases.is_empty())
                .then_some(result.cases.len() as i32)
        }),
        passed_cases: result.passed_cases,
        total_cases: result.total_cases,
        time_ms: result.time_ms,
        memory_kb: result.memory_kb,
        judger_node: result.judger_node.clone(),
        updated_at: result.updated_at,
    };
    let current: Option<(i64, i16)> =
        sqlx::query_as("SELECT judge_version, status FROM submission WHERE id = $1")
            .bind(result.submit_id)
            .fetch_optional(pool)
            .await
            .map_err(AppError::internal)?;
    let Some((version, status)) = current else {
        log_rejection(
            errors,
            &result,
            "Judge result references an unknown submission",
        );
        return Ok(false);
    };
    let status = decode_status(status)?;
    if version != result.submission_judge_version || !status.is_intermediate() {
        return Ok(true);
    }
    if !valid(&result) || cached.validate().is_err() {
        log_rejection(errors, &result, "Invalid judge result metadata");
        return Ok(false);
    }
    match transition(status, version, &result) {
        Transition::Ignore => {}
        Transition::Advance => {
            let updated = sqlx::query(
                "UPDATE submission SET status = $3, judger_node = COALESCE($4, judger_node)
                  WHERE id = $1 AND judge_version = $2 AND status IN (5, 6, 7) AND status <= $3",
            )
            .bind(result.submit_id)
            .bind(version)
            .bind(result.status.as_i16())
            .bind(&result.judger_node)
            .execute(pool)
            .await
            .map_err(AppError::internal)?;
            if updated.rows_affected() != 0 {
                log_cache_error(&result, cache.upsert_submission_status_cas(&cached).await);
            }
        }
        Transition::Finish => {
            if let Some(fact) = finish(pool, &result).await? {
                cached.time_ms = Some(result.time_ms.unwrap_or_default());
                cached.memory_kb = Some(result.memory_kb.unwrap_or_default());
                log_cache_error(&result, cache.finish_pending_submission(&cached).await);
                invalidate_statistics(cache, [fact.user_id], []).await;
                if result.status == JudgeStatus::SystemError {
                    let mut record = SystemErrorRecord::new(
                        ErrorService::Judger,
                        "Judge reported a system error",
                    )
                    .with_context(result_context(&result));
                    if let Some(detail) = &result.error_message {
                        record = record.with_detail(detail);
                    }
                    errors.record(record);
                }
            }
        }
    }
    Ok(true)
}

fn valid(result: &InternalJudgeResult) -> bool {
    let valid_status = match result.state {
        JudgeResultState::Finished => {
            !result.status.is_intermediate() && result.status != JudgeStatus::SubmittedFailed
        }
        _ => matches!(result.status, JudgeStatus::Compiling | JudgeStatus::Judging),
    };
    let mut case_ids = HashSet::new();
    valid_status
        && result
            .judger_node
            .as_ref()
            .is_none_or(|node| node.chars().count() <= 64 && !node.contains('\0'))
        && result
            .error_message
            .as_ref()
            .is_none_or(|text| !text.contains('\0'))
        && result
            .compile_output
            .as_ref()
            .is_none_or(|text| !text.contains('\0'))
        && result.cases.iter().all(|case| {
            case.case_id > 0
                && case.seq >= 0
                && case.time_ms >= 0
                && case.memory_kb >= 0
                && !case.status.is_intermediate()
                && case_ids.insert(case.case_id)
                && case
                    .checker_message
                    .as_ref()
                    .is_none_or(|text| !text.contains('\0'))
        })
}

fn result_context(result: &InternalJudgeResult) -> serde_json::Value {
    serde_json::json!({"submit_id": result.submit_id, "judge_version": result.submission_judge_version})
}

fn log_rejection(errors: &SystemErrorLogger, result: &InternalJudgeResult, message: &str) {
    errors.record(
        SystemErrorRecord::new(ErrorService::Api, message).with_context(result_context(result)),
    );
}

fn log_cache_error(result: &InternalJudgeResult, update: AppResult<bool>) {
    if let Err(error) = update {
        tracing::warn!(submit_id = %result.submit_id, %error, "Failed to cache judge result");
    }
}

async fn finish(pool: &PgPool, result: &InternalJudgeResult) -> AppResult<Option<SubmissionFact>> {
    let mut tx = pool.begin().await.map_err(AppError::internal)?;
    let fact: Option<SubmissionFact> = sqlx::query_as(
        "UPDATE submission SET status = $3, time_ms = $4, memory_kb = $5, error_message = $6, judger_node = $7
          WHERE id = $1 AND judge_version = $2 AND status IN (5, 6, 7)
          RETURNING user_id, problem_id, created_at",
    ).bind(result.submit_id).bind(result.submission_judge_version).bind(result.status.as_i16())
        .bind(result.time_ms.unwrap_or_default()).bind(result.memory_kb.unwrap_or_default())
        .bind(result.error_message.as_deref().or(result.compile_output.as_deref())).bind(&result.judger_node)
        .fetch_optional(&mut *tx).await.map_err(AppError::internal)?;
    if let Some(fact) = &fact {
        lock_statistics_inputs(&mut tx, &[fact.problem_id], &[fact.user_id]).await?;
        upsert_cases(&mut tx, result).await?;
        stats::update(&mut tx, result, fact).await?;
        // Ordinary verdicts become visible on the scoreboard when its window expires.
        crate::shared::bump_statistics_epochs(&mut tx, &[fact.user_id], &[]).await?;
    }
    tx.commit().await.map_err(AppError::internal)?;
    Ok(fact)
}

async fn upsert_cases(
    tx: &mut Transaction<'_, Postgres>,
    result: &InternalJudgeResult,
) -> AppResult<()> {
    if result.cases.is_empty() {
        return Ok(());
    }
    let ids: Vec<_> = result.cases.iter().map(|case| case.case_id).collect();
    let seqs: Vec<_> = result.cases.iter().map(|case| case.seq).collect();
    let statuses: Vec<_> = result
        .cases
        .iter()
        .map(|case| case.status.as_i16())
        .collect();
    let times: Vec<_> = result.cases.iter().map(|case| case.time_ms).collect();
    let memories: Vec<_> = result.cases.iter().map(|case| case.memory_kb).collect();
    let messages: Vec<_> = result
        .cases
        .iter()
        .map(|case| case.checker_message.as_deref())
        .collect();
    sqlx::query(
        "INSERT INTO submission_case (submission_id, case_id, seq, status, time_ms, memory_kb, checker_message)
         SELECT $1, detail.* FROM UNNEST($2::bigint[], $3::int[], $4::smallint[], $5::int[], $6::int[], $7::text[]) AS detail
         ON CONFLICT (submission_id, case_id) DO UPDATE SET seq = EXCLUDED.seq, status = EXCLUDED.status,
            time_ms = EXCLUDED.time_ms, memory_kb = EXCLUDED.memory_kb, checker_message = EXCLUDED.checker_message",
    ).bind(result.submit_id).bind(ids).bind(seqs).bind(statuses).bind(times).bind(memories).bind(messages)
        .execute(&mut **tx).await.map_err(AppError::internal)?;
    Ok(())
}
