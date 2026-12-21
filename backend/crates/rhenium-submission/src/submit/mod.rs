mod dto;
mod service;
mod task;

use axum::{extract::State, Json};
use rhenium_auth::CurrentUser;
use rhenium_core::{ApiResponse, AppResult, RequestContext};
use rhenium_infra::{
    cache::CacheClient, config::SubmissionConfig, error_log::SystemErrorLogger, mq::MqClient,
};
use sqlx::PgPool;

pub use dto::{SubmitRequest, SubmitResponse};
pub use service::{
    check_contest_submission, check_language, check_practice_submission, validate_code,
};
pub(crate) use service::{dispatch, DispatchServices};
pub(crate) use task::{load_cases, TaskMetadata};

#[utoipa::path(
    post, path = "/api/submissions", tag = "submission",
    security(("bearer_auth" = []), ("cookie_auth" = [])), request_body = SubmitRequest,
    responses(
        (status = 200, description = "Submission queued", body = ApiResponse<SubmitResponse>),
        (status = 400, description = "Invalid code or unsupported language"),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Problem or contest submission forbidden, or submissions disabled (FEATURE_DISABLED with feature=submission)"),
        (status = 404, description = "Problem, contest or enabled testcase missing"),
        (status = 429, description = "Submission rate limit exceeded"),
        (status = 500, description = "Internal error"),
        (status = 503, description = "Submission policy unavailable or judge task dispatch failed")
    )
)]
pub async fn create_submission(
    CurrentUser(actor): CurrentUser,
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    State(mq): State<MqClient>,
    State(errors): State<SystemErrorLogger>,
    submission_context: (State<SubmissionConfig>, RequestContext),
    Json(input): Json<SubmitRequest>,
) -> AppResult<ApiResponse<SubmitResponse>> {
    let (State(config), context) = submission_context;
    let services = DispatchServices {
        pool: &pool,
        cache: &cache,
        mq: &mq,
        errors: &errors,
    };
    Ok(ApiResponse::ok(
        service::submit(&services, config, &actor, &context, input).await?,
    ))
}
