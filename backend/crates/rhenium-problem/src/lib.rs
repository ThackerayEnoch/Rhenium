use axum::extract::FromRef;
use axum::routing::get;
use axum::Router;
use rhenium_core::{ApiResponse, AppResult, ProblemId};
use rhenium_infra::cache::CacheClient;
use rhenium_infra::db::PgPool;
use rhenium_infra::storage::StoragePaths;
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use utoipa::ToSchema;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
#[ts(export)]
pub struct ProblemSummaryDto {
    pub id: ProblemId,
    pub title: String,
    pub judge_version: i64,
}

pub fn public_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
    StoragePaths: FromRef<S>,
{
    Router::new().route("/ping", get(ping_problem))
}

#[utoipa::path(
    get,
    path = "/api/problem/ping",
    tag = "problem",
    responses(
        (status = 200, description = "Problem module health check", body = ApiResponse<String>)
    )
)]
pub async fn ping_problem() -> AppResult<ApiResponse<String>> {
    Ok(ApiResponse::ok("rhenium-problem ready".to_owned()))
}
