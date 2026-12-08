use axum::extract::FromRef;
use axum::routing::get;
use axum::Router;
use rhenium_core::{ApiResponse, AppResult, ContestId};
use rhenium_infra::cache::CacheClient;
use rhenium_infra::db::PgPool;
use rhenium_infra::storage::StoragePaths;
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use utoipa::ToSchema;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct ContestSummaryDto {
    pub id: ContestId,
    pub title: String,
}

pub fn public_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
    StoragePaths: FromRef<S>,
{
    Router::new().route("/ping", get(ping_contest))
}

#[utoipa::path(
    get,
    path = "/api/contest/ping",
    tag = "contest",
    responses(
        (status = 200, description = "Contest module health check", body = ApiResponse<String>)
    )
)]
pub async fn ping_contest() -> AppResult<ApiResponse<String>> {
    Ok(ApiResponse::ok("rhenium-contest ready".to_owned()))
}
