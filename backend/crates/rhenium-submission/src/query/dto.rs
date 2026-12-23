use rhenium_core::{
    ContestId, CursorPageQuery, JudgeStatus, ProblemId, SubmissionId, UserId, UtcDateTime,
};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SubmissionListQuery {
    #[param(minimum = 1)]
    pub cursor: Option<i64>,
    #[param(minimum = 10, maximum = 50, default = 20)]
    pub size: Option<u32>,
    pub problem_id: Option<ProblemId>,
    pub contest_id: Option<ContestId>,
    pub user_id: Option<UserId>,
    pub mine: Option<bool>,
    pub language_id: Option<i64>,
    pub status: Option<JudgeStatus>,
}

impl SubmissionListQuery {
    pub(crate) fn pagination(&self) -> CursorPageQuery {
        CursorPageQuery {
            cursor: self.cursor,
            size: self.size.unwrap_or(CursorPageQuery::default().size),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SubmissionListItemDto {
    pub submit_id: SubmissionId,
    pub problem_id: ProblemId,
    pub problem_display_id: Option<String>,
    pub problem_title: String,
    pub user_id: UserId,
    pub username: String,
    pub nickname: String,
    pub contest_id: Option<ContestId>,
    pub language_id: i64,
    pub language_name: String,
    pub status: JudgeStatus,
    pub code_bytes: i32,
    pub time_ms: i32,
    pub memory_kb: i32,
    pub created_at: UtcDateTime,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SubmissionCaseDto {
    pub case_id: i64,
    pub seq: i32,
    pub status: JudgeStatus,
    pub time_ms: i32,
    pub memory_kb: i32,
    pub checker_message: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SubmissionDetailDto {
    #[serde(flatten)]
    pub submission: SubmissionListItemDto,
    pub can_view_code: bool,
    pub can_view_cases: bool,
    pub can_view_error: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cases: Option<Vec<SubmissionCaseDto>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SubmissionStatusDto {
    pub submit_id: SubmissionId,
    pub status: JudgeStatus,
    pub completed_cases: Option<i32>,
    pub passed_cases: Option<i32>,
    pub total_cases: Option<i32>,
    pub time_ms: Option<i32>,
    pub memory_kb: Option<i32>,
    pub judger_node: Option<String>,
    pub queue_ahead: Option<u64>,
    pub updated_at: i64,
}
