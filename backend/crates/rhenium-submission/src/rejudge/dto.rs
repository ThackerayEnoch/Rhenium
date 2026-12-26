use rhenium_core::{ContestId, ProblemId, SubmissionId};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Deserialize, Serialize, ToSchema)]
#[serde(tag = "scope", rename_all = "snake_case")]
pub enum RejudgeScope {
    Submission {
        submit_id: SubmissionId,
    },
    Problem {
        problem_id: ProblemId,
        #[serde(default)]
        include_contest: bool,
    },
    Contest {
        contest_id: ContestId,
    },
    ContestProblem {
        contest_id: ContestId,
        problem_id: ProblemId,
    },
    Stuck {
        #[serde(default)]
        threshold_secs: Option<i64>,
    },
}

pub type RejudgeRequest = RejudgeScope;

#[derive(Debug, Serialize, ToSchema)]
pub struct RejudgeResponse {
    pub total_count: usize,
    pub failed_count: usize,
}
