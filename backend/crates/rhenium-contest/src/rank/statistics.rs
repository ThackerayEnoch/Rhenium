use rhenium_auth::{
    authz::{contest_decision, tx_check, ContestDecision, ContestPolicy},
    AuthSession,
};
use rhenium_core::{AppError, AppResult, ContestId, NormalizedPage, PageData, UtcDateTime};
use sqlx::{PgPool, Postgres, Transaction};

use super::dto::{ContestStatisticsDto, ContestStudentStatisticsPageDto, ContestTrendBucketDto};

macro_rules! eligible_submissions {
    ($query:literal) => {
        concat!(
            "WITH lineup AS (
                SELECT cp.problem_id, cp.display_seq, p.title
                  FROM contest_problem cp JOIN problem p ON p.id = cp.problem_id
                 WHERE cp.contest_id = $1
            ), eligible AS (
                SELECT s.problem_id, s.user_id, s.status, s.created_at
                  FROM submission s JOIN lineup p ON p.problem_id = s.problem_id
                 WHERE s.contest_id = $1 AND s.created_at BETWEEN $2 AND $3
            )
            ",
            $query
        )
    };
}

const PROBLEM_COUNTS: &str = eligible_submissions!(
    "SELECT p.problem_id, p.display_seq, p.title,
       COUNT(s.problem_id) AS submission_count,
       COUNT(*) FILTER (WHERE s.status = 0) AS ac_count,
       COUNT(*) FILTER (WHERE s.status = -1) AS wa_count,
       COUNT(*) FILTER (WHERE s.status = 1) AS tle_count,
       COUNT(*) FILTER (WHERE s.status = 2) AS mle_count,
       COUNT(*) FILTER (WHERE s.status = 3) AS re_count,
       COUNT(*) FILTER (WHERE s.status = -2) AS ce_count,
       COUNT(*) FILTER (WHERE s.status NOT IN (0,-1,1,2,3,-2)) AS other_count,
       COUNT(DISTINCT s.user_id) AS distinct_submitters
     FROM lineup p LEFT JOIN eligible s ON s.problem_id = p.problem_id
     GROUP BY p.problem_id, p.display_seq, p.title ORDER BY p.display_seq"
);

const TOTALS: &str = eligible_submissions!(
    "SELECT (SELECT COUNT(*) FROM contest_user WHERE contest_id = $1) AS registered_count,
       COUNT(DISTINCT user_id) AS active_submitter_count, COUNT(*) AS total_submissions,
       COUNT(*) FILTER (WHERE status = 0) AS total_ac
     FROM eligible"
);

const TREND_COUNTS: &str = eligible_submissions!(
    "SELECT width_bucket(created_at, $4::timestamptz[]) AS bucket, COUNT(*)
     FROM eligible GROUP BY bucket"
);

const STUDENT_TOTALS: &str = eligible_submissions!(
    "SELECT (SELECT COUNT(*) FROM lineup) AS problem_count, COUNT(*) AS total
     FROM (
         SELECT user_id FROM contest_user WHERE contest_id = $1
         UNION SELECT user_id FROM eligible
     ) participants"
);

const STUDENT_ROWS: &str = eligible_submissions!(
    ", attempts AS (
         SELECT user_id, COUNT(*) AS submission_count,
                COUNT(DISTINCT problem_id) FILTER (WHERE status = 0) AS solved_count
         FROM eligible GROUP BY user_id
     ), roster AS (
         SELECT user_id FROM contest_user WHERE contest_id = $1
     ), page AS (
         SELECT COALESCE(r.user_id, a.user_id) AS user_id,
                COALESCE(a.solved_count, 0) AS solved_count,
                COALESCE(a.submission_count, 0) AS submission_count
         FROM roster r FULL JOIN attempts a ON r.user_id = a.user_id
         ORDER BY solved_count DESC, user_id LIMIT $4 OFFSET $5
     )
     SELECT p.user_id, u.username, u.nickname, p.solved_count, p.submission_count
     FROM page p LEFT JOIN user_account u ON u.id = p.user_id
     ORDER BY p.solved_count DESC, p.user_id"
);

