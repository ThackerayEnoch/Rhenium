mod checker_compile;
mod fixed_initial_password;
mod http;
mod legacy_hustoj;
mod openapi;
mod routing;

#[cfg(test)]
mod router_tests;

use std::time::Duration;
mod revocation_sweep;

use axum::extract::FromRef;
use axum::Json;
use checker_compile::JudgerCompileClient;
use rhenium_auth::{LoginGuard, PasswordPolicyConfig, SessionConfig, SessionStore};
use rhenium_core::{ApiResponse, AppResult};
use rhenium_infra::{
    cache::CacheClient,
    config::{ApiConfig, SubmissionConfig},
    db::{self, PgPool},
    error_log::SystemErrorLogger,
    metrics::ApiMetrics,
    mq::MqClient,
    storage::StoragePaths,
};
use rhenium_monitor::MonitorRuntime;
use rhenium_user::admin::import::FixedInitialPassword;
use routing::build_router;
#[cfg(test)]
use routing::{assemble_five_tier_router, assemble_four_tier_router, RouteTiers};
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

    let config = ApiConfig::load_from_env()?;
    let legacy_hustoj = legacy_hustoj::load(&config.http)?;
    if config.judger_internal_token.is_none() {
        tracing::warn!(
            config_key = "JUDGER_INTERNAL_TOKEN",
            "judger internal token is not configured; checker compile requests remain fail-closed"
        );
    }
    let storage = StoragePaths::with_config(&config.storage)?;
    let storage_for_init = storage.clone();
    tokio::task::spawn_blocking(move || storage_for_init.ensure_base_dirs())
        .await
        .map_err(rhenium_core::AppError::internal)??;
    let (pool, cache, mq) = connect_dependencies(&config).await?;
    if let Some(bootstrap) = &config.bootstrap_admin {
        match rhenium_user::bootstrap_sysadmin(
            &pool,
            config.auth.password,
            &bootstrap.username,
            &bootstrap.password,
        )
        .await?
        {
            rhenium_user::BootstrapAdminOutcome::Created { user_id, username } => {
                tracing::info!(user_id = user_id.get(), %username, outcome = "created", "bootstrap sysadmin complete");
            }
            rhenium_user::BootstrapAdminOutcome::SkippedExistingSysadmin => {
                tracing::info!(
                    outcome = "skipped_existing_sysadmin",
                    "bootstrap sysadmin complete"
                );
            }
        }
    }
    let (error_logger, error_log_worker) = SystemErrorLogger::spawn(pool.clone());
    let app_state = AppState {
        pool: pool.clone(),
        cache: cache.clone(),
        session_config: config.auth.session,
        sessions: SessionStore::with_config(cache.clone(), config.auth.session)?
            .with_epoch_pool(pool.clone()),
        login_guard: LoginGuard::with_config(cache.clone(), config.auth.login_guard)?,
        password_policy: config.auth.password,
        fixed_initial_password: fixed_initial_password::load(config.auth.password),
        mq: mq.clone(),
        submission: config.submission,
        monitor_runtime: MonitorRuntime::new(vec![config.judger_internal_url.clone()])?,
        judger_compile: JudgerCompileClient::new(
            &config.judger_internal_url,
            config.judger_internal_token,
        )?,
        metrics: ApiMetrics::new(),
        judger_internal_url: config.judger_internal_url,
        storage,
        error_logger: error_logger.clone(),
    };

    let sweep_sessions = app_state.sessions.clone();
    let app = build_router(app_state, &config.http, legacy_hustoj)?;

    let listener = tokio::net::TcpListener::bind(&config.bind_addr).await?;
    let (judge_shutdown_tx, judge_shutdown_rx) = tokio::sync::watch::channel(false);
    let (revocation_shutdown_tx, revocation_shutdown_rx) = tokio::sync::watch::channel(false);
    let mut revocation_sweep = revocation_sweep::spawn(
        pool.clone(),
        cache.clone(),
        sweep_sessions,
        revocation_shutdown_rx,
    );
    let mut judge_consumer = rhenium_submission::spawn_judge_result_consumer(
        pool.clone(),
        cache.clone(),
        mq.clone(),
        error_logger.clone(),
        judge_shutdown_rx,
    );
    tracing::info!(addr = %config.bind_addr, "rhenium-api listening");
    let serve_result = axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await;

    let _ = judge_shutdown_tx.send(true);
    let _ = revocation_shutdown_tx.send(true);
    let shutdown_timeout = Duration::from_secs(5);
    match tokio::time::timeout(shutdown_timeout, &mut judge_consumer).await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => tracing::warn!(%error, "Judge result consumer exited unexpectedly"),
        Err(_) => {
            tracing::warn!(
                ?shutdown_timeout,
                "Timed out draining judge result consumer"
            );
            judge_consumer.abort();
            let _ = judge_consumer.await;
        }
    }
    if tokio::time::timeout(shutdown_timeout, &mut revocation_sweep)
        .await
        .is_err()
    {
        revocation_sweep.abort();
    }
    drop(error_logger);
    error_log_worker.shutdown(shutdown_timeout).await;
    pool.close().await;
    serve_result?;
    Ok(())
}

