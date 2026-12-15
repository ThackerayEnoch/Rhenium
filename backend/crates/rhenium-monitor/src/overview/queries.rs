use super::dto::*;
use rhenium_core::{AppError, AppResult};
use rhenium_infra::db::PgPool;
use time::OffsetDateTime;

#[derive(sqlx::FromRow)]
struct SummaryRow {
    total_users: i64,
    total_problems: i64,
    public_problems: i64,
    active_contest_count: i64,
    today_submissions: i64,
    today_accepted: i64,
    total_submissions: i64,
    total_accepted: i64,
    unresolved_error_count: i64,
}

pub async fn summary(
    pool: &PgPool,
    (start, end): (OffsetDateTime, OffsetDateTime),
) -> AppResult<OverviewSummary> {
    let row: SummaryRow = sqlx::query_as(
        "SELECT (SELECT COUNT(*) FROM user_account) AS total_users,
         (SELECT COUNT(*) FROM problem) AS total_problems,
         (SELECT COUNT(*) FROM problem WHERE visibility=1) AS public_problems,
         (SELECT COUNT(*) FROM contest WHERE is_visible=TRUE AND start_time<=NOW() AND end_time>NOW()) AS active_contest_count,
         COUNT(*) FILTER (WHERE created_at >= $1 AND created_at < $2) AS today_submissions,
         COUNT(*) FILTER (WHERE created_at >= $1 AND created_at < $2 AND status=0) AS today_accepted,
         COUNT(*) AS total_submissions, COUNT(*) FILTER (WHERE status=0) AS total_accepted,
         (SELECT COUNT(*) FROM system_error_log WHERE is_resolved=FALSE) AS unresolved_error_count
         FROM submission"
    ).bind(start).bind(end).fetch_one(pool).await.map_err(AppError::internal)?;
    Ok(OverviewSummary {
        total_users: row.total_users,
        online_users: 0,
        total_problems: row.total_problems,
        public_problems: row.public_problems,
        active_contest_count: row.active_contest_count,
        today_submissions: row.today_submissions,
        today_accepted: row.today_accepted,
        total_submissions: row.total_submissions,
        total_accepted: row.total_accepted,
        stuck_count: 0,
        unresolved_error_count: row.unresolved_error_count,
        pending_queue_length: None,
        online_judgers: 0,
        total_judgers: 0,
    })
}

pub async fn verdicts(
    pool: &PgPool,
    (start, end): (OffsetDateTime, OffsetDateTime),
) -> AppResult<VerdictCounts> {
    sqlx::query_as(
        "SELECT COUNT(*) FILTER (WHERE status=0) accepted, COUNT(*) FILTER (WHERE status=-1) wrong_answer,
         COUNT(*) FILTER (WHERE status=1) time_limit_exceeded, COUNT(*) FILTER (WHERE status=2) memory_limit_exceeded,
         COUNT(*) FILTER (WHERE status=3) runtime_error, COUNT(*) FILTER (WHERE status=-2) compile_error,
         COUNT(*) FILTER (WHERE status=-3) presentation_error, COUNT(*) FILTER (WHERE status=4) system_error,
         COUNT(*) FILTER (WHERE status=10) submitted_failed, COUNT(*) FILTER (WHERE status=-4) cancelled,
         COUNT(*) FILTER (WHERE status=5) pending, COUNT(*) FILTER (WHERE status=6) compiling,
         COUNT(*) FILTER (WHERE status=7) judging FROM submission WHERE created_at >= $1 AND created_at < $2"
    ).bind(start).bind(end).fetch_one(pool).await.map_err(AppError::internal)
}

pub async fn languages(
    pool: &PgPool,
    (start, end): (OffsetDateTime, OffsetDateTime),
) -> AppResult<Vec<LanguageSubmissionCountDto>> {
    sqlx::query_as(
        "SELECT s.language_id, COALESCE(l.name,'unknown') AS language_name, COUNT(*) AS submission_count,
         COUNT(*) FILTER (WHERE s.status=0) AS accepted_count FROM submission s LEFT JOIN language l ON l.id=s.language_id
         WHERE s.created_at >= $1 AND s.created_at < $2 GROUP BY s.language_id,l.name ORDER BY submission_count DESC,s.language_id ASC"
    ).bind(start).bind(end).fetch_all(pool).await.map_err(AppError::internal)
}

pub async fn hourly(pool: &PgPool) -> AppResult<Vec<HourlySubmissionTrendDto>> {
    sqlx::query_as(
        "WITH hours AS (SELECT generate_series(date_trunc('hour', NOW()) - INTERVAL '23 hours', date_trunc('hour', NOW()), INTERVAL '1 hour') AS hour_start),
         counts AS (SELECT date_trunc('hour',created_at) AS hour_start, COUNT(*) AS submissions,
         COUNT(*) FILTER (WHERE status=0) AS accepted, COUNT(*) FILTER (WHERE status IN (4,10)) AS system_errors
         FROM submission WHERE created_at >= date_trunc('hour',NOW()) - INTERVAL '23 hours' AND created_at < date_trunc('hour',NOW()) + INTERVAL '1 hour' GROUP BY 1)
         SELECT hours.hour_start,COALESCE(counts.submissions,0)::bigint AS submissions,
         COALESCE(counts.accepted,0)::bigint AS accepted,COALESCE(counts.system_errors,0)::bigint AS system_errors
         FROM hours LEFT JOIN counts USING(hour_start) ORDER BY hours.hour_start ASC"
    ).fetch_all(pool).await.map_err(AppError::internal)
}

pub async fn contests(pool: &PgPool) -> AppResult<Vec<ActiveContestDto>> {
    sqlx::query_as(
        "WITH active AS (SELECT id,title,end_time FROM contest WHERE is_visible=TRUE AND start_time<=NOW() AND end_time>NOW() ORDER BY end_time ASC,id ASC LIMIT 20),
         pending AS (SELECT s.contest_id, COUNT(*) AS pending_submissions FROM submission s JOIN active a ON a.id=s.contest_id WHERE s.status IN (5,6,7) GROUP BY s.contest_id),
         unread AS (SELECT t.contest_id,SUM(t.admin_unread_count)::bigint AS unread_clarifications FROM contest_clarification_thread t JOIN active a ON a.id=t.contest_id GROUP BY t.contest_id)
         SELECT a.id AS contest_id,a.title,a.end_time,GREATEST(EXTRACT(EPOCH FROM (a.end_time-NOW()))::bigint,0) AS remaining_secs,
         COALESCE(p.pending_submissions,0)::bigint AS pending_submissions,COALESCE(u.unread_clarifications,0)::bigint AS unread_clarifications
         FROM active a LEFT JOIN pending p ON p.contest_id=a.id LEFT JOIN unread u ON u.contest_id=a.id ORDER BY a.end_time ASC,a.id ASC"
    ).fetch_all(pool).await.map_err(AppError::internal)
}
