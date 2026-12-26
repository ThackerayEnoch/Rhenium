use std::collections::HashMap;

use rhenium_core::{AppError, AppResult, ErrorCode, SubmissionId, UtcDateTime};
use rhenium_infra::cache::{CacheClient, JudgeStatusCache};
use sqlx::PgConnection;

use super::{check_batch_size, Target};

pub(super) fn threshold(seconds: Option<i64>) -> AppResult<i64> {
    let seconds = seconds.unwrap_or(300);
    if !(30..=86_400).contains(&seconds) {
        return Err(AppError::biz(
            ErrorCode::ValidationFailed,
            "卡住提交的阈值必须介于 30 到 86400 秒之间",
        ));
    }
    Ok(seconds)
}

pub(super) async fn lock_targets(
    conn: &mut PgConnection,
    cache: &CacheClient,
    threshold: i64,
) -> AppResult<Vec<Target>> {
    // Lock in the same order as the other scopes, before checking each locked version's heartbeat.
    let candidates: Vec<(SubmissionId, i64)> = sqlx::query_as(
        "SELECT id, judge_version FROM submission
         WHERE status IN (5, 6, 7) AND updated_at < NOW() - make_interval(secs => $1)
         ORDER BY id FOR UPDATE",
    )
    .bind(threshold as f64)
    .fetch_all(&mut *conn)
    .await
    .map_err(AppError::internal)?;
    let ids: Vec<_> = candidates.iter().map(|(id, _)| *id).collect();
    let statuses = match cache.get_submission_statuses(&ids).await {
        Ok(statuses) => statuses,
        Err(_) => {
            tracing::warn!("Judge progress cache unavailable, using database timestamps");
            HashMap::new()
        }
    };
    let ids = stale_ids(
        candidates,
        &statuses,
        UtcDateTime::now().unix_timestamp(),
        threshold,
    );
    check_batch_size(ids.len())?;
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    sqlx::query_as(
        "SELECT id, user_id, problem_id, contest_id, language_id, code, judge_version
         FROM submission WHERE id = ANY($1) ORDER BY id",
    )
    .bind(ids)
    .fetch_all(conn)
    .await
    .map_err(AppError::internal)
}

fn stale_ids(
    candidates: Vec<(SubmissionId, i64)>,
    statuses: &HashMap<SubmissionId, JudgeStatusCache>,
    now: i64,
    threshold: i64,
) -> Vec<SubmissionId> {
    candidates
        .into_iter()
        .filter(|(id, version)| {
            !statuses.get(id).is_some_and(|heartbeat| {
                heartbeat.submission_judge_version == *version
                    && now.saturating_sub(heartbeat.updated_at) < threshold
            })
        })
        .map(|(id, _)| id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rhenium_core::JudgeStatus;

    #[test]
    fn threshold_defaults_and_bounds() {
        assert_eq!(threshold(None).unwrap(), 300);
        assert_eq!(threshold(Some(30)).unwrap(), 30);
        assert_eq!(threshold(Some(86_400)).unwrap(), 86_400);
        for invalid in [i64::MIN, 29, 86_401, i64::MAX] {
            assert!(matches!(
                threshold(Some(invalid)),
                Err(AppError::Business {
                    code: ErrorCode::ValidationFailed,
                    ..
                })
            ));
        }
    }

    #[test]
    fn only_fresh_matching_versions_are_excluded_before_batch_validation() {
        let ids: Vec<_> = (1..=5002)
            .map(|id| SubmissionId::new(id).unwrap())
            .collect();
        let candidates: Vec<_> = ids.iter().map(|id| (*id, 3)).collect();
        let status = |id, version, updated_at| JudgeStatusCache {
            submit_id: id,
            submission_judge_version: version,
            status: JudgeStatus::Judging,
            completed_cases: None,
            passed_cases: None,
            total_cases: None,
            time_ms: None,
            memory_kb: None,
            judger_node: None,
            updated_at,
        };
        let statuses = HashMap::from([
            (ids[0], status(ids[0], 3, 71)),
            (ids[1], status(ids[1], 3, 100)),
            (ids[2], status(ids[2], 3, 70)),
            (ids[3], status(ids[3], 2, 99)),
        ]);
        let stale = stale_ids(candidates.clone(), &statuses, 100, 30);
        assert_eq!(stale, ids[2..]);
        assert!(check_batch_size(stale.len()).is_ok());
        let unavailable = stale_ids(candidates, &HashMap::new(), 100, 30);
        assert_eq!(unavailable, ids);
        assert!(matches!(
            check_batch_size(unavailable.len()),
            Err(AppError::Business {
                code: ErrorCode::ValidationFailed,
                ..
            })
        ));
    }
}
