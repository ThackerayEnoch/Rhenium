use super::{checker_compile, health, http, openapi_json, AppState};
use axum::{
    extract::{Request, State},
    middleware,
    middleware::Next,
    response::{IntoResponse, Response},
    routing::{get, post},
    Extension, Router,
};
use rhenium_auth::{
    optional_auth_middleware, perm, require_auth_middleware, require_permission_middleware,
    SessionStore,
};
use rhenium_core::AppResult;
use rhenium_infra::{config::HttpConfig, db::PgPool};

async fn submission_feature_gate(
    State(pool): State<PgPool>,
    request: Request,
    next: Next,
) -> Response {
    if let Err(error) =
        rhenium_user::config::require_feature(&pool, rhenium_user::config::Feature::Submission)
            .await
    {
        return error.into_response();
    }
    next.run(request).await
}

pub(super) fn build_router(
    app_state: AppState,
    http_config: &HttpConfig,
    legacy_hustoj: rhenium_user::legacy_hustoj::LegacyHustoj,
) -> AppResult<Router> {
    let governance = http::HttpGovernance::from_config(
        http_config,
        app_state.error_logger.clone(),
        app_state.metrics.clone(),
    )?;
    let sessions = app_state.sessions.clone();
    let submissions =
        rhenium_submission::submission_authenticated_routes::<AppState>().route_layer(
            middleware::from_fn_with_state(app_state.pool.clone(), submission_feature_gate),
        );
    let tiers = RouteTiers {
        public: Router::new()
            .route("/health", get(health))
            .merge(
                Router::new()
                    .route(
                        "/api/auth/login/legacy",
                        post(rhenium_user::legacy_hustoj::login_legacy),
                    )
                    .layer(Extension(legacy_hustoj)),
            )
            .nest("/api/auth", rhenium_user::auth_public_routes::<AppState>()),
        optional_auth: None,
        authenticated: Router::new()
            .route("/api/auth/keepalive", get(rhenium_user::auth::keepalive))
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
            .nest(
                "/api/admin",
                rhenium_user::admin_routes::<AppState>()
                    .layer(Extension(app_state.fixed_initial_password.clone())),
            )
            .nest("/api/admin", rhenium_problem::admin_routes::<AppState>())
            .nest("/api/admin", checker_compile::admin_routes::<AppState>())
            .nest("/api", submissions)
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

pub(super) struct RouteTiers<S> {
    pub(super) public: Router<S>,
    pub(super) optional_auth: Option<Router<S>>,
    pub(super) authenticated: Router<S>,
    pub(super) authenticated_uploads: Option<Router<S>>,
    pub(super) authenticated_testcase_uploads: Option<Router<S>>,
    pub(super) admin_monitor: Router<S>,
}

#[cfg(test)]
pub(super) fn assemble_four_tier_router<S>(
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

pub(super) fn assemble_five_tier_router<S>(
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
