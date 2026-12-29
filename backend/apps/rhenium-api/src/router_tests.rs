use super::{
    assemble_five_tier_router, assemble_four_tier_router, health, http, openapi, openapi_json,
    RouteTiers,
};
use crate::checker_compile::{self, JudgerCompileClient};
use axum::body::{to_bytes, Body};
use axum::extract::Query;
use axum::http::{header, Request, StatusCode};
use axum::routing::get;
use axum::Router;
use rhenium_auth::{perm, AuthSession, CurrentUser, OptionalUser, SessionStore};
use rhenium_core::{ApiResponse, AppError, ErrorCode, UserId};
use rhenium_infra::config::{HttpConfig, SubmissionConfig};
use rhenium_infra::error_log::{
    spawn_with_sink, SystemErrorLogWorker, SystemErrorLogger, SystemErrorRecord,
};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tower::ServiceExt;
use utoipa::OpenApi;

type HandlerCount = Arc<AtomicUsize>;
type Records = Arc<Mutex<Vec<SystemErrorRecord>>>;

fn assert_schema_refs_resolve(value: &Value, schemas: &serde_json::Map<String, Value>) {
    match value {
        Value::Object(fields) => {
            if let Some(reference) = fields.get("$ref").and_then(Value::as_str) {
                let name = reference
                    .strip_prefix("#/components/schemas/")
                    .expect("local schema reference");
                assert!(
                    schemas.contains_key(name),
                    "dangling OpenAPI ref: {reference}"
                );
            }
            for value in fields.values() {
                assert_schema_refs_resolve(value, schemas);
            }
        }
        Value::Array(items) => {
            for item in items {
                assert_schema_refs_resolve(item, schemas);
            }
        }
        _ => {}
    }
}

fn test_session(user_id: i64, username: &str, roles: &[&str], perms: &[&str]) -> AuthSession {
    AuthSession {
        login_ip: None,
        login_at: None,
        user_id: UserId::new(user_id).expect("positive test user id"),
        username: username.to_owned(),
        roles: roles.iter().map(|value| (*value).to_owned()).collect(),
        perms: perms.iter().map(|value| (*value).to_owned()).collect(),
    }
}

fn governance() -> (
    http::HttpGovernance,
    SystemErrorLogger,
    SystemErrorLogWorker,
    Records,
) {
    governance_with_body_limit(4096)
}

fn governance_with_body_limit(
    max_body_bytes: usize,
) -> (
    http::HttpGovernance,
    SystemErrorLogger,
    SystemErrorLogWorker,
    Records,
) {
    let records = Arc::new(Mutex::new(Vec::new()));
    let sink_records = Arc::clone(&records);
    let (logger, worker) = spawn_with_sink(32, move |record| {
        let sink_records = Arc::clone(&sink_records);
        async move {
            sink_records
                .lock()
                .map_err(|error| error.to_string())?
                .push(record);
            Ok(())
        }
    });
    let config = HttpConfig {
        trust_proxy_headers: false,
        cors_allowed_origins: Vec::new(),
        request_timeout_secs: 2,
        max_body_bytes,
    };
    let governance = http::HttpGovernance::from_config(
        &config,
        logger.clone(),
        rhenium_infra::metrics::ApiMetrics::new(),
    )
    .expect("test HTTP governance configuration");
    (governance, logger, worker, records)
}

fn public_tier() -> Router<()> {
    Router::new()
        .route("/health", get(health))
        .route("/api-docs/openapi.json", get(openapi_json))
        .route("/api/languages", get(|| async { StatusCode::OK }))
}

fn counted_public_tier(counter: HandlerCount) -> Router<()> {
    let health_counter = Arc::clone(&counter);
    let openapi_counter = Arc::clone(&counter);
    let problem_counter = Arc::clone(&counter);
    Router::new()
        .route(
            "/health",
            get(move || {
                let health_counter = Arc::clone(&health_counter);
                async move {
                    health_counter.fetch_add(1, Ordering::SeqCst);
                    health().await
                }
            }),
        )
        .route(
            "/api-docs/openapi.json",
            get(move || {
                let openapi_counter = Arc::clone(&openapi_counter);
                async move {
                    openapi_counter.fetch_add(1, Ordering::SeqCst);
                    openapi_json().await
                }
            }),
        )
        .route(
            "/api/languages",
            get(move || {
                let problem_counter = Arc::clone(&problem_counter);
                async move {
                    problem_counter.fetch_add(1, Ordering::SeqCst);
                    ApiResponse::ok("languages".to_owned())
                }
            }),
        )
}

