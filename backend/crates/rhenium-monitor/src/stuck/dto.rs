use rhenium_core::{ContestId, JudgeStatus, ProblemId, SubmissionId, UserId};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct StuckSubmissionDto {
    pub id: SubmissionId,
    pub problem_id: ProblemId,
    pub problem_display_id: Option<String>,
    pub user_id: UserId,
    pub username: Option<String>,
    pub contest_id: Option<ContestId>,
    pub language_name: Option<String>,
    pub status: JudgeStatus,
    pub judge_version: i64,
    pub judger_node: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
    pub stuck_secs: i64,
}
