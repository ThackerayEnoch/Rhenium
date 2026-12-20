mod checker_compile;
mod http;
mod openapi;

#[cfg(test)]
mod router_tests;

use std::time::Duration;
mod revocation_sweep;

use axum::extract::FromRef;
use axum::middleware;
use axum::routing::get;
use axum::{Json, Router};
use checker_compile::JudgerCompileClient;
use rhenium_auth::{
    optional_auth_middleware, perm, require_auth_middleware, require_permission_middleware,
    LoginGuard, PasswordPolicyConfig, SessionConfig, SessionStore,
};
use rhenium_core::{ApiResponse, AppResult};
use rhenium_infra::{
    cache::CacheClient,
    config::{ApiConfig, HttpConfig, SubmissionConfig},
    db::{self, PgPool},
    error_log::SystemErrorLogger,
    metrics::ApiMetrics,
    mq::MqClient,
    storage::StoragePaths,
};
use rhenium_monitor::MonitorRuntime;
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
    let app = build_router(app_state, &config.http)?;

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

fn build_router(app_state: AppState, http_config: &HttpConfig) -> AppResult<Router> {
    let governance = http::HttpGovernance::from_config(
        http_config,
        app_state.error_logger.clone(),
        app_state.metrics.clone(),
    )?;
    let sessions = app_state.sessions.clone();
    let tiers = RouteTiers {
        public: Router::new()
            .route("/health", get(health))
            .nest("/api/auth", rhenium_user::auth_public_routes::<AppState>()),
        optional_auth: None,
        authenticated: Router::new()
            .route("/api-docs/openapi.json", get(openapi_json))
            .nest("/api/users", rhenium_user::user_public_routes::<AppState>())
            .nest("/api", rhenium_problem::public_routes::<AppState>())
            .nest("/api", rhenium_user::notice_public_routes::<AppState>())
            .nest("/api", rhenium_user::system_public_routes::<AppState>())
            .nest("/api", rhenium_user::upload_public_routes::<AppState>())
            .nest("/api", rhenium_user::issue_optional_routes::<AppState>())
            .nest(
                "/api",
                rhenium_problem::problem_optional_routes::<AppState>(),
            )
            .nest(
                "/api",
                rhenium_contest::contest_optional_routes::<AppState>(),
            )
            .nest(
                "/api",
                rhenium_submission::submission_optional_routes::<AppState>(),
            )
            .nest(
                "/api/users",
                rhenium_user::user_authenticated_routes::<AppState>(),
            )
            .nest("/api/admin", rhenium_user::admin_routes::<AppState>())
            .nest("/api/admin", rhenium_problem::admin_routes::<AppState>())
            .nest("/api/admin", checker_compile::admin_routes::<AppState>())
            .nest(
                "/api",
                rhenium_submission::submission_authenticated_routes::<AppState>(),
            )
            .nest("/api/admin", rhenium_submission::admin_routes::<AppState>())
            .nest(
                "/api",
                rhenium_user::issue_authenticated_routes::<AppState>(),
            )
            .nest(
                "/api",
                rhenium_contest::contest_authenticated_routes::<AppState>(),
            )
            .nest("/api/admin", rhenium_contest::admin_routes::<AppState>()),
        authenticated_uploads: Some(
            Router::new().nest(
                "/api",
                rhenium_user::upload_authenticated_routes::<AppState>()
                    .merge(rhenium_problem::upload_authenticated_routes::<AppState>())
                    .merge(rhenium_contest::upload_authenticated_routes::<AppState>()),
            ),
        ),
        authenticated_testcase_uploads: Some(Router::new().nest(
            "/api",
            rhenium_problem::testcase_upload_routes::<AppState>(),
        )),
        admin_monitor: Router::new().nest(
            "/api/admin/monitor",
            rhenium_monitor::admin_routes::<AppState>(),
        ),
    };
    let upload_max_body_bytes = app_state
        .storage
        .max_image_bytes()
        .saturating_add(256 * 1024);
    let testcase_upload_max_body_bytes = app_state
        .storage
        .max_testcase_archive_bytes()
        .saturating_add(256 * 1024);
    Ok(assemble_five_tier_router(
        app_state,
        sessions,
        tiers,
        governance,
        upload_max_body_bytes,
        testcase_upload_max_body_bytes,
    ))
}