fn route_tiers(
    optional_auth: Option<Router<()>>,
    authenticated: Router<()>,
    admin_monitor: Router<()>,
) -> RouteTiers<()> {
    route_tiers_with_public(public_tier(), optional_auth, authenticated, admin_monitor)
}

fn route_tiers_with_public(
    public: Router<()>,
    optional_auth: Option<Router<()>>,
    authenticated: Router<()>,
    admin_monitor: Router<()>,
) -> RouteTiers<()> {
    RouteTiers {
        public,
        optional_auth,
        authenticated,
        authenticated_uploads: None,
        authenticated_testcase_uploads: None,
        admin_monitor,
    }
}

fn app(sessions: SessionStore, tiers: RouteTiers<()>, governance: http::HttpGovernance) -> Router {
    assemble_four_tier_router((), sessions, tiers, governance, 4096)
}

async fn json_body(response: axum::response::Response) -> Value {
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("response body reads");
    serde_json::from_slice(&bytes).expect("response body is JSON")
}

async fn response_for(
    app: &Router,
    method: &str,
    uri: &str,
    bearer: Option<&str>,
    cookie: Option<&str>,
) -> axum::response::Response {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(token) = bearer {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    if let Some(token) = cookie {
        builder = builder.header(header::COOKIE, format!("Authorization={token}"));
    }
    app.clone()
        .oneshot(builder.body(Body::empty()).expect("request builds"))
        .await
        .expect("router response")
}

async fn response_with_body(
    app: &Router,
    uri: &str,
    bearer: Option<&str>,
    body: Vec<u8>,
) -> axum::response::Response {
    let mut request = Request::post(uri).body(Body::from(body)).unwrap();
    if let Some(token) = bearer {
        request.headers_mut().insert(
            header::AUTHORIZATION,
            format!("Bearer {token}").parse().unwrap(),
        );
    }
    app.clone().oneshot(request).await.unwrap()
}

fn optional_routes(counter: HandlerCount) -> Router<()> {
    let me_counter = Arc::clone(&counter);
    let boom_counter = Arc::clone(&counter);
    Router::new()
        .route(
            "/api/optional/me",
            get(move |OptionalUser(user): OptionalUser| {
                let me_counter = Arc::clone(&me_counter);
                async move {
                    me_counter.fetch_add(1, Ordering::SeqCst);
                    ApiResponse::ok(user.map(|session| {
                        json!({
                            "user_id": session.user_id.get(),
                            "username": session.username,
                        })
                    }))
                }
            }),
        )
        .route(
            "/api/optional/boom",
            get(move |OptionalUser(_user): OptionalUser| {
                let boom_counter = Arc::clone(&boom_counter);
                async move {
                    boom_counter.fetch_add(1, Ordering::SeqCst);
                    Err::<ApiResponse<()>, _>(AppError::internal("sensitive-pg-secret"))
                }
            }),
        )
}

fn authenticated_routes(counter: HandlerCount) -> Router<()> {
    let ping_counter = Arc::clone(&counter);
    let me_counter = Arc::clone(&counter);
    let boom_counter = Arc::clone(&counter);
    Router::new()
        .route(
            "/api/authenticated/probe",
            get(move || {
                let ping_counter = Arc::clone(&ping_counter);
                async move {
                    ping_counter.fetch_add(1, Ordering::SeqCst);
                    ApiResponse::ok("authenticated")
                }
            }),
        )
        .route(
            "/api/submission/me",
            get(move |CurrentUser(user): CurrentUser| {
                let me_counter = Arc::clone(&me_counter);
                async move {
                    me_counter.fetch_add(1, Ordering::SeqCst);
                    ApiResponse::ok(json!({
                        "user_id": user.user_id.get(),
                        "username": user.username,
                    }))
                }
            }),
        )
        .route(
            "/api/submission/boom",
            get(move |CurrentUser(_user): CurrentUser| {
                let boom_counter = Arc::clone(&boom_counter);
                async move {
                    boom_counter.fetch_add(1, Ordering::SeqCst);
                    Err::<ApiResponse<()>, _>(AppError::internal("sensitive-pg-secret"))
                }
            }),
        )
}

fn admin_routes(counter: HandlerCount) -> Router<()> {
    Router::new().route(
        "/api/admin/monitor/system",
        get(move || {
            let counter = Arc::clone(&counter);
            async move {
                counter.fetch_add(1, Ordering::SeqCst);
                ApiResponse::ok("monitor system")
            }
        }),
    )
}

#[derive(Clone)]
struct UserRouteState {
    pool: rhenium_infra::db::PgPool,
    pool_extractions: HandlerCount,
    sessions: SessionStore,
}

impl axum::extract::FromRef<UserRouteState> for rhenium_infra::db::PgPool {
    fn from_ref(state: &UserRouteState) -> Self {
        state.pool_extractions.fetch_add(1, Ordering::SeqCst);
        state.pool.clone()
    }
}

impl axum::extract::FromRef<UserRouteState> for rhenium_infra::cache::CacheClient {
    fn from_ref(_: &UserRouteState) -> Self {
        panic!("offline routing test crossed the Redis boundary")
    }
}

impl axum::extract::FromRef<UserRouteState> for rhenium_infra::mq::MqClient {
    fn from_ref(_: &UserRouteState) -> Self {
        panic!("offline routing test crossed the RabbitMQ boundary")
    }
}

impl axum::extract::FromRef<UserRouteState> for rhenium_infra::metrics::ApiMetrics {
    fn from_ref(_: &UserRouteState) -> Self {
        panic!("offline routing test crossed the metrics boundary")
    }
}

impl axum::extract::FromRef<UserRouteState> for rhenium_monitor::MonitorRuntime {
    fn from_ref(_: &UserRouteState) -> Self {
        panic!("offline routing test crossed the monitor runtime boundary")
    }
}

impl axum::extract::FromRef<UserRouteState> for SystemErrorLogger {
    fn from_ref(_: &UserRouteState) -> Self {
        panic!("offline routing test reached the handler's error logger extractor")
    }
}

impl axum::extract::FromRef<UserRouteState> for SubmissionConfig {
    fn from_ref(_: &UserRouteState) -> Self {
        Self::default()
    }
}

impl axum::extract::FromRef<UserRouteState> for rhenium_infra::storage::StoragePaths {
    fn from_ref(_: &UserRouteState) -> Self {
        rhenium_infra::storage::StoragePaths::with_max_image_bytes(
            std::env::temp_dir().join("rhenium-api-group-b-uploads"),
            4096,
        )
        .expect("test storage paths should be valid")
    }
}

impl axum::extract::FromRef<UserRouteState> for SessionStore {
    fn from_ref(state: &UserRouteState) -> Self {
        state.sessions.clone()
    }
}

impl axum::extract::FromRef<UserRouteState> for rhenium_auth::SessionConfig {
    fn from_ref(state: &UserRouteState) -> Self {
        state.sessions.config()
    }
}

impl axum::extract::FromRef<UserRouteState> for rhenium_auth::PasswordPolicyConfig {
    fn from_ref(_: &UserRouteState) -> Self {
        Self::default()
    }
}

impl axum::extract::FromRef<UserRouteState> for rhenium_auth::LoginGuard {
    fn from_ref(_: &UserRouteState) -> Self {
        Self::in_memory_default()
    }
}

async fn user_route_state() -> UserRouteState {
    let pool =
        rhenium_infra::db::PgPool::connect_lazy("postgresql://unused:unused@127.0.0.1:1/unused")
            .unwrap();
    pool.close().await;
    UserRouteState {
        pool,
        pool_extractions: Arc::new(AtomicUsize::new(0)),
        sessions: SessionStore::in_memory(),
    }
}

async fn user_route_probe(
    OptionalUser(user): OptionalUser,
    _request: axum::extract::Request,
    _next: axum::middleware::Next,
) -> ApiResponse<Value> {
    ApiResponse::ok(json!({"user_id": user.map(|session| session.user_id.get())}))
}

mod auth_cookie;
mod checker;
mod contest;
mod governance;
mod monitor;
mod problem;
mod public_and_uploads;
mod student_statistics;
mod submission;
mod user;
