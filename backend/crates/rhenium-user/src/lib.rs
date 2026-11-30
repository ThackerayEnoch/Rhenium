use axum::routing::get;
use axum::Router;
use rhenium_core::{ApiResponse, AppResult, UserId};
use rhenium_infra::cache::CacheClient;
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use utoipa::ToSchema;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct UserProfileDto {
    pub id: UserId,
    pub username: String,
    pub nickname: Option<String>,
}

pub fn public_routes() -> Router<CacheClient> {
    Router::new().route("/ping", get(ping_user))
}

#[utoipa::path(
    get,
    path = "/api/user/ping",
    tag = "user",
    responses(
        (status = 200, description = "User module health check", body = ApiResponse<String>)
    )
)]
pub async fn ping_user() -> AppResult<ApiResponse<String>> {
    Ok(ApiResponse::ok("rhenium-user ready".to_owned()))
}
