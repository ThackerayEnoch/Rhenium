use axum::routing::get;
use axum::Router;
use rhenium_core::{ApiResponse, AppResult};
use rhenium_infra::cache::CacheClient;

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
