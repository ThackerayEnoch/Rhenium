use axum::{extract::FromRef, routing::get, Router};
use moka::future::Cache;
use reqwest::Client;
use rhenium_auth::{perm, CurrentUser, PolicyGuard, SessionStore};
use rhenium_core::{ApiResponse, AppError, AppResult};
use rhenium_infra::{
    cache::CacheClient, db::PgPool, metrics::ApiMetrics, mq::MqClient, storage::StoragePaths,
};
use std::sync::Arc;
use std::time::Duration;

pub mod errors;
pub mod operation_logs;
pub mod overview;
pub mod stuck;
pub mod system;

#[derive(Clone)]
pub struct MonitorRuntime {
    pub judger_urls: Vec<String>,
    pub http: Client,
    pub system_cache: Cache<(), system::dto::SystemHealthDto>,
    pub(crate) overview_cache: Cache<(i16, i32), overview::service::LocalOverview>,
    pub storage_cache: Cache<(), system::dto::StorageHealthDto>,
    pub(crate) probe_permits: Arc<tokio::sync::Semaphore>,
}

impl MonitorRuntime {
    pub fn new(judger_urls: Vec<String>) -> AppResult<Self> {
        let http = Client::builder()
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(2))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(AppError::internal)?;
        Ok(Self {
            judger_urls,
            http,
            probe_permits: Arc::new(tokio::sync::Semaphore::new(8)),
            system_cache: Cache::builder()
                .max_capacity(1)
                .time_to_live(Duration::from_secs(5))
                .build(),
            overview_cache: Cache::builder()
                .max_capacity(64)
                .time_to_live(Duration::from_secs(2))
                .build(),
            storage_cache: Cache::builder()
                .max_capacity(1)
                .time_to_live(Duration::from_secs(30))
                .build(),
        })
    }
}

pub fn admin_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    PgPool: FromRef<S>,
    CacheClient: FromRef<S>,
    MqClient: FromRef<S>,
    StoragePaths: FromRef<S>,
    SessionStore: FromRef<S>,
    ApiMetrics: FromRef<S>,
    MonitorRuntime: FromRef<S>,
{
    Router::new()
        .route("/system", get(system::handler::<S>))
        .route("/overview", get(overview::handler::<S>))
        .route("/stuck-submissions", get(stuck::handler::<S>))
        .merge(errors::routes::<S>())
        .route("/operation-logs", get(operation_logs::handler::<S>))
        .route_layer(axum::middleware::from_fn_with_state(
            perm::MONITOR_VIEW,
            rhenium_auth::require_permission_middleware,
        ))
}

pub(crate) fn require_manage(user: &CurrentUser) -> AppResult<()> {
    PolicyGuard::require_permission(&user.0, perm::MONITOR_MANAGE)
}
pub(crate) fn ok<T>(data: T) -> axum::Json<ApiResponse<T>> {
    axum::Json(ApiResponse::ok(data))
}

pub(crate) fn invalid(message: impl Into<String>) -> AppError {
    AppError::biz(rhenium_core::ErrorCode::ValidationFailed, message)
}
