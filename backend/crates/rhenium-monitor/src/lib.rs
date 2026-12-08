use axum::extract::FromRef;
use axum::routing::get;
use axum::Router;
use rhenium_core::{ApiResponse, AppResult};
use rhenium_infra::cache::CacheClient;
use rhenium_infra::db::PgPool;

pub fn admin_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
{
    Router::new().route("/ping", get(ping_monitor))
}

#[utoipa::path(
    get,
    path = "/api/admin/monitor/ping",
    tag = "monitor",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    responses(
        (status = 200, description = "Monitor module health check", body = ApiResponse<String>)
    )
)]
pub async fn ping_monitor() -> AppResult<ApiResponse<String>> {
    Ok(ApiResponse::ok("rhenium-monitor ready".to_owned()))
}
