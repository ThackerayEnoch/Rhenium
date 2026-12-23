use super::dto::StuckSubmissionDto;
use crate::ok;
use axum::extract::{FromRef, Query, State};
use rhenium_auth::CurrentUser;
use rhenium_core::{
    ApiResponse, AppError, AppResult, ContestId, JudgeStatus, ProblemId, SubmissionId, UserId,
};
use rhenium_infra::{
    cache::{CacheClient, JudgeStatusCache},
    db::PgPool,
};
use serde::Deserialize;
use time::OffsetDateTime;
#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct StuckQuery {
    pub threshold_secs: Option<i64>,
    pub limit: Option<u32>,
}
pub fn filter_fresh(
    rows: Vec<StuckSubmissionDto>,
    statuses: &std::collections::HashMap<SubmissionId, JudgeStatusCache>,
    now: i64,
    threshold: i64,
) -> Vec<StuckSubmissionDto> {
    rows.into_iter()
        .filter_map(|mut row| {
            let db = row.updated_at.unix_timestamp();
            if let Some(c) = statuses.get(&row.id) {
                if c.submission_judge_version == row.judge_version
                    && now.saturating_sub(c.updated_at) < threshold
                {
                    return None;
                }
                if c.submission_judge_version == row.judge_version {
                    row.stuck_secs = now.saturating_sub(db.max(c.updated_at)).max(0);
                }
            }
            row.stuck_secs = row.stuck_secs.max(0);
            Some(row)
        })
        .collect()
}

pub async fn count_stuck(pool: &PgPool, cache: &CacheClient) -> AppResult<i64> {
    #[derive(sqlx::FromRow)]
    struct Candidate {
        id: SubmissionId,
        judge_version: i64,
    }
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM submission WHERE status IN (5,6,7) AND updated_at < NOW()-INTERVAL '300 seconds'").fetch_one(pool).await.map_err(AppError::internal)?;
    if count == 0 || count > 200 {
        return Ok(count);
    }
    let rows: Vec<Candidate> = sqlx::query_as("SELECT id,judge_version FROM submission WHERE status IN (5,6,7) AND updated_at < NOW()-INTERVAL '300 seconds' ORDER BY updated_at ASC LIMIT 200")
        .fetch_all(pool).await.map_err(AppError::internal)?;
    let statuses = match cache
        .get_submission_statuses(&rows.iter().map(|row| row.id).collect::<Vec<_>>())
        .await
    {
        Ok(statuses) => statuses,
        Err(_) => {
            tracing::warn!("Judge progress cache unavailable for stuck count");
            Default::default()
        }
    };
    let now = OffsetDateTime::now_utc().unix_timestamp();
    Ok(rows
        .into_iter()
        .filter(|row| {
            statuses.get(&row.id).is_none_or(|status| {
                status.submission_judge_version != row.judge_version
                    || now.saturating_sub(status.updated_at) >= 300
            })
        })
        .count() as i64)
}
#[utoipa::path(get, path="/api/admin/monitor/stuck-submissions", operation_id="monitor_stuck_submissions", tag="monitor", params(StuckQuery), security(("bearer_auth"=[]),("cookie_auth"=[])), responses((status=200,body=ApiResponse<Vec<StuckSubmissionDto>>)))]
pub async fn handler<S>(
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    query: Result<Query<StuckQuery>, axum::extract::rejection::QueryRejection>,
    _user: CurrentUser,
) -> AppResult<axum::Json<ApiResponse<Vec<StuckSubmissionDto>>>>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
{
    let Query(query) = query.map_err(|_| crate::invalid("invalid stuck submission query"))?;
    Ok(ok(list(&pool, &cache, query).await?))
}

