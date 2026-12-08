use axum::extract::FromRef;
use axum::routing::get;
use axum::Router;
use rhenium_core::{ApiResponse, AppResult};
use rhenium_infra::cache::CacheClient;
use rhenium_infra::db::PgPool;
use rhenium_infra::mq::MqClient;

pub fn protected_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
    MqClient: FromRef<S>,
{
    Router::new().route("/ping", get(ping_submission))
}

#[utoipa::path(
    get,
    path = "/api/submission/ping",
    tag = "submission",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    responses(
        (status = 200, description = "Submission module health check", body = ApiResponse<String>)
    )
)]
pub async fn ping_submission() -> AppResult<ApiResponse<String>> {
    Ok(ApiResponse::ok("rhenium-submission ready".to_owned()))
}
