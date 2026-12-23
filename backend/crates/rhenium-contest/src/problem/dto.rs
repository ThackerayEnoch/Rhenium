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
    pub judge_mode: String,
    pub creator_username: Option<String>,
    pub creator_nickname: Option<String>,
    pub languages: Vec<ContestLanguageDto>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema, sqlx::FromRow)]
pub struct ContestProblemStatisticsItemDto {
    pub problem_id: ProblemId,
    pub display_seq: i32,
    pub title: String,
    pub submission_count: i64,
    pub ac_count: i64,
    pub wa_count: i64,
    pub tle_count: i64,
    pub mle_count: i64,
    pub re_count: i64,
    pub ce_count: i64,
}
