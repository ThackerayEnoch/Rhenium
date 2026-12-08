use super::{assemble_four_tier_router, health, http, openapi_json, RouteTiers};
use axum::body::{to_bytes, Body};
use axum::http::{header, Request, StatusCode};
use axum::routing::get;
use axum::Router;
use rhenium_auth::{perm, AuthSession, CurrentUser, OptionalUser, SessionStore};
use rhenium_core::{ApiResponse, AppError, UserId};
use rhenium_infra::config::HttpConfig;
use rhenium_infra::error_log::{
    spawn_with_sink, SystemErrorLogWorker, SystemErrorLogger, SystemErrorRecord,
};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tower::ServiceExt;

type HandlerCount = Arc<AtomicUsize>;
type Records = Arc<Mutex<Vec<SystemErrorRecord>>>;

fn test_session(user_id: i64, username: &str, roles: &[&str], perms: &[&str]) -> AuthSession {
    AuthSession {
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
        max_body_bytes: 4096,
    };
    let governance = http::HttpGovernance::from_config(&config, logger.clone())
        .expect("test HTTP governance configuration");
    (governance, logger, worker, records)
}

fn public_tier() -> Router<()> {
    Router::new()
        .route("/health", get(health))
        .route("/api-docs/openapi.json", get(openapi_json))
        .route("/api/user/ping", get(rhenium_user::ping_user))
}

