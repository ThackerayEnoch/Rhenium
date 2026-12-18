mod dto;
mod service;

pub use dto::LanguageDto;

use axum::{
    extract::{FromRef, State},
    routing::get,
    Json, Router,
};
use rhenium_core::{ApiResponse, AppResult};
use rhenium_infra::{cache::CacheClient, db::PgPool};

pub(crate) fn routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
{
    Router::new().route("/languages", get(list))
}

#[utoipa::path(get, operation_id = "language_list", path = "/api/languages", tag = "problem", security(("bearer_auth" = []), ("cookie_auth" = [])), responses((status = 200, body = ApiResponse<Vec<dto::LanguageDto>>)))]
pub async fn list(
    State(pool): State<PgPool>,
    State(cache): State<CacheClient>,
) -> AppResult<Json<ApiResponse<Vec<dto::LanguageDto>>>> {
    Ok(Json(ApiResponse::ok(service::list(pool, cache).await?)))
}