async fn snapshot<'a>(
    pool: &'a PgPool,
    id: ContestId,
    session: &AuthSession,
    policy: ContestPolicy,
) -> AppResult<(Transaction<'a, Postgres>, ContestDecision)> {
    let mut tx = pool.begin().await.map_err(AppError::internal)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(AppError::internal)?;
    // Re-check the current principal and contest role in the same snapshot as the results.
    let actor = tx_check::actor(&mut tx, session).await?;
    let now_ms = UtcDateTime::now().unix_timestamp() * 1_000;
    let decision = contest_decision(&mut tx, &actor, id, policy, now_ms).await?;
    Ok((tx, decision))
}

pub(super) async fn summary(
    pool: &PgPool,
    id: ContestId,
    actor: &AuthSession,
) -> AppResult<ContestStatisticsDto> {
    let (mut tx, decision) = snapshot(pool, id, actor, ContestPolicy::StaffView).await?;
    let start = decision.facts.start_time;
    let end = decision.facts.end_time;
    let problems = sqlx::query_as(PROBLEM_COUNTS)
        .bind(id)
        .bind(start)
        .bind(end)
        .fetch_all(&mut *tx)
        .await
        .map_err(AppError::internal)?;
    let totals = sqlx::query_as(TOTALS)
        .bind(id)
        .bind(start)
        .bind(end)
        .fetch_one(&mut *tx)
        .await
        .map_err(AppError::internal)?;
    let trend = trend(&mut tx, id, start, end).await?;
    tx.commit().await.map_err(AppError::internal)?;
    Ok(ContestStatisticsDto {
        totals,
        problems,
        trend,
        can_view_student_statistics: decision.role.can_manage(),
    })
}

fn bucket_bounds(start: UtcDateTime, end: UtcDateTime) -> AppResult<Vec<UtcDateTime>> {
    let start_ns = start.into_inner().unix_timestamp_nanos();
    let duration = (end.into_inner().unix_timestamp_nanos() - start_ns) / 1_000;
    if duration <= 0 {
        return Ok(Vec::new());
    }
    let buckets = duration.min(20);
    (0..=buckets)
        .map(|index| {
            let elapsed = (index * duration + buckets - 1) / buckets;
            time::OffsetDateTime::from_unix_timestamp_nanos(start_ns + elapsed * 1_000)
                .map(UtcDateTime::from)
                .map_err(AppError::internal)
        })
        .collect()
}

async fn trend(
    tx: &mut Transaction<'_, Postgres>,
    id: ContestId,
    start: UtcDateTime,
    end: UtcDateTime,
) -> AppResult<Option<Vec<ContestTrendBucketDto>>> {
    let bounds = bucket_bounds(start, end)?;
    let Some((_, lower_bounds)) = bounds.split_last() else {
        return Ok(None);
    };
    let counts: Vec<(i32, i64)> = sqlx::query_as(TREND_COUNTS)
        .bind(id)
        .bind(start)
        .bind(end)
        .bind(lower_bounds)
        .fetch_all(&mut **tx)
        .await
        .map_err(AppError::internal)?;
    let mut buckets: Vec<_> = bounds
        .windows(2)
        .map(|bounds| ContestTrendBucketDto {
            start_at: bounds[0],
            end_at: bounds[1],
            submission_count: 0,
        })
        .collect();
    for (index, count) in counts {
        let bucket = usize::try_from(index - 1)
            .ok()
            .and_then(|index| buckets.get_mut(index))
            .ok_or_else(|| AppError::internal("submission outside trend buckets"))?;
        bucket.submission_count = count;
    }
    Ok(Some(buckets))
}

pub(super) async fn students(
    pool: &PgPool,
    id: ContestId,
    actor: &AuthSession,
    page: NormalizedPage,
) -> AppResult<ContestStudentStatisticsPageDto> {
    let (mut tx, decision) = snapshot(pool, id, actor, ContestPolicy::StaffManage).await?;
    let start = decision.facts.start_time;
    let end = decision.facts.end_time;
    let (problem_count, total) = sqlx::query_as(STUDENT_TOTALS)
        .bind(id)
        .bind(start)
        .bind(end)
        .fetch_one(&mut *tx)
        .await
        .map_err(AppError::internal)?;
    let items = sqlx::query_as(STUDENT_ROWS)
        .bind(id)
        .bind(start)
        .bind(end)
        .bind(page.limit)
        .bind(page.offset)
        .fetch_all(&mut *tx)
        .await
        .map_err(AppError::internal)?;
    tx.commit().await.map_err(AppError::internal)?;
    Ok(ContestStudentStatisticsPageDto {
        page: PageData::new(items, total, page.page, page.page_size),
        problem_count,
    })
}
