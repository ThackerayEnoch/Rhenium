mod dto;
mod recalc;
mod service;

use axum::{extract::State, Json};
use rhenium_auth::CurrentUser;
use rhenium_core::{ApiResponse, AppResult, RequestContext};
use rhenium_infra::{cache::CacheClient, error_log::SystemErrorLogger, mq::MqClient};
use sqlx::PgPool;

use crate::submit::DispatchServices;
pub use dto::{RejudgeRequest, RejudgeResponse, RejudgeScope};

#[utoipa::path(
    post, path = "/api/admin/rejudge", tag = "submission",
    security(("bearer_auth" = []), ("cookie_auth" = [])), request_body = RejudgeScope,
    responses(
        (status = 200, description = "Rejudge dispatch outcome, with zero counts when an authorized batch matches no submissions", body = ApiResponse<RejudgeResponse>),
        (status = 400, description = "Invalid scope, batch too large, or submission language no longer exists"),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Rejudge permission or scope access denied"),
        (status = 404, description = "Submission, scope resource or enabled testcase missing"),
        (status = 500, description = "Internal error")
    )
)]
pub async fn rejudge_submissions(
    CurrentUser(actor): CurrentUser,
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
    State(mq): State<MqClient>,
    State(errors): State<SystemErrorLogger>,
    context: RequestContext,
    Json(input): Json<RejudgeRequest>,
) -> AppResult<ApiResponse<RejudgeResponse>> {
    let services = DispatchServices {
        pool: &pool,
        cache: &cache,
        mq: &mq,
        errors: &errors,
    };
    Ok(ApiResponse::ok(
        service::rejudge(&services, &actor, &context, input).await?,
    ))
}
