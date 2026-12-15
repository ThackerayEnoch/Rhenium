use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct MonitorOverviewDto {
    pub summary: OverviewSummary,
    pub today_verdicts: VerdictCounts,
    pub today_languages: Vec<LanguageSubmissionCountDto>,
    pub hourly_trend: Vec<HourlySubmissionTrendDto>,
    pub active_contests: Vec<ActiveContestDto>,
}
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct OverviewSummary {
    pub total_users: i64,
    pub online_users: u64,
    pub total_problems: i64,
    pub public_problems: i64,
    pub active_contest_count: i64,
    pub today_submissions: i64,
    pub today_accepted: i64,
    pub total_submissions: i64,
    pub total_accepted: i64,
    pub stuck_count: i64,
    pub unresolved_error_count: i64,
    pub pending_queue_length: Option<u32>,
    pub online_judgers: u32,
    pub total_judgers: u32,
}
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, Default, sqlx::FromRow)]
pub struct VerdictCounts {
    pub accepted: i64,
    pub wrong_answer: i64,
    pub time_limit_exceeded: i64,
    pub memory_limit_exceeded: i64,
    pub runtime_error: i64,
    pub compile_error: i64,
    pub presentation_error: i64,
    pub system_error: i64,
    pub submitted_failed: i64,
    pub cancelled: i64,
    pub pending: i64,
    pub compiling: i64,
    pub judging: i64,
}
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, sqlx::FromRow)]
pub struct LanguageSubmissionCountDto {
    pub language_id: i64,
    pub language_name: String,
    pub submission_count: i64,
    pub accepted_count: i64,
}
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, sqlx::FromRow)]
pub struct HourlySubmissionTrendDto {
    #[serde(with = "time::serde::rfc3339")]
    pub hour_start: OffsetDateTime,
    pub submissions: i64,
    pub accepted: i64,
    pub system_errors: i64,
}
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, sqlx::FromRow)]
pub struct ActiveContestDto {
    pub contest_id: rhenium_core::ContestId,
    pub title: String,
    #[serde(with = "time::serde::rfc3339")]
    pub end_time: OffsetDateTime,
    pub remaining_secs: i64,
    pub pending_submissions: i64,
    pub unread_clarifications: i64,
}