#[derive(Clone)]
struct AppState {
    pool: PgPool,
    cache: CacheClient,
    sessions: SessionStore,
    session_config: SessionConfig,
    login_guard: LoginGuard,
    password_policy: PasswordPolicyConfig,
    fixed_initial_password: FixedInitialPassword,
    mq: MqClient,
    submission: SubmissionConfig,
    judger_internal_url: String,
    storage: StoragePaths,
    error_logger: SystemErrorLogger,
    metrics: ApiMetrics,
    monitor_runtime: MonitorRuntime,
    judger_compile: JudgerCompileClient,
}

impl FromRef<AppState> for JudgerCompileClient {
    fn from_ref(state: &AppState) -> Self {
        state.judger_compile.clone()
    }
}

impl FromRef<AppState> for ApiMetrics {
    fn from_ref(state: &AppState) -> Self {
        state.metrics.clone()
    }
}

impl FromRef<AppState> for MonitorRuntime {
    fn from_ref(state: &AppState) -> Self {
        state.monitor_runtime.clone()
    }
}

impl FromRef<AppState> for CacheClient {
    fn from_ref(state: &AppState) -> Self {
        state.cache.clone()
    }
}

impl FromRef<AppState> for LoginGuard {
    fn from_ref(state: &AppState) -> Self {
        state.login_guard.clone()
    }
}

impl FromRef<AppState> for PasswordPolicyConfig {
    fn from_ref(state: &AppState) -> Self {
        state.password_policy
    }
}

impl FromRef<AppState> for SessionConfig {
    fn from_ref(state: &AppState) -> Self {
        state.session_config
    }
}

impl FromRef<AppState> for SessionStore {
    fn from_ref(state: &AppState) -> Self {
        state.sessions.clone()
    }
}

impl FromRef<AppState> for PgPool {
    fn from_ref(state: &AppState) -> Self {
        state.pool.clone()
    }
}

impl FromRef<AppState> for MqClient {
    fn from_ref(state: &AppState) -> Self {
        state.mq.clone()
    }
}

impl FromRef<AppState> for SubmissionConfig {
    fn from_ref(state: &AppState) -> Self {
        state.submission.clone()
    }
}

impl FromRef<AppState> for String {
    fn from_ref(state: &AppState) -> Self {
        state.judger_internal_url.clone()
    }
}

impl FromRef<AppState> for StoragePaths {
    fn from_ref(state: &AppState) -> Self {
        state.storage.clone()
    }
}

impl FromRef<AppState> for SystemErrorLogger {
    fn from_ref(state: &AppState) -> Self {
        state.error_logger.clone()
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(error) = tokio::signal::ctrl_c().await {
            tracing::error!(%error, "failed to listen for Ctrl-C");
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(error) => tracing::error!(%error, "failed to listen for SIGTERM"),
        }
    };

    #[cfg(unix)]
    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }

    #[cfg(not(unix))]
    ctrl_c.await;

    tracing::info!("shutdown signal received");
}

async fn connect_dependencies(config: &ApiConfig) -> AppResult<(PgPool, CacheClient, MqClient)> {
    assemble_dependencies(
        async {
            let pool = config.postgres.connect().await?;
            db::ping(&pool).await?;
            Ok(pool)
        },
        connect_redis(&config.redis_url, config.cache),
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

async fn connect_redis(
    url: &str,
    cache_config: rhenium_infra::config::CacheConfig,
) -> AppResult<CacheClient> {
    let client = redis::Client::open(url).map_err(rhenium_core::AppError::internal)?;
    let conn_mgr = redis::aio::ConnectionManager::new(client)
        .await
        .map_err(rhenium_core::AppError::internal)?;
    let cache = CacheClient::new_with_config(conn_mgr, cache_config);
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

    #[test]
    fn app_state_provides_all_required_substates() {
        fn assert_from_ref<T: FromRef<AppState>>() {}

        assert_from_ref::<CacheClient>();
        assert_from_ref::<SessionStore>();
        assert_from_ref::<SessionConfig>();
        assert_from_ref::<PgPool>();
        assert_from_ref::<MqClient>();
        assert_from_ref::<SubmissionConfig>();
        assert_from_ref::<LoginGuard>();
        assert_from_ref::<PasswordPolicyConfig>();
        assert_from_ref::<String>();
        assert_from_ref::<StoragePaths>();
        assert_from_ref::<SystemErrorLogger>();
        assert_from_ref::<ApiMetrics>();
        assert_from_ref::<MonitorRuntime>();
    }
}
