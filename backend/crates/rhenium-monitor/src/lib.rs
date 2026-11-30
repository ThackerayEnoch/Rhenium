use axum::routing::get;
use axum::Router;
use rhenium_core::{ApiResponse, AppResult};
use rhenium_infra::cache::CacheClient;

pub fn admin_routes() -> Router<CacheClient> {
    Router::new().route("/ping", get(ping_monitor))
}

#[utoipa::path(
    get,
    path = "/api/admin/monitor/ping",
    tag = "monitor",
    responses(
        (status = 200, description = "Monitor module health check", body = ApiResponse<String>)
    )
)]
pub async fn ping_monitor() -> AppResult<ApiResponse<String>> {
    Ok(ApiResponse::ok("rhenium-monitor ready".to_owned()))
}
