use rhenium_core::{AppError, AppResult, InternalJudgeResult, JudgeStatus};
use sqlx::{Postgres, Transaction};

use super::handler::SubmissionFact;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatisticsBucket {
    Accepted,
    WrongAnswer,
    TimeLimit,
    MemoryLimit,
    RuntimeError,
    CompileError,
    Other,
}

pub fn statistics_bucket(status: JudgeStatus) -> Option<StatisticsBucket> {
    Some(match status {
        JudgeStatus::Accepted => StatisticsBucket::Accepted,
        JudgeStatus::WrongAnswer => StatisticsBucket::WrongAnswer,
        JudgeStatus::TimeLimitExceeded => StatisticsBucket::TimeLimit,
        JudgeStatus::MemoryLimitExceeded => StatisticsBucket::MemoryLimit,
        JudgeStatus::RuntimeError => StatisticsBucket::RuntimeError,
        JudgeStatus::CompileError => StatisticsBucket::CompileError,
        JudgeStatus::SubmittedFailed => return None,
        status if status.is_intermediate() => return None,
        _ => StatisticsBucket::Other,
    })
}

pub(super) async fn update(
    tx: &mut Transaction<'_, Postgres>,
    result: &InternalJudgeResult,
    fact: &SubmissionFact,
) -> AppResult<()> {
    let bucket = statistics_bucket(result.status)
        .ok_or_else(|| AppError::internal("missing terminal statistics bucket"))?;
    let accepted = bucket == StatisticsBucket::Accepted;
    sqlx::query(
        "INSERT INTO problem_statistics (problem_id, submission_count, ac_count, wa_count, tle_count,
                                          mle_count, re_count, ce_count, other_count)
         VALUES ($1,1,$2,$3,$4,$5,$6,$7,$8)
         ON CONFLICT (problem_id) DO UPDATE SET submission_count = problem_statistics.submission_count + 1,
             ac_count = problem_statistics.ac_count + EXCLUDED.ac_count,
             wa_count = problem_statistics.wa_count + EXCLUDED.wa_count,
             tle_count = problem_statistics.tle_count + EXCLUDED.tle_count,
             mle_count = problem_statistics.mle_count + EXCLUDED.mle_count,
             re_count = problem_statistics.re_count + EXCLUDED.re_count,
             ce_count = problem_statistics.ce_count + EXCLUDED.ce_count,
             other_count = problem_statistics.other_count + EXCLUDED.other_count, updated_at = NOW()",
    ).bind(fact.problem_id).bind(i32::from(accepted))
        .bind(i32::from(bucket == StatisticsBucket::WrongAnswer)).bind(i32::from(bucket == StatisticsBucket::TimeLimit))
        .bind(i32::from(bucket == StatisticsBucket::MemoryLimit)).bind(i32::from(bucket == StatisticsBucket::RuntimeError))
        .bind(i32::from(bucket == StatisticsBucket::CompileError)).bind(i32::from(bucket == StatisticsBucket::Other))
        .execute(&mut **tx).await.map_err(AppError::internal)?;
    let first_ac = if accepted {
        let update = sqlx::query(
            "INSERT INTO user_solved_problem (user_id, problem_id, submission_id, is_solved, solved_at)
             VALUES ($1,$2,$3,TRUE,$4)
             ON CONFLICT (user_id, problem_id) DO UPDATE SET submission_id = EXCLUDED.submission_id,
                 is_solved = TRUE, solved_at = EXCLUDED.solved_at WHERE NOT user_solved_problem.is_solved",
        ).bind(fact.user_id).bind(fact.problem_id).bind(result.submit_id).bind(fact.created_at)
            .execute(&mut **tx).await.map_err(AppError::internal)?;
        if update.rows_affected() == 0 {
            sqlx::query(
                "UPDATE user_solved_problem SET submission_id = $3, solved_at = $4
                  WHERE user_id = $1 AND problem_id = $2 AND (solved_at, submission_id) > ($4, $3)",
            )
            .bind(fact.user_id)
            .bind(fact.problem_id)
            .bind(result.submit_id)
            .bind(fact.created_at)
            .execute(&mut **tx)
            .await
            .map_err(AppError::internal)?;
        }
        update.rows_affected() == 1
    } else {
        false
    };
    sqlx::query(
        "INSERT INTO user_statistics (user_id, submission_count, ac_count, solved_count, last_solved_at)
         VALUES ($1,1,$2,$3,(SELECT MAX(solved_at) FROM user_solved_problem WHERE user_id = $1 AND is_solved))
         ON CONFLICT (user_id) DO UPDATE SET submission_count = user_statistics.submission_count + 1,
             ac_count = user_statistics.ac_count + EXCLUDED.ac_count,
             solved_count = user_statistics.solved_count + EXCLUDED.solved_count,
             last_solved_at = EXCLUDED.last_solved_at, updated_at = NOW()",
    ).bind(fact.user_id).bind(i32::from(accepted)).bind(i32::from(first_ac)).execute(&mut **tx)
        .await.map_err(AppError::internal)?;
    Ok(())
}
