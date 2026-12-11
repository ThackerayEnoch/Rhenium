use rhenium_core::{ContestId, JudgeStatus, ProblemId, SubmissionId};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Deserialize, ToSchema)]
pub struct SubmitRequest {
    pub problem_id: ProblemId,
    pub contest_id: Option<ContestId>,
    #[schema(minimum = 1)]
    pub language_id: i64,
    /// Source code must contain between 1 and 65,536 UTF-8 bytes.
    pub code: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SubmitResponse {
    pub submit_id: SubmissionId,
    pub status: JudgeStatus,
}
