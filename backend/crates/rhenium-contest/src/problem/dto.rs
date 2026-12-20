use rhenium_core::{ProblemId, ProblemUserStatus};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::contest::ContestLanguageDto;

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ContestProblemProgress {
    Accepted,
    Attempted,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContestProblemDto {
    pub problem_id: ProblemId,
    pub display_seq: i32,
    pub title: String,
    pub time_limit_ms: i32,
    pub memory_limit_mb: i32,
    pub stack_limit_mb: i32,
    pub submission_count: i64,
    pub ac_count: i64,
    pub progress: Option<ContestProblemProgress>,
    pub user_status: Option<ProblemUserStatus>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ContestProblemExample {
    pub input: String,
    pub output: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContestProblemDetailDto {
    pub problem_id: ProblemId,
    pub display_seq: i32,
    pub title: String,
    pub description: Option<String>,
    pub input_desc: Option<String>,
    pub output_desc: Option<String>,
    pub examples: Vec<ContestProblemExample>,
    pub hint: Option<String>,
    pub time_limit_ms: i32,
    pub memory_limit_mb: i32,
    pub stack_limit_mb: i32,
    pub languages: Vec<ContestLanguageDto>,
}