struct RouteTiers<S> {
    public: Router<S>,
    optional_auth: Option<Router<S>>,
    authenticated: Router<S>,
    authenticated_uploads: Option<Router<S>>,
    authenticated_testcase_uploads: Option<Router<S>>,
    admin_monitor: Router<S>,
}

#[cfg(test)]
fn assemble_four_tier_router<S>(
    state: S,
    sessions: SessionStore,
    tiers: RouteTiers<S>,
    governance: http::HttpGovernance,
    upload_max_body_bytes: usize,
) -> Router
where
    S: Clone + Send + Sync + 'static,
{
    assemble_five_tier_router(
        state,
        sessions,
        tiers,
        governance,
        upload_max_body_bytes,
        upload_max_body_bytes,
    )
}

fn assemble_five_tier_router<S>(
    state: S,
    sessions: SessionStore,
    tiers: RouteTiers<S>,
    governance: http::HttpGovernance,
    upload_max_body_bytes: usize,
    testcase_upload_max_body_bytes: usize,
) -> Router
where
    S: Clone + Send + Sync + 'static,
{
    let http_limit = governance.max_body_bytes();
    let public_routes = with_body_limit(tiers.public, http_limit);
    let optional_auth_routes = tiers.optional_auth.map_or_else(Router::new, |router| {
        let router = with_body_limit(router, http_limit);
        if router.has_routes() {
            router.route_layer(middleware::from_fn_with_state(
                sessions.clone(),
                optional_auth_middleware,
            ))
        } else {
            router
        }
    });
    let authenticated = with_body_limit(tiers.authenticated, http_limit);
    let authenticated_routes = if authenticated.has_routes() {
        authenticated.route_layer(middleware::from_fn_with_state(
            sessions.clone(),
            require_auth_middleware,
        ))
    } else {
        authenticated
    };
    let authenticated_uploads = tiers
        .authenticated_uploads
        .map_or_else(Router::new, |router| {
            if router.has_routes() {
                with_body_limit(router, upload_max_body_bytes).route_layer(
                    middleware::from_fn_with_state(sessions.clone(), require_auth_middleware),
                )
            } else {
                router
            }
        });
    let authenticated_testcase_uploads =
        tiers
            .authenticated_testcase_uploads
            .map_or_else(Router::new, |router| {
                if router.has_routes() {
                    with_body_limit(router, testcase_upload_max_body_bytes).route_layer(
                        middleware::from_fn_with_state(sessions.clone(), require_auth_middleware),
                    )
                } else {
                    router
                }
            });
    let admin_monitor = with_body_limit(tiers.admin_monitor, http_limit);
    let admin_routes = if admin_monitor.has_routes() {
        admin_monitor
            .route_layer(middleware::from_fn_with_state(
                perm::MONITOR_VIEW,
                require_permission_middleware,
            ))
            .route_layer(middleware::from_fn_with_state(
                sessions,
                require_auth_middleware,
            ))
    } else {
        admin_monitor
    };
    let router = Router::new()
        .merge(public_routes)
        .merge(optional_auth_routes)
        .merge(authenticated_routes)
        .merge(authenticated_uploads)
        .merge(authenticated_testcase_uploads)
        .merge(admin_routes)
        .with_state(state);
    http::apply_http_governance_without_body_limit(router, governance)
}

fn with_body_limit<S>(router: Router<S>, max_body_bytes: usize) -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    router
        .layer(axum::extract::DefaultBodyLimit::max(max_body_bytes))
        .layer(tower_http::limit::RequestBodyLimitLayer::new(
            max_body_bytes,
        ))
}

#[derive(Clone)]
struct AppState {
    pool: PgPool,
    cache: CacheClient,
    sessions: SessionStore,
    session_config: SessionConfig,
    login_guard: LoginGuard,
    password_policy: PasswordPolicyConfig,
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
