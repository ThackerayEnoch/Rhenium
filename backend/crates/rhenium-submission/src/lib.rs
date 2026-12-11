use axum::extract::FromRef;
use axum::routing::{get, post};
use axum::{middleware, Router};
use rhenium_auth::{perm, require_permission_middleware};
use rhenium_infra::{
    cache::CacheClient, config::SubmissionConfig, error_log::SystemErrorLogger, mq::MqClient,
};
use sqlx::PgPool;

pub mod consumer;
pub mod query;
pub mod rejudge;
pub mod shared;
pub mod submit;

pub use consumer::spawn_judge_result_consumer;
pub use query::{
    list_submissions, submission_detail, submission_status, SubmissionCaseDto, SubmissionDetailDto,
    SubmissionListItemDto, SubmissionListQuery, SubmissionStatusDto,
};
pub use rejudge::{rejudge_submissions, RejudgeRequest, RejudgeResponse, RejudgeScope};
pub use submit::{create_submission, SubmitRequest, SubmitResponse};

pub fn submission_optional_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
{
    Router::new()
        .route("/submissions", get(list_submissions))
        .route("/submissions/{id}", get(submission_detail))
        .route("/submissions/{id}/status", get(submission_status))
}

pub fn submission_authenticated_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
    MqClient: FromRef<S>,
    SubmissionConfig: FromRef<S>,
    SystemErrorLogger: FromRef<S>,
{
    Router::new().route("/submissions", post(create_submission))
}

pub fn admin_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
    MqClient: FromRef<S>,
    SystemErrorLogger: FromRef<S>,
{
    Router::new()
        .route("/rejudge", post(rejudge_submissions))
        .route_layer(middleware::from_fn_with_state(
            perm::JUDGE_REJUDGE,
            require_permission_middleware,
        ))
}
