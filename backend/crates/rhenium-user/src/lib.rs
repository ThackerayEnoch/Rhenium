use axum::extract::FromRef;
use axum::routing::get;
use axum::Router;
use rhenium_core::{ApiResponse, AppResult, UserId};
use rhenium_infra::cache::CacheClient;
use rhenium_infra::db::PgPool;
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

pub fn public_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
{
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

#[cfg(test)]
mod tests {
    use axum::extract::FromRef;
    use axum::Router;
    use rhenium_infra::cache::CacheClient;
    use rhenium_infra::db::PgPool;

    #[derive(Clone)]
    struct MinimalAdapter {
        pool: PgPool,
        cache: CacheClient,
    }

    impl FromRef<MinimalAdapter> for PgPool {
        fn from_ref(state: &MinimalAdapter) -> Self {
            state.pool.clone()
        }
    }

    impl FromRef<MinimalAdapter> for CacheClient {
        fn from_ref(state: &MinimalAdapter) -> Self {
            state.cache.clone()
        }
    }

    fn routes_for_minimal_adapter() -> Router<MinimalAdapter> {
        super::public_routes::<MinimalAdapter>()
    }

    #[test]
    fn route_seam_requires_only_its_declared_substates() {
        let _route_factory: fn() -> Router<MinimalAdapter> = routes_for_minimal_adapter;
    }
}