fn counted_public_tier(counter: HandlerCount) -> Router<()> {
    let health_counter = Arc::clone(&counter);
    let openapi_counter = Arc::clone(&counter);
    let user_counter = Arc::clone(&counter);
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
            "/api/user/ping",
            get(move || {
                let user_counter = Arc::clone(&user_counter);
                async move {
                    user_counter.fetch_add(1, Ordering::SeqCst);
                    rhenium_user::ping_user().await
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
        admin_monitor,
    }
}

fn app(sessions: SessionStore, tiers: RouteTiers<()>, governance: http::HttpGovernance) -> Router {
    assemble_four_tier_router((), sessions, tiers, governance)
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
            "/api/submission/ping",
            get(move || {
                let ping_counter = Arc::clone(&ping_counter);
                async move {
                    ping_counter.fetch_add(1, Ordering::SeqCst);
                    rhenium_submission::ping_submission().await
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
        "/api/admin/monitor/ping",
        get(move || {
            let counter = Arc::clone(&counter);
            async move {
                counter.fetch_add(1, Ordering::SeqCst);
                rhenium_monitor::ping_monitor().await
            }
        }),
    )
}

#[tokio::test]
async fn group_1_public_routes_and_openapi_metadata_are_governed() {
    let (governance, logger, worker, _records) = governance();
    let counter = Arc::new(AtomicUsize::new(0));
    let app = app(
        SessionStore::in_memory(),
        route_tiers_with_public(
            counted_public_tier(Arc::clone(&counter)),
            None,
            Router::new(),
            Router::new(),
        ),
        governance,
    );

    for uri in ["/health", "/api/user/ping"] {
        let response = response_for(&app, "GET", uri, None, None).await;
        assert_eq!(response.status(), StatusCode::OK);
        let trace_id = response.headers()["x-request-id"]
            .to_str()
            .unwrap()
            .to_owned();
        let body = json_body(response).await;
        assert_eq!(body["trace_id"].as_str(), Some(trace_id.as_str()));
    }

    for uri in ["/health", "/api/user/ping"] {
        let response = response_for(&app, "GET", uri, Some("invalid-token"), None).await;
        assert_eq!(response.status(), StatusCode::OK);
    }

    let response = response_for(&app, "GET", "/api-docs/openapi.json", None, None).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(!response.headers()["x-request-id"]
        .to_str()
        .unwrap()
        .is_empty());
    let document = json_body(response).await;
    assert!(document.get("trace_id").is_none());
    assert_eq!(document["openapi"], "3.1.0");
    assert!(document["components"]["securitySchemes"]["bearer_auth"].is_object());
    assert!(document["components"]["securitySchemes"]["cookie_auth"].is_object());
    for path in ["/api/submission/ping", "/api/admin/monitor/ping"] {
        let security = document["paths"][path]["get"]["security"]
            .as_array()
            .expect("protected operation security");
        assert!(security
            .iter()
            .any(|entry| entry == &json!({"bearer_auth": []})));
        assert!(security
            .iter()
            .any(|entry| entry == &json!({"cookie_auth": []})));
    }
    assert!(document["paths"]["/api/user/ping"]["get"]
        .get("security")
        .is_none());
    assert_eq!(counter.load(Ordering::SeqCst), 5);
    drop(app);
    drop(logger);
    worker.shutdown(Duration::from_secs(1)).await;
}

#[tokio::test]
async fn group_2_optional_auth_supports_missing_invalid_expired_bearer_and_cookie() {
    let sessions = SessionStore::in_memory();
    let expired = sessions
        .issue_session(&test_session(9, "expired", &["user"], &[]))
        .await
        .unwrap();
    sessions
        .revoke_user_sessions(UserId::new(9).unwrap())
        .await
        .unwrap();
    let valid = sessions
        .issue_session(&test_session(42, "optional-user", &["user"], &[]))
        .await
        .unwrap();
    let counter = Arc::new(AtomicUsize::new(0));
    let (governance, logger, worker, _records) = governance();
    let app = app(
        sessions,
        route_tiers(
            Some(optional_routes(Arc::clone(&counter))),
            Router::new(),
            Router::new(),
        ),
        governance,
    );

    for response in [
        response_for(&app, "GET", "/api/optional/me", None, None).await,
        response_for(&app, "GET", "/api/optional/me", Some("invalid-token"), None).await,
        response_for(&app, "GET", "/api/optional/me", Some(&expired.token), None).await,
    ] {
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(json_body(response).await["data"], Value::Null);
    }
    for response in [
        response_for(&app, "GET", "/api/optional/me", Some(&valid.token), None).await,
        response_for(&app, "GET", "/api/optional/me", None, Some(&valid.token)).await,
    ] {
        assert_eq!(response.status(), StatusCode::OK);
        let body = json_body(response).await;
        assert_eq!(body["data"]["user_id"], 42);
        assert_eq!(body["data"]["username"], "optional-user");
    }
    assert_eq!(counter.load(Ordering::SeqCst), 5);

    drop(app);
    drop(logger);
    worker.shutdown(Duration::from_secs(1)).await;
}

#[tokio::test]
async fn group_3_authenticated_submission_routes_enforce_sessions_and_revoke_immediately() {
    let sessions = SessionStore::in_memory();
    let expired = sessions
        .issue_session(&test_session(9, "expired", &["user"], &[]))
        .await
        .unwrap();
    sessions
        .revoke_user_sessions(UserId::new(9).unwrap())
        .await
        .unwrap();
    let valid = sessions
        .issue_session(&test_session(42, "submission-user", &["user"], &[]))
        .await
        .unwrap();
    let counter = Arc::new(AtomicUsize::new(0));
    let (governance, logger, worker, _records) = governance();
    let app = app(
        sessions.clone(),
        route_tiers(
            None,
            authenticated_routes(Arc::clone(&counter)),
            Router::new(),
        ),
        governance,
    );

    let missing = response_for(&app, "GET", "/api/submission/ping", None, None).await;
    assert_eq!(missing.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(json_body(missing).await["code"], "AUTH_UNAUTHORIZED");
    assert_eq!(counter.load(Ordering::SeqCst), 0);

    let invalid = response_for(
        &app,
        "GET",
        "/api/submission/ping",
        Some("invalid-token"),
        None,
    )
    .await;
    assert_eq!(invalid.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(json_body(invalid).await["code"], "AUTH_TOKEN_EXPIRED");

    let expired_response = response_for(
        &app,
        "GET",
        "/api/submission/ping",
        Some(&expired.token),
        None,
    )
    .await;
    assert_eq!(expired_response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        json_body(expired_response).await["code"],
        "AUTH_TOKEN_EXPIRED"
    );
    assert_eq!(counter.load(Ordering::SeqCst), 0);

    for response in [
        response_for(
            &app,
            "GET",
            "/api/submission/ping",
            Some(&valid.token),
            None,
        )
        .await,
        response_for(
            &app,
            "GET",
            "/api/submission/ping",
            None,
            Some(&valid.token),
        )
        .await,
    ] {
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            json_body(response).await["data"],
            "rhenium-submission ready"
        );
    }
    let me = response_for(&app, "GET", "/api/submission/me", Some(&valid.token), None).await;
    assert_eq!(me.status(), StatusCode::OK);
    assert_eq!(json_body(me).await["data"]["user_id"], 42);

    let old = sessions
        .issue_session(&test_session(42, "old", &["user"], &[]))
        .await
        .unwrap();
    let new = sessions
        .issue_session(&test_session(42, "new", &["user"], &[]))
        .await
        .unwrap();
    let old_response =
        response_for(&app, "GET", "/api/submission/ping", Some(&old.token), None).await;
    assert_eq!(old_response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(json_body(old_response).await["code"], "AUTH_TOKEN_EXPIRED");
    let new_response =
        response_for(&app, "GET", "/api/submission/ping", Some(&new.token), None).await;
    assert_eq!(new_response.status(), StatusCode::OK);
    assert_eq!(json_body(new_response).await["code"], "OK");
    sessions
        .revoke_user_sessions(UserId::new(42).unwrap())
        .await
        .unwrap();
    let revoked = response_for(&app, "GET", "/api/submission/ping", Some(&new.token), None).await;
    assert_eq!(revoked.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(json_body(revoked).await["code"], "AUTH_TOKEN_EXPIRED");
    assert_eq!(counter.load(Ordering::SeqCst), 4);

    drop(app);
    drop(logger);
    worker.shutdown(Duration::from_secs(1)).await;
}

#[tokio::test]
async fn group_4_admin_monitor_enforces_auth_permission_and_sysadmin_bypass() {
    let sessions = SessionStore::in_memory();
    let expired = sessions
        .issue_session(&test_session(9, "expired", &["user"], &[]))
        .await
        .unwrap();
    sessions
        .revoke_user_sessions(UserId::new(9).unwrap())
        .await
        .unwrap();
    let ordinary = sessions
        .issue_session(&test_session(1, "ordinary", &["user"], &[]))
        .await
        .unwrap();
    let teacher = sessions
        .issue_session(&test_session(2, "teacher", &["teacher"], &[]))
        .await
        .unwrap();
    let permitted = sessions
        .issue_session(&test_session(
            3,
            "monitor",
            &["teacher"],
            &[perm::MONITOR_VIEW],
        ))
        .await
        .unwrap();
    let sysadmin = sessions
        .issue_session(&test_session(4, "sysadmin", &["sysadmin"], &[]))
        .await
        .unwrap();
    let counter = Arc::new(AtomicUsize::new(0));
    let (governance, logger, worker, _records) = governance();
    let app = app(
        sessions,
        route_tiers(None, Router::new(), admin_routes(Arc::clone(&counter))),
        governance,
    );

    for (token, expected_code) in [
        (None, "AUTH_UNAUTHORIZED"),
        (Some("invalid-token"), "AUTH_TOKEN_EXPIRED"),
        (Some(expired.token.as_str()), "AUTH_TOKEN_EXPIRED"),
        (Some(ordinary.token.as_str()), "PERM_FORBIDDEN"),
        (Some(teacher.token.as_str()), "PERM_FORBIDDEN"),
    ] {
        let response = response_for(&app, "GET", "/api/admin/monitor/ping", token, None).await;
        assert_eq!(
            response.status(),
            if expected_code == "PERM_FORBIDDEN" {
                StatusCode::FORBIDDEN
            } else {
                StatusCode::UNAUTHORIZED
            }
        );
        assert_eq!(json_body(response).await["code"], expected_code);
    }
    assert_eq!(counter.load(Ordering::SeqCst), 0);
    for (bearer, cookie) in [
        (Some(permitted.token.as_str()), None),
        (None, Some(permitted.token.as_str())),
        (Some(sysadmin.token.as_str()), None),
    ] {
        let response = response_for(&app, "GET", "/api/admin/monitor/ping", bearer, cookie).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(json_body(response).await["data"], "rhenium-monitor ready");
    }
    assert_eq!(counter.load(Ordering::SeqCst), 3);

    drop(app);
    drop(logger);
    worker.shutdown(Duration::from_secs(1)).await;
}

#[tokio::test]
async fn group_5_internal_errors_redact_messages_and_record_user_context() {
    let sessions = SessionStore::in_memory();
    let issued = sessions
        .issue_session(&test_session(42, "context-user", &["user"], &[]))
        .await
        .unwrap();
    let counter = Arc::new(AtomicUsize::new(0));
    let (governance, logger, worker, records) = governance();
    let public_counter = Arc::clone(&counter);
    let public = public_tier().route(
        "/api/public/boom",
        get(move || {
            let public_counter = Arc::clone(&public_counter);
            async move {
                public_counter.fetch_add(1, Ordering::SeqCst);
                Err::<ApiResponse<()>, _>(AppError::internal("sensitive-pg-secret"))
            }
        }),
    );
    let tiers = route_tiers_with_public(
        public,
        Some(optional_routes(Arc::clone(&counter))),
        authenticated_routes(Arc::clone(&counter)),
        Router::new(),
    );
    let app = app(sessions, tiers, governance);
    let requests = [
        ("/api/submission/boom", Some(issued.token.as_str())),
        ("/api/optional/boom", Some(issued.token.as_str())),
        ("/api/optional/boom", None),
        ("/api/public/boom", None),
    ];
    let mut traces = Vec::new();
    for (uri, bearer) in requests {
        let response = response_for(&app, "GET", uri, bearer, None).await;
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let header_trace = response.headers()["x-request-id"]
            .to_str()
            .unwrap()
            .to_owned();
        let body = json_body(response).await;
        assert_eq!(body["code"], "INTERNAL_ERROR");
        assert_eq!(body["trace_id"], header_trace);
        assert!(!body.to_string().contains("sensitive-pg-secret"));
        traces.push(header_trace);
    }
    assert_eq!(counter.load(Ordering::SeqCst), 4);

    drop(app);
    drop(logger);
    worker.shutdown(Duration::from_secs(1)).await;
    let records = records.lock().unwrap();
    assert_eq!(records.len(), 4);
    for (index, (uri, _)) in requests.iter().enumerate() {
        assert_eq!(
            records[index].trace_id.as_deref(),
            Some(traces[index].as_str())
        );
        assert_eq!(records[index].context["method"], "GET");
        assert_eq!(records[index].context["uri"], *uri);
        assert_eq!(
            records[index].detail.as_deref(),
            Some("sensitive-pg-secret")
        );
    }
    assert_eq!(records[0].context["user_id"], 42);
    assert_eq!(records[1].context["user_id"], 42);
    assert_eq!(records[2].context["user_id"], Value::Null);
    assert_eq!(records[3].context["user_id"], Value::Null);
}

#[tokio::test]
async fn group_6_empty_optional_and_protected_tiers_assemble_safely() {
    for optional_auth in [None, Some(Router::new())] {
        let sessions = SessionStore::in_memory();
        let ordinary = sessions
            .issue_session(&test_session(7, "ordinary", &["user"], &[]))
            .await
            .unwrap();
        let permitted = sessions
            .issue_session(&test_session(
                8,
                "monitor",
                &["user"],
                &[perm::MONITOR_VIEW],
            ))
            .await
            .unwrap();
        let counter = Arc::new(AtomicUsize::new(0));
        let (governance, logger, worker, _records) = governance();
        let app = app(
            sessions,
            route_tiers_with_public(
                counted_public_tier(Arc::clone(&counter)),
                optional_auth,
                authenticated_routes(Arc::clone(&counter)),
                admin_routes(Arc::clone(&counter)),
            ),
            governance,
        );

        let public = response_for(&app, "GET", "/health", None, None).await;
        assert_eq!(public.status(), StatusCode::OK);
        let public_body = json_body(public).await;
        assert_eq!(public_body["code"], "OK");
        assert_eq!(public_body["data"], "healthy");
        let missing_submission =
            response_for(&app, "GET", "/api/submission/ping", None, None).await;
        assert_eq!(missing_submission.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            json_body(missing_submission).await["code"],
            "AUTH_UNAUTHORIZED"
        );
        let authenticated_submission = response_for(
            &app,
            "GET",
            "/api/submission/ping",
            Some(&ordinary.token),
            None,
        )
        .await;
        assert_eq!(authenticated_submission.status(), StatusCode::OK);
        let authenticated_submission_body = json_body(authenticated_submission).await;
        assert_eq!(authenticated_submission_body["code"], "OK");
        assert_eq!(
            authenticated_submission_body["data"],
            "rhenium-submission ready"
        );
        let forbidden_monitor = response_for(
            &app,
            "GET",
            "/api/admin/monitor/ping",
            Some(&ordinary.token),
            None,
        )
        .await;
        assert_eq!(forbidden_monitor.status(), StatusCode::FORBIDDEN);
        assert_eq!(json_body(forbidden_monitor).await["code"], "PERM_FORBIDDEN");
        let permitted_monitor = response_for(
            &app,
            "GET",
            "/api/admin/monitor/ping",
            None,
            Some(&permitted.token),
        )
        .await;
        assert_eq!(permitted_monitor.status(), StatusCode::OK);
        let permitted_monitor_body = json_body(permitted_monitor).await;
        assert_eq!(permitted_monitor_body["code"], "OK");
        assert_eq!(permitted_monitor_body["data"], "rhenium-monitor ready");
        assert_eq!(counter.load(Ordering::SeqCst), 3);

        drop(app);
        drop(logger);
        worker.shutdown(Duration::from_secs(1)).await;
    }

    let (governance, logger, worker, _records) = governance();
    let empty = app(
        SessionStore::in_memory(),
        route_tiers(Some(Router::new()), Router::new(), Router::new()),
        governance,
    );
    let public = response_for(&empty, "GET", "/health", None, None).await;
    assert_eq!(public.status(), StatusCode::OK);
    let missing_submission = response_for(&empty, "GET", "/api/submission/ping", None, None).await;
    assert_eq!(missing_submission.status(), StatusCode::NOT_FOUND);
    let missing_monitor = response_for(&empty, "GET", "/api/admin/monitor/ping", None, None).await;
    assert_eq!(missing_monitor.status(), StatusCode::NOT_FOUND);
    drop(empty);
    drop(logger);
    worker.shutdown(Duration::from_secs(1)).await;
}
