use axum::routing::get;
use axum::Router;
use rhenium_core::{ApiResponse, AppResult, ContestId, ProblemId, SubmissionId};
use rhenium_infra::cache::CacheClient;
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use utoipa::ToSchema;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct JudgeTaskMessage {
    pub submit_id: SubmissionId,
    pub problem_id: ProblemId,
    pub judge_version: i64,
    pub contest_id: Option<ContestId>,
    /// Effective limits resolved from `COALESCE(contest_problem.*, problem.*)`.
    pub time_limit_ms: i32,
    pub memory_limit_mb: i32,
    pub stack_limit_mb: i32,
}

pub fn protected_routes() -> Router<CacheClient> {
    Router::new().route("/ping", get(ping_submission))
}

#[utoipa::path(
    get,
    path = "/api/submission/ping",
    tag = "submission",
    responses(
        (status = 200, description = "Submission module health check", body = ApiResponse<String>)
    )
)]
pub async fn ping_submission() -> AppResult<ApiResponse<String>> {
    Ok(ApiResponse::ok("rhenium-submission ready".to_owned()))
}