pub async fn list(
    pool: &PgPool,
    cache: &CacheClient,
    query: StuckQuery,
) -> AppResult<Vec<StuckSubmissionDto>> {
    let threshold = query.threshold_secs.unwrap_or(300);
    let limit = query.limit.unwrap_or(50);
    if !(30..=86_400).contains(&threshold) || !(1..=200).contains(&limit) {
        return Err(AppError::biz(
            rhenium_core::ErrorCode::ValidationFailed,
            "invalid stuck submission query",
        ));
    }
    #[derive(sqlx::FromRow)]
    struct Row {
        id: SubmissionId,
        problem_id: ProblemId,
        problem_display_id: Option<String>,
        user_id: UserId,
        username: Option<String>,
        contest_id: Option<ContestId>,
        language_name: Option<String>,
        status: i16,
        judge_version: i64,
        judger_node: Option<String>,
        created_at: OffsetDateTime,
        updated_at: OffsetDateTime,
    }
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT s.id,s.problem_id,p.display_id AS problem_display_id,s.user_id,u.username,
         s.contest_id,l.name AS language_name,s.status,s.judge_version,s.judger_node,s.created_at,s.updated_at
         FROM submission s LEFT JOIN problem p ON p.id=s.problem_id
         LEFT JOIN user_account u ON u.id=s.user_id LEFT JOIN language l ON l.id=s.language_id
         WHERE s.status IN (5,6,7) AND s.updated_at < NOW()-make_interval(secs=>$1)
         ORDER BY s.updated_at ASC,s.id ASC LIMIT $2"
    )
    .bind(threshold as f64).bind(i64::from(limit)).fetch_all(pool).await.map_err(AppError::internal)?;
    let ids: Vec<_> = rows.iter().map(|r| r.id).collect();
    let statuses = match cache.get_submission_statuses(&ids).await {
        Ok(statuses) => statuses,
        Err(_) => {
            tracing::warn!("Judge progress cache unavailable, using database timestamps");
            Default::default()
        }
    };
    let now = OffsetDateTime::now_utc().unix_timestamp();
    let result = filter_fresh(
        rows.into_iter()
            .filter_map(|r| {
                Some(StuckSubmissionDto {
                    id: r.id,
                    problem_id: r.problem_id,
                    problem_display_id: r.problem_display_id,
                    user_id: r.user_id,
                    username: r.username,
                    contest_id: r.contest_id,
                    language_name: r.language_name,
                    status: JudgeStatus::from_i16(r.status)?,
                    judge_version: r.judge_version,
                    judger_node: r.judger_node,
                    created_at: r.created_at,
                    updated_at: r.updated_at,
                    stuck_secs: now.saturating_sub(r.updated_at.unix_timestamp()).max(0),
                })
            })
            .collect(),
        &statuses,
        now,
        threshold,
    );
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rhenium_infra::cache::JudgeStatusCache;
    #[test]
    fn fresh_matching_cache_entry_is_excluded() {
        let id = SubmissionId::new(1).expect("positive");
        let row = StuckSubmissionDto {
            id,
            problem_id: ProblemId::new(1).expect("positive"),
            problem_display_id: None,
            user_id: UserId::new(1).expect("positive"),
            username: None,
            contest_id: None,
            language_name: None,
            status: JudgeStatus::Judging,
            judge_version: 2,
            judger_node: None,
            created_at: OffsetDateTime::UNIX_EPOCH,
            updated_at: OffsetDateTime::from_unix_timestamp(10).expect("timestamp"),
            stuck_secs: 100,
        };
        let cache = JudgeStatusCache {
            submit_id: id,
            submission_judge_version: 2,
            status: JudgeStatus::Judging,
            completed_cases: None,
            passed_cases: None,
            total_cases: None,
            time_ms: None,
            memory_kb: None,
            judger_node: None,
            updated_at: 95,
        };
        assert!(filter_fresh(
            vec![row],
            &std::collections::HashMap::from([(id, cache)]),
            100,
            30
        )
        .is_empty());
    }

    #[test]
    fn matching_cache_timestamp_is_used_for_stuck_age() {
        let id = SubmissionId::new(2).expect("positive");
        let row = StuckSubmissionDto {
            id,
            problem_id: ProblemId::new(1).expect("positive"),
            problem_display_id: None,
            user_id: UserId::new(1).expect("positive"),
            username: None,
            contest_id: None,
            language_name: None,
            status: JudgeStatus::Judging,
            judge_version: 2,
            judger_node: None,
            created_at: OffsetDateTime::UNIX_EPOCH,
            updated_at: OffsetDateTime::from_unix_timestamp(10).expect("timestamp"),
            stuck_secs: 190,
        };
        let cache = JudgeStatusCache {
            submit_id: id,
            submission_judge_version: 2,
            status: JudgeStatus::Judging,
            completed_cases: None,
            passed_cases: None,
            total_cases: None,
            time_ms: None,
            memory_kb: None,
            judger_node: None,
            updated_at: 100,
        };
        let result = filter_fresh(
            vec![row.clone()],
            &std::collections::HashMap::from([(id, cache.clone())]),
            200,
            30,
        );
        assert_eq!(result[0].stuck_secs, 100);
        let ancient = JudgeStatusCache {
            updated_at: i64::MIN,
            ..cache
        };
        let result = filter_fresh(
            vec![row],
            &std::collections::HashMap::from([(id, ancient)]),
            i64::MAX,
            30,
        );
        assert_eq!(result[0].stuck_secs, i64::MAX - 10);
    }

    #[test]
    fn stale_versions_and_missing_cache_preserve_database_age() {
        let id = SubmissionId::new(3).expect("positive");
        let row = StuckSubmissionDto {
            id,
            problem_id: ProblemId::new(1).expect("positive"),
            problem_display_id: None,
            user_id: UserId::new(1).expect("positive"),
            username: None,
            contest_id: None,
            language_name: None,
            status: JudgeStatus::Judging,
            judge_version: 2,
            judger_node: None,
            created_at: OffsetDateTime::UNIX_EPOCH,
            updated_at: OffsetDateTime::from_unix_timestamp(10).expect("timestamp"),
            stuck_secs: 190,
        };
        let cached = JudgeStatusCache {
            submit_id: id,
            submission_judge_version: 1,
            status: JudgeStatus::Judging,
            completed_cases: None,
            passed_cases: None,
            total_cases: None,
            time_ms: None,
            memory_kb: None,
            judger_node: None,
            updated_at: 199,
        };
        let result = filter_fresh(
            vec![row.clone()],
            &std::collections::HashMap::from([(id, cached)]),
            200,
            30,
        );
        assert_eq!(result[0].stuck_secs, 190);
        assert_eq!(
            filter_fresh(vec![row], &Default::default(), 200, 30)[0].stuck_secs,
            190
        );
    }
}
