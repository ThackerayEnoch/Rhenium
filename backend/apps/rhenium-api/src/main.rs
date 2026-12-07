mod openapi;

use axum::middleware;
use axum::routing::get;
use axum::{Extension, Json, Router};
use rhenium_auth::auth_middleware;
use rhenium_core::{ApiResponse, AppResult};
use rhenium_infra::{
    cache::CacheClient,
    config::ApiConfig,
    db::{self, PgPool},
    mq::MqClient,
};
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;
use utoipa::OpenApi;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let config = ApiConfig::from_lookup(|key| std::env::var(key).ok())?;
    let (pool, cache, mq) = connect_dependencies(&config).await?;

    let public_routes = Router::new()
        .route("/health", get(health))
        .route("/api-docs/openapi.json", get(openapi_json))
        .nest("/api/user", rhenium_user::public_routes())
        .nest("/api/problem", rhenium_problem::public_routes())
        .nest("/api/contest", rhenium_contest::public_routes());

    let protected_routes = Router::new()
        .nest("/api/submission", rhenium_submission::protected_routes())
        .nest("/api/admin/monitor", rhenium_monitor::admin_routes())
        .route_layer(middleware::from_fn_with_state(
            cache.clone(),
            auth_middleware,
        ));

    let app = Router::new()
        .merge(public_routes)
        .merge(protected_routes)
        .with_state(cache)
        .layer(Extension(ApiInfrastructure {
            _pool: pool,
            _mq: mq,
        }))
        .layer(TraceLayer::new_for_http());

    let listener = tokio::net::TcpListener::bind(&config.bind_addr).await?;
    tracing::info!(addr = %config.bind_addr, "rhenium-api listening");
    axum::serve(listener, app).await?;
    Ok(())
}

#[derive(Clone)]
struct ApiInfrastructure {
    _pool: PgPool,
    _mq: MqClient,
}

async fn connect_dependencies(config: &ApiConfig) -> AppResult<(PgPool, CacheClient, MqClient)> {
    assemble_dependencies(
        async {
            let pool = config.postgres.connect().await?;
            db::ping(&pool).await?;
            Ok(pool)
        },
        connect_redis(&config.redis_url),
        config.mq.connect(),
    )
    .await
}

async fn assemble_dependencies<P, C, M>(
    postgres: impl std::future::Future<Output = AppResult<P>>,
    redis: impl std::future::Future<Output = AppResult<C>>,
    mq: impl std::future::Future<Output = AppResult<M>>,
) -> AppResult<(P, C, M)> {
    let pool = postgres.await?;
    let cache = redis.await?;
    let mq = mq.await?;
    Ok((pool, cache, mq))
}

async fn connect_redis(url: &str) -> AppResult<CacheClient> {
    let client = redis::Client::open(url).map_err(rhenium_core::AppError::internal)?;
    let conn_mgr = redis::aio::ConnectionManager::new(client)
        .await
        .map_err(rhenium_core::AppError::internal)?;
    let cache = CacheClient::new(conn_mgr);
    cache.ping().await?;
    Ok(cache)
}

async fn health() -> AppResult<ApiResponse<String>> {
    Ok(ApiResponse::ok("healthy".to_owned()))
}

async fn openapi_json() -> Json<utoipa::openapi::OpenApi> {
    Json(openapi::ApiDoc::openapi())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn dependency_assembly_fails_at_each_unavailable_service() {
        let failure = async { Err::<(), _>(rhenium_core::AppError::internal("unavailable")) };
        assert!(
            assemble_dependencies(failure, async { Ok(()) }, async { Ok(()) })
                .await
                .is_err()
        );
        let failure = async { Err::<(), _>(rhenium_core::AppError::internal("unavailable")) };
        assert!(
            assemble_dependencies(async { Ok(()) }, failure, async { Ok(()) })
                .await
                .is_err()
        );
        let failure = async { Err::<(), _>(rhenium_core::AppError::internal("unavailable")) };
        assert!(
            assemble_dependencies(async { Ok(()) }, async { Ok(()) }, failure)
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn health_response_remains_anonymous_and_unchanged() {
        let response = health().await.unwrap();
        assert_eq!(response.message, "success");
        assert_eq!(response.data.as_deref(), Some("healthy"));
        assert_eq!(response.code, rhenium_core::ErrorCode::Ok);
    }
}
