mod openapi;

use axum::middleware;
use axum::routing::get;
use axum::{Json, Router};
use rhenium_auth::auth_middleware;
use rhenium_core::{ApiResponse, AppResult};
use rhenium_infra::cache::CacheClient;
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

    let redis_url =
        std::env::var("REDIS_URL").unwrap_or_else(|_| "redis://127.0.0.1:6379".to_owned());
    let bind_addr =
        std::env::var("API_BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".to_owned());

    let client = redis::Client::open(redis_url)?;
    let conn_mgr = redis::aio::ConnectionManager::new(client).await?;
    let cache = CacheClient::new(conn_mgr);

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
        .layer(TraceLayer::new_for_http());

    let listener = tokio::net::TcpListener::bind(&bind_addr).await?;
    tracing::info!(addr = %bind_addr, "rhenium-api listening");
    axum::serve(listener, app).await?;
    Ok(())
}

async fn health() -> AppResult<ApiResponse<String>> {
    Ok(ApiResponse::ok("healthy".to_owned()))
}

async fn openapi_json() -> Json<utoipa::openapi::OpenApi> {
    Json(openapi::ApiDoc::openapi())
}
