use super::{
    assemble_five_tier_router, assemble_four_tier_router, health, http, openapi_json, RouteTiers,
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

#[test]
fn group_b_openapi_security_and_schema_references_match_route_tiers() {
    let document = serde_json::to_value(super::openapi::ApiDoc::openapi()).unwrap();
    let paths = &document["paths"];
    let protected = json!([{"bearer_auth": []}, {"cookie_auth": []}]);
    for (method, path) in [
        ("get", "/api/admin/notices"),
        ("post", "/api/admin/notices"),
        ("put", "/api/admin/notices/{id}"),
        ("delete", "/api/admin/notices/{id}"),
        ("post", "/api/issues"),
        ("put", "/api/issues/{id}"),
        ("post", "/api/issues/{id}/comments"),
        ("delete", "/api/admin/issues/{id}"),
        ("delete", "/api/admin/issues/{id}/comments/{comment_id}"),
        ("get", "/api/admin/system-configs"),
        ("put", "/api/admin/system-configs/{key}"),
        ("post", "/api/users/me/avatar"),
        ("post", "/api/uploads/issue"),
        ("post", "/api/admin/uploads/site"),
        ("post", "/api/submissions"),
        ("post", "/api/admin/rejudge"),
    ] {
        assert_eq!(
            paths[path][method]["security"], protected,
            "{method} {path}"
        );
    }
    for path in [
        "/api/submissions",
        "/api/submissions/{id}",
        "/api/submissions/{id}/status",
    ] {
        assert_eq!(paths[path]["get"]["security"], protected, "GET {path}");
    }
    for path in [
        "/api/languages",
        "/api/tags",
        "/api/notices",
        "/api/notices/{id}",
        "/api/system/config",
        "/api/uploads/{category}/{filename}",
        "/api/users/rank",
        "/api/users/{id}",
    ] {
        let operation = &paths[path]["get"];
        assert!(operation.is_object(), "GET {path}");
        assert_eq!(operation["security"], protected, "GET {path}");
    }
    let schemas = document["components"]["schemas"].as_object().unwrap();
    assert!(paths.get("/api/submission/ping").is_none());
    assert!(!schemas.contains_key("JudgeTaskMessage"));
    assert!(!schemas.contains_key("Value"));
    assert_schema_refs_resolve(&document, schemas);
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

const COMPILE_SPJ: &str = "/api/admin/problems/compile-spj";
const COMPILE_INTERACTIVE: &str = "/api/admin/problems/compile-interactive";
const INTERNAL_TOKEN: &str = "test-internal-compile-token";

async fn checker_app(base_url: &str, internal_token: Option<&str>) -> (Router, String, String) {
    let sessions = SessionStore::in_memory();
    let editor = sessions
        .issue_session(&test_session(
            1,
            "editor",
            &["user"],
            &[perm::PROBLEM_UPDATE],
        ))
        .await
        .unwrap();
    let viewer = sessions
        .issue_session(&test_session(2, "viewer", &["user"], &[]))
        .await
        .unwrap();
    let client = JudgerCompileClient::new(base_url, internal_token.map(str::to_owned)).unwrap();
    assert!(!format!("{client:?}").contains(INTERNAL_TOKEN));
    let (governance, _, _, _) = governance_with_body_limit(128 * 1024);
    let tiers = RouteTiers {
        public: Router::new(),
        optional_auth: None,
        authenticated: Router::new().nest("/api/admin", checker_compile::admin_routes()),
        authenticated_uploads: None,
        authenticated_testcase_uploads: None,
        admin_monitor: Router::new(),
    };
    (
        assemble_four_tier_router(client, sessions, tiers, governance, 128 * 1024),
        editor.token,
        viewer.token,
    )
}

async fn checker_request(
    app: &Router,
    path: &str,
    token: Option<&str>,
    body: Value,
) -> (StatusCode, Value) {
    let mut request = Request::post(path).header(header::CONTENT_TYPE, "application/json");
    if let Some(token) = token {
        request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let response = app
        .clone()
        .oneshot(request.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    (response.status(), json_body(response).await)
}

fn assert_checker_error(response: (StatusCode, Value), status: StatusCode, code: ErrorCode) {
    assert_eq!(response.0, status);
    assert_eq!(response.1["code"], json!(code));
    assert_eq!(response.1["data"], Value::Null);
}

#[tokio::test]
async fn checker_compile_routes_require_authentication_permission_and_token() {
    for internal_token in [None, Some("")] {
        let (app, editor, viewer) = checker_app("invalid-base-url", internal_token).await;
        for path in [COMPILE_SPJ, COMPILE_INTERACTIVE] {
            for (session, status, code, code_message) in [
                (
                    None,
                    StatusCode::UNAUTHORIZED,
                    ErrorCode::AuthUnauthorized,
                    None,
                ),
                (
                    Some(viewer.as_str()),
                    StatusCode::FORBIDDEN,
                    ErrorCode::PermForbidden,
                    None,
                ),
                (
                    Some(editor.as_str()),
                    StatusCode::SERVICE_UNAVAILABLE,
                    ErrorCode::ServiceUnavailable,
                    Some("judger compile service is not configured"),
                ),
            ] {
                let response = checker_request(
                    &app,
                    path,
                    session,
                    json!({"code": "valid code", "language": "C++ 17"}),
                )
                .await;
                let message_matches =
                    code_message.is_none_or(|message| response.1["message"] == message);
                assert!(message_matches);
                assert_checker_error(response, status, code);
            }
        }
    }
}

#[tokio::test]
async fn checker_compile_rejects_invalid_fields_before_forwarding() {
    let (app, editor, _) = checker_app("invalid-base-url", Some(INTERNAL_TOKEN)).await;
    for body in [
        json!({"code": " \t", "language": "C++ 17"}),
        json!({"code": "é".repeat(32_769), "language": "C++ 17"}),
        json!({"code": "test\0", "language": "C++ 17"}),
        json!({"code": "test", "language": " "}),
        json!({"code": "test", "language": "é".repeat(33)}),
        json!({"code": "test", "language": "C++\0"}),
        json!({"code": "test", "language": "C++ 17", "extra": true}),
    ] {
        assert_checker_error(
            checker_request(&app, COMPILE_SPJ, Some(&editor), body).await,
            StatusCode::BAD_REQUEST,
            ErrorCode::ValidationFailed,
        );
    }
}

#[tokio::test]
async fn checker_compile_proxies_both_routes_and_redacts_upstream_errors() -> std::io::Result<()> {
    use axum::{extract::OriginalUri, http::HeaderMap, routing::post, Json};
    const PRIVATE: &str = "private-upstream-detail";
    let mock = |OriginalUri(uri): OriginalUri, headers: HeaderMap, Json(body): Json<Value>| async move {
        assert_eq!(headers["x-internal-token"], INTERNAL_TOKEN);
        assert!(!headers.contains_key(header::AUTHORIZATION));
        assert_eq!(body["language"], "C++ 17");
        match body["code"].as_str().unwrap() {
            "spj code" => {
                assert_eq!(uri.path(), "/internal/compile-spj");
                (
                    StatusCode::OK,
                    Json(json!({"code":"OK", "message": PRIVATE, "trace_id": PRIVATE,
                    "data":{"ok": true, "compile_output": null}})),
                )
                    .into_response()
            }
            "interactive code" => {
                assert_eq!(uri.path(), "/internal/compile-interactive");
                (
                    StatusCode::OK,
                    Json(json!({"code":"OK", "message": PRIVATE, "trace_id": PRIVATE,
                    "data":{"ok": false, "compile_output": "compiler diagnostic"}})),
                )
                    .into_response()
            }
            "invalid checker" => (StatusCode::BAD_REQUEST, PRIVATE).into_response(),
            "unauthorized" => (StatusCode::UNAUTHORIZED, PRIVATE).into_response(),
            "unavailable" => (StatusCode::SERVICE_UNAVAILABLE, PRIVATE).into_response(),
            "internal error" => (StatusCode::INTERNAL_SERVER_ERROR, PRIVATE).into_response(),
            "malformed" => (StatusCode::OK, PRIVATE).into_response(),
            "missing data" => (
                StatusCode::OK,
                Json(json!({"code":"OK", "message":PRIVATE,
                "trace_id": PRIVATE, "data":null})),
            )
                .into_response(),
            _ => StatusCode::NOT_FOUND.into_response(),
        }
    };
    use axum::response::IntoResponse;
    let upstream = Router::new()
        .route("/internal/compile-spj", post(mock))
        .route("/internal/compile-interactive", post(mock));
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
    let (app, editor, _) = checker_app(
        &format!("http://{}///", listener.local_addr()?),
        Some(INTERNAL_TOKEN),
    )
    .await;
    let server = tokio::spawn(async move { axum::serve(listener, upstream).await });
    for (path, code, expected) in [
        (
            COMPILE_SPJ,
            "spj code",
            json!({"ok":true,"compile_output":null}),
        ),
        (
            COMPILE_INTERACTIVE,
            "interactive code",
            json!({"ok":false,"compile_output":"compiler diagnostic"}),
        ),
    ] {
        let (status, body) = checker_request(
            &app,
            path,
            Some(&editor),
            json!({"code":code, "language":"C++ 17"}),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["data"], expected);
        assert_eq!(body["code"], json!(ErrorCode::Ok));
        assert!(!body.to_string().contains(PRIVATE));
    }
    for code in [
        "invalid checker",
        "unauthorized",
        "unavailable",
        "internal error",
        "malformed",
        "missing data",
    ] {
        let response = checker_request(
            &app,
            COMPILE_SPJ,
            Some(&editor),
            json!({"code":code, "language":"C++ 17"}),
        )
        .await;
        let serialized = response.1.to_string();
        assert!(!serialized.contains(PRIVATE));
        assert!(!serialized.contains(INTERNAL_TOKEN));
        if code == "invalid checker" {
            assert_checker_error(
                response,
                StatusCode::BAD_REQUEST,
                ErrorCode::ValidationFailed,
            );
        } else {
            assert_eq!(
                response.1["message"],
                "judger compile service is unavailable"
            );
            assert_checker_error(
                response,
                StatusCode::SERVICE_UNAVAILABLE,
                ErrorCode::ServiceUnavailable,
            );
        }
    }
    server.abort();
    Ok(())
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

    for uri in ["/health", "/api/languages"] {
        let response = response_for(&app, "GET", uri, None, None).await;
        assert_eq!(response.status(), StatusCode::OK);
        let trace_id = response.headers()["x-request-id"]
            .to_str()
            .unwrap()
            .to_owned();
        let body = json_body(response).await;
        assert_eq!(body["trace_id"].as_str(), Some(trace_id.as_str()));
    }

    for uri in ["/health", "/api/languages"] {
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
    for (method, path) in [
        ("post", "/api/submissions"),
        ("get", "/api/admin/monitor/system"),
    ] {
        let security = document["paths"][path][method]["security"]
            .as_array()
            .expect("protected operation security");
        assert!(security
            .iter()
            .any(|entry| entry == &json!({"bearer_auth": []})));
        assert!(security
            .iter()
            .any(|entry| entry == &json!({"cookie_auth": []})));
    }
    assert_eq!(
        document["paths"]["/api/languages"]["get"]["security"],
        json!([{"bearer_auth": []}, {"cookie_auth": []}])
    );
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
async fn group_b_optional_auth_and_upload_body_limits_are_separate() {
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
    let upload_count = Arc::new(AtomicUsize::new(0));
    let upload_handler_count = Arc::clone(&upload_count);
    let upload_routes = Router::new().route(
        "/api/uploads/issue",
        axum::routing::post(
            move |CurrentUser(actor): CurrentUser, body: axum::body::Bytes| {
                let upload_handler_count = Arc::clone(&upload_handler_count);
                async move {
                    upload_handler_count.fetch_add(1, Ordering::SeqCst);
                    ApiResponse::ok(json!({"user_id": actor.user_id.get(), "size": body.len()}))
                }
            },
        ),
    );
    let testcase_count = Arc::new(AtomicUsize::new(0));
    let testcase_handler_count = Arc::clone(&testcase_count);
    let testcase_routes = Router::new().route(
        "/api/admin/problems/{id}/testcases/upload",
        axum::routing::post(move |body: axum::body::Bytes| {
            let testcase_handler_count = Arc::clone(&testcase_handler_count);
            async move {
                testcase_handler_count.fetch_add(1, Ordering::SeqCst);
                ApiResponse::ok(json!({"size": body.len()}))
            }
        }),
    );
    let standard = public_tier().route(
        "/api/standard",
        axum::routing::post(|body: axum::body::Bytes| async move {
            ApiResponse::ok(json!({"size": body.len()}))
        }),
    );
    let optional = Router::new().route(
        "/api/issues",
        get(
            |OptionalUser(actor): OptionalUser,
             Query(query): Query<std::collections::HashMap<String, String>>| async move {
                if query.get("mine").is_some_and(|value| value == "true") && actor.is_none() {
                    return Err(AppError::biz(ErrorCode::AuthUnauthorized, "请先登录"));
                }
                Ok::<_, AppError>(ApiResponse::ok(
                    actor.map(|session| json!({"user_id": session.user_id.get()})),
                ))
            },
        ),
    );
    let mut tiers = route_tiers_with_public(standard, Some(optional), Router::new(), Router::new());
    tiers.authenticated_uploads = Some(upload_routes);
    tiers.authenticated_testcase_uploads = Some(testcase_routes);
    let (governance, logger, worker, _records) = governance_with_body_limit(512);
    let app = assemble_five_tier_router((), sessions, tiers, governance, 4096, 8192);

    for token in [None, Some("invalid-token"), Some(expired.token.as_str())] {
        let response = response_for(&app, "GET", "/api/issues", token, None).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(json_body(response).await["data"], Value::Null);
    }
    let optional_user = response_for(&app, "GET", "/api/issues", Some(&valid.token), None).await;
    assert_eq!(optional_user.status(), StatusCode::OK);
    assert_eq!(json_body(optional_user).await["data"]["user_id"], 42);
    let mine = response_for(&app, "GET", "/api/issues?mine=true", None, None).await;
    assert_eq!(mine.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(json_body(mine).await["code"], "AUTH_UNAUTHORIZED");

    let ordinary_large = response_with_body(&app, "/api/standard", None, vec![b'x'; 1024]).await;
    assert_eq!(ordinary_large.status(), StatusCode::PAYLOAD_TOO_LARGE);
    let anonymous_upload =
        response_with_body(&app, "/api/uploads/issue", None, vec![b'x'; 32]).await;
    assert_eq!(anonymous_upload.status(), StatusCode::UNAUTHORIZED);
    let accepted_upload = response_with_body(
        &app,
        "/api/uploads/issue",
        Some(&valid.token),
        vec![b'x'; 1024],
    )
    .await;
    assert_eq!(accepted_upload.status(), StatusCode::OK);
    assert_eq!(json_body(accepted_upload).await["data"]["size"], 1024);
    let oversized_upload = response_with_body(
        &app,
        "/api/uploads/issue",
        Some(&valid.token),
        vec![b'x'; 5000],
    )
    .await;
    assert_eq!(oversized_upload.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(upload_count.load(Ordering::SeqCst), 1);

    let anonymous_testcase = response_with_body(
        &app,
        "/api/admin/problems/1/testcases/upload",
        None,
        vec![b'x'; 32],
    )
    .await;
    assert_eq!(anonymous_testcase.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        json_body(anonymous_testcase).await["code"],
        "AUTH_UNAUTHORIZED"
    );
    assert_eq!(testcase_count.load(Ordering::SeqCst), 0);
    let invalid_token_testcase = response_with_body(
        &app,
        "/api/admin/problems/1/testcases/upload",
        Some("invalid-token"),
        vec![b'x'; 32],
    )
    .await;
    assert_eq!(invalid_token_testcase.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        json_body(invalid_token_testcase).await["code"],
        "AUTH_TOKEN_EXPIRED"
    );
    assert_eq!(testcase_count.load(Ordering::SeqCst), 0);
    let accepted_testcase = response_with_body(
        &app,
        "/api/admin/problems/1/testcases/upload",
        Some(&valid.token),
        vec![b'x'; 5000],
    )
    .await;
    assert_eq!(accepted_testcase.status(), StatusCode::OK);
    assert_eq!(json_body(accepted_testcase).await["data"]["size"], 5000);
    let oversized_testcase = response_with_body(
        &app,
        "/api/admin/problems/1/testcases/upload",
        Some(&valid.token),
        vec![b'x'; 9000],
    )
    .await;
    assert_eq!(oversized_testcase.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(testcase_count.load(Ordering::SeqCst), 1);

    drop(app);
    drop(logger);
    worker.shutdown(Duration::from_secs(1)).await;
}

#[tokio::test]
async fn problem_route_factories_enforce_auth_permissions_and_openapi_parity() {
    let state = user_route_state().await;
    let anonymous_sessions = state.sessions.clone();
    let user = anonymous_sessions
        .issue_session(&test_session(21, "user", &["user"], &[]))
        .await
        .unwrap();
    let collaborator = anonymous_sessions
        .issue_session(&test_session(
            22,
            "collaborator",
            &["collaborator"],
            &["problem:view:all"],
        ))
        .await
        .unwrap();
    let sysadmin = anonymous_sessions
        .issue_session(&test_session(23, "admin", &["sysadmin"], &[]))
        .await
        .unwrap();
    let public = Router::<UserRouteState>::new()
        .nest("/api", rhenium_problem::public_routes::<UserRouteState>());
    let tiers = RouteTiers {
        public,
        optional_auth: Some(Router::new().nest(
            "/api",
            rhenium_problem::problem_optional_routes::<UserRouteState>(),
        )),
        authenticated: Router::new().nest(
            "/api/admin",
            rhenium_problem::admin_routes::<UserRouteState>(),
        ),
        authenticated_uploads: Some(Router::new().nest(
            "/api",
            rhenium_problem::upload_authenticated_routes::<UserRouteState>(),
        )),
        authenticated_testcase_uploads: Some(Router::new().nest(
            "/api",
            rhenium_problem::testcase_upload_routes::<UserRouteState>(),
        )),
        admin_monitor: Router::new(),
    };
    let (governance, logger, worker, _records) = governance();
    let app = assemble_five_tier_router(
        state.clone(),
        state.sessions.clone(),
        tiers,
        governance,
        8192,
        8192,
    );

    for (method, path) in [
        ("GET", "/api/admin/tags"),
        ("GET", "/api/admin/problems"),
        ("GET", "/api/admin/problems/1/testcases"),
        ("POST", "/api/admin/uploads/problem"),
        ("POST", "/api/admin/problems/1/testcases/upload"),
    ] {
        let response = response_for(&app, method, path, None, None).await;
        assert_eq!(
            response.status(),
            StatusCode::UNAUTHORIZED,
            "{method} {path}"
        );
        assert_eq!(json_body(response).await["code"], "AUTH_UNAUTHORIZED");
        assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 0);
    }

    for token in [&user.token, &collaborator.token] {
        for (method, path) in [
            ("PUT", "/api/admin/problems/1"),
            ("POST", "/api/admin/problems/1/testcases"),
            ("PUT", "/api/admin/problems/1/testcases/1"),
            ("DELETE", "/api/admin/problems/1/testcases/1"),
            ("PUT", "/api/admin/problems/1/testcases/1/files"),
            ("POST", "/api/admin/problems/1/testcases/upload"),
            ("GET", "/api/admin/tags"),
            ("POST", "/api/admin/uploads/problem"),
        ] {
            let response = response_for(&app, method, path, Some(token), None).await;
            assert_eq!(response.status(), StatusCode::FORBIDDEN, "{method} {path}");
            assert_eq!(json_body(response).await["code"], "PERM_FORBIDDEN");
            assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 0);
        }
    }

    let delete_problem = response_for(
        &app,
        "DELETE",
        "/api/admin/problems/1",
        Some(&sysadmin.token),
        None,
    )
    .await;
    assert_eq!(delete_problem.status(), StatusCode::METHOD_NOT_ALLOWED);

    let document: Value = serde_json::to_value(super::openapi::ApiDoc::openapi()).unwrap();
    let paths = document["paths"].as_object().unwrap();
    let problem_operations = [
        ("get", "/api/languages", Some("protected")),
        ("get", "/api/tags", Some("protected")),
        ("get", "/api/problems", Some("protected")),
        ("get", "/api/problems/{id}", Some("protected")),
        ("get", "/api/admin/tags", Some("protected")),
        ("post", "/api/admin/tags", Some("protected")),
        ("put", "/api/admin/tags/{id}", Some("protected")),
        ("delete", "/api/admin/tags/{id}", Some("protected")),
        ("get", "/api/admin/problems", Some("protected")),
        ("get", "/api/admin/problems/{id}", Some("protected")),
        ("post", "/api/admin/problems", Some("protected")),
        ("put", "/api/admin/problems/{id}", Some("protected")),
        (
            "get",
            "/api/admin/problems/{id}/testcases",
            Some("protected"),
        ),
        (
            "post",
            "/api/admin/problems/{id}/testcases",
            Some("protected"),
        ),
        (
            "get",
            "/api/admin/problems/{id}/testcases/{case_id}",
            Some("protected"),
        ),
        (
            "put",
            "/api/admin/problems/{id}/testcases/{case_id}",
            Some("protected"),
        ),
        (
            "delete",
            "/api/admin/problems/{id}/testcases/{case_id}",
            Some("protected"),
        ),
        (
            "get",
            "/api/admin/problems/{id}/testcases/{case_id}/download",
            Some("protected"),
        ),
        (
            "get",
            "/api/admin/problems/{id}/testcases/export",
            Some("protected"),
        ),
        (
            "post",
            "/api/admin/problems/{id}/testcases/upload",
            Some("protected"),
        ),
        (
            "put",
            "/api/admin/problems/{id}/testcases/{case_id}/files",
            Some("protected"),
        ),
        ("post", "/api/admin/uploads/problem", Some("protected")),
    ];
    assert_eq!(problem_operations.len(), 22);
    for (method, path, tier) in problem_operations {
        let operation = &paths[path][method];
        assert!(operation.is_object(), "{method} {path}");
        match tier {
            None => assert!(operation.get("security").is_none(), "{method} {path}"),
            Some("optional") => assert_eq!(
                operation["security"],
                json!([{}, {"bearer_auth": []}, {"cookie_auth": []}]),
                "{method} {path}"
            ),
            Some("protected") => assert_eq!(
                operation["security"],
                json!([{"bearer_auth": []}, {"cookie_auth": []}]),
                "{method} {path}"
            ),
            _ => unreachable!(),
        }
    }
    assert!(paths.get("/api/problem/ping").is_none());
    assert!(document["components"]["schemas"]
        .get("ProblemSummaryDto")
        .is_none());
    assert!(paths["/api/admin/problems/{id}"].get("delete").is_none());
    let schemas = document["components"]["schemas"].as_object().unwrap();
    assert!(!schemas.contains_key("Value"));
    assert_schema_refs_resolve(&document, schemas);

    drop(app);
    drop(logger);
    worker.shutdown(Duration::from_secs(1)).await;
}

#[tokio::test]
async fn contest_route_factories_enforce_five_tier_auth_and_openapi_contract() {
    let state = user_route_state().await;
    let ordinary = state
        .sessions
        .issue_session(&test_session(
            51,
            "contest-viewer",
            &["teacher"],
            &[perm::CONTEST_VIEW],
        ))
        .await
        .unwrap();
    let collaborator = state
        .sessions
        .issue_session(&test_session(
            52,
            "contest-collaborator",
            &["teacher"],
            &[perm::CONTEST_VIEW_ALL, perm::CONTEST_UPDATE],
        ))
        .await
        .unwrap();
    let sysadmin = state
        .sessions
        .issue_session(&test_session(53, "sysadmin", &["sysadmin"], &[]))
        .await
        .unwrap();
    let (governance, logger, worker, _records) = governance();
    let tiers = RouteTiers {
        public: Router::new(),
        optional_auth: Some(Router::new().nest(
            "/api",
            rhenium_contest::contest_optional_routes::<UserRouteState>(),
        )),
        authenticated: Router::new()
            .nest(
                "/api",
                rhenium_contest::contest_authenticated_routes::<UserRouteState>(),
            )
            .nest(
                "/api/admin",
                rhenium_contest::admin_routes::<UserRouteState>(),
            ),
        authenticated_uploads: Some(Router::new().nest(
            "/api",
            rhenium_contest::upload_authenticated_routes::<UserRouteState>(),
        )),
        authenticated_testcase_uploads: None,
        admin_monitor: Router::new(),
    };
    let app = assemble_five_tier_router(
        state.clone(),
        state.sessions.clone(),
        tiers,
        governance,
        8192,
        8192,
    );

    for (method, path) in [
        ("POST", "/api/contests/1/join"),
        ("GET", "/api/contests/1/clarifications"),
        ("POST", "/api/contests/1/clarifications"),
        ("GET", "/api/admin/contests"),
        ("POST", "/api/admin/contests"),
        ("POST", "/api/admin/contests/users/resolve"),
        ("POST", "/api/admin/uploads/contest"),
    ] {
        let response = response_for(&app, method, path, None, None).await;
        assert_eq!(
            response.status(),
            StatusCode::UNAUTHORIZED,
            "{method} {path}"
        );
        assert_eq!(json_body(response).await["code"], "AUTH_UNAUTHORIZED");
        assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 0);
    }

    for (method, path) in [
        ("POST", "/api/admin/contests"),
        ("PUT", "/api/admin/contests/1"),
        ("POST", "/api/admin/contests/1/participants"),
        ("DELETE", "/api/admin/contests/1/participants/2"),
        ("PUT", "/api/admin/contests/1/collaborators"),
        ("POST", "/api/admin/contests/1/announcements"),
        ("PUT", "/api/admin/contests/1/announcements/2"),
        ("DELETE", "/api/admin/contests/1/announcements/2"),
        ("PUT", "/api/admin/contests/1/clarifications/2/status"),
        ("POST", "/api/admin/uploads/contest"),
    ] {
        let response = response_for(&app, method, path, Some(&ordinary.token), None).await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{method} {path}");
        assert_eq!(json_body(response).await["code"], "PERM_FORBIDDEN");
        assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 0);
    }

    for (method, path) in [
        ("POST", "/api/admin/contests/users/resolve"),
        ("GET", "/api/admin/contests"),
        ("GET", "/api/admin/contests/1"),
        ("GET", "/api/admin/contests/1/participants"),
        ("GET", "/api/admin/contests/1/statistics"),
    ] {
        let response = response_for(&app, method, path, Some(&ordinary.token), None).await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{method} {path}");
        assert_eq!(json_body(response).await["code"], "PERM_FORBIDDEN");
        assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 0);
    }

    let cannot_create = response_for(
        &app,
        "POST",
        "/api/admin/contests",
        Some(&collaborator.token),
        None,
    )
    .await;
    assert_eq!(cannot_create.status(), StatusCode::FORBIDDEN);
    assert_eq!(json_body(cannot_create).await["code"], "PERM_FORBIDDEN");
    assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 0);

    let no_delete = response_for(
        &app,
        "DELETE",
        "/api/admin/contests/1",
        Some(&sysadmin.token),
        None,
    )
    .await;
    assert_eq!(no_delete.status(), StatusCode::METHOD_NOT_ALLOWED);

    let document: Value = serde_json::to_value(super::openapi::ApiDoc::openapi()).unwrap();
    let paths = document["paths"].as_object().unwrap();
    let protected_security = json!([{"bearer_auth": []}, {"cookie_auth": []}]);
    let optional = [
        ("get", "/api/contests"),
        ("get", "/api/contests/{id}"),
        ("get", "/api/contests/{id}/problems"),
        ("get", "/api/contests/{id}/problems/{seq}"),
        ("get", "/api/contests/{id}/announcements"),
        ("get", "/api/contests/{id}/rank"),
    ];
    for (method, path) in optional {
        assert_eq!(
            paths[path][method]["security"], protected_security,
            "{method} {path}"
        );
    }
    let protected = [
        ("post", "/api/contests/{id}/join"),
        ("get", "/api/contests/{id}/clarifications"),
        ("post", "/api/contests/{id}/clarifications"),
        ("get", "/api/contests/{id}/clarifications/{thread_id}"),
        (
            "post",
            "/api/contests/{id}/clarifications/{thread_id}/messages",
        ),
        ("get", "/api/admin/contests"),
        ("get", "/api/admin/contests/{id}"),
        ("post", "/api/admin/contests"),
        ("put", "/api/admin/contests/{id}"),
        ("post", "/api/admin/contests/users/resolve"),
        ("get", "/api/admin/contests/{id}/participants"),
        ("post", "/api/admin/contests/{id}/participants"),
        ("delete", "/api/admin/contests/{id}/participants/{user_id}"),
        ("put", "/api/admin/contests/{id}/collaborators"),
        ("post", "/api/admin/contests/{id}/announcements"),
        (
            "put",
            "/api/admin/contests/{id}/announcements/{announcement_id}",
        ),
        (
            "delete",
            "/api/admin/contests/{id}/announcements/{announcement_id}",
        ),
        (
            "put",
            "/api/admin/contests/{id}/clarifications/{thread_id}/status",
        ),
        ("get", "/api/admin/contests/{id}/statistics"),
        ("post", "/api/admin/uploads/contest"),
    ];
    for (method, path) in protected {
        assert_eq!(
            paths[path][method]["security"], protected_security,
            "{method} {path}"
        );
    }
    assert_eq!(optional.len(), 6);
    assert_eq!(protected.len(), 20);
    assert!(!paths.contains_key("/api/contest/ping"));
    assert!(!document["components"]["schemas"]
        .as_object()
        .unwrap()
        .contains_key("ContestSummaryDto"));
    assert!(!paths
        .get("/api/admin/contests/{id}")
        .unwrap()
        .as_object()
        .unwrap()
        .contains_key("delete"));
    let operation_count = paths
        .values()
        .map(|path| {
            path.as_object()
                .unwrap()
                .values()
                .filter(|operation| {
                    operation
                        .as_object()
                        .is_some_and(|fields| fields.contains_key("operationId"))
                })
                .count()
        })
        .sum::<usize>();
    assert_eq!(operation_count, 110);
    let schemas = document["components"]["schemas"].as_object().unwrap();
    assert!(!schemas.contains_key("Value"));
    assert_schema_refs_resolve(&document, schemas);
    assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 0);
    drop(app);
    drop(logger);
    worker.shutdown(Duration::from_secs(1)).await;
}

#[tokio::test]
async fn submission_route_factories_enforce_authentication_and_rejudge_permission() {
    let state = user_route_state().await;
    let (governance, logger, worker, _records) = governance();
    let tiers = RouteTiers {
        public: Router::new(),
        optional_auth: Some(Router::new().nest(
            "/api",
            rhenium_submission::submission_optional_routes::<UserRouteState>(),
        )),
        authenticated: Router::new()
            .nest(
                "/api",
                rhenium_submission::submission_authenticated_routes::<UserRouteState>(),
            )
            .nest(
                "/api/admin",
                rhenium_submission::admin_routes::<UserRouteState>(),
            ),
        authenticated_uploads: None,
        authenticated_testcase_uploads: None,
        admin_monitor: Router::new(),
    };
    let app = assemble_four_tier_router(
        state.clone(),
        state.sessions.clone(),
        tiers,
        governance,
        4096,
    );
    for path in ["/api/submissions", "/api/admin/rejudge"] {
        let response = response_for(&app, "POST", path, None, None).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "POST {path}");
        assert_eq!(json_body(response).await["code"], "AUTH_UNAUTHORIZED");
        assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 0);
    }

    for actor in [
        test_session(61, "ordinary", &["user"], &[]),
        test_session(
            62,
            "contest-collaborator",
            &["teacher"],
            &[perm::CONTEST_VIEW_ALL, perm::CONTEST_UPDATE],
        ),
    ] {
        let token = state.sessions.issue_session(&actor).await.unwrap();
        let response =
            response_for(&app, "POST", "/api/admin/rejudge", Some(&token.token), None).await;
        assert_eq!(
            response.status(),
            StatusCode::FORBIDDEN,
            "{}",
            actor.username
        );
        assert_eq!(json_body(response).await["code"], "PERM_FORBIDDEN");
        assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 0);
    }

    let response = response_for(&app, "GET", "/api/submissions?mine=true", None, None).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(json_body(response).await["code"], "AUTH_UNAUTHORIZED");
    let response = response_for(&app, "GET", "/api/submission/ping", None, None).await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);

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

    let missing = response_for(&app, "GET", "/api/authenticated/probe", None, None).await;
    assert_eq!(missing.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(json_body(missing).await["code"], "AUTH_UNAUTHORIZED");
    assert_eq!(counter.load(Ordering::SeqCst), 0);

    let invalid = response_for(
        &app,
        "GET",
        "/api/authenticated/probe",
        Some("invalid-token"),
        None,
    )
    .await;
    assert_eq!(invalid.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(json_body(invalid).await["code"], "AUTH_TOKEN_EXPIRED");

    let expired_response = response_for(
        &app,
        "GET",
        "/api/authenticated/probe",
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
            "/api/authenticated/probe",
            Some(&valid.token),
            None,
        )
        .await,
        response_for(
            &app,
            "GET",
            "/api/authenticated/probe",
            None,
            Some(&valid.token),
        )
        .await,
    ] {
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(json_body(response).await["data"], "authenticated");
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
    let old_response = response_for(
        &app,
        "GET",
        "/api/authenticated/probe",
        Some(&old.token),
        None,
    )
    .await;
    assert_eq!(old_response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(json_body(old_response).await["code"], "AUTH_TOKEN_EXPIRED");
    let new_response = response_for(
        &app,
        "GET",
        "/api/authenticated/probe",
        Some(&new.token),
        None,
    )
    .await;
    assert_eq!(new_response.status(), StatusCode::OK);
    assert_eq!(json_body(new_response).await["code"], "OK");
    sessions
        .revoke_user_sessions(UserId::new(42).unwrap())
        .await
        .unwrap();
    let revoked = response_for(
        &app,
        "GET",
        "/api/authenticated/probe",
        Some(&new.token),
        None,
    )
    .await;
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
        let response = response_for(&app, "GET", "/api/admin/monitor/system", token, None).await;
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
        let response = response_for(&app, "GET", "/api/admin/monitor/system", bearer, cookie).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(json_body(response).await["data"], "monitor system");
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
            response_for(&app, "GET", "/api/authenticated/probe", None, None).await;
        assert_eq!(missing_submission.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            json_body(missing_submission).await["code"],
            "AUTH_UNAUTHORIZED"
        );
        let authenticated_submission = response_for(
            &app,
            "GET",
            "/api/authenticated/probe",
            Some(&ordinary.token),
            None,
        )
        .await;
        assert_eq!(authenticated_submission.status(), StatusCode::OK);
        let authenticated_submission_body = json_body(authenticated_submission).await;
        assert_eq!(authenticated_submission_body["code"], "OK");
        assert_eq!(authenticated_submission_body["data"], "authenticated");
        let forbidden_monitor = response_for(
            &app,
            "GET",
            "/api/admin/monitor/system",
            Some(&ordinary.token),
            None,
        )
        .await;
        assert_eq!(forbidden_monitor.status(), StatusCode::FORBIDDEN);
        assert_eq!(json_body(forbidden_monitor).await["code"], "PERM_FORBIDDEN");
        let permitted_monitor = response_for(
            &app,
            "GET",
            "/api/admin/monitor/system",
            None,
            Some(&permitted.token),
        )
        .await;
        assert_eq!(permitted_monitor.status(), StatusCode::OK);
        let permitted_monitor_body = json_body(permitted_monitor).await;
        assert_eq!(permitted_monitor_body["code"], "OK");
        assert_eq!(permitted_monitor_body["data"], "monitor system");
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
    let missing_submission =
        response_for(&empty, "GET", "/api/authenticated/probe", None, None).await;
    assert_eq!(missing_submission.status(), StatusCode::NOT_FOUND);
    let missing_monitor =
        response_for(&empty, "GET", "/api/admin/monitor/system", None, None).await;
    assert_eq!(missing_monitor.status(), StatusCode::NOT_FOUND);
    drop(empty);
    drop(logger);
    worker.shutdown(Duration::from_secs(1)).await;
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
    fn from_ref(_: &UserRouteState) -> Self {
        Self::default()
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

#[tokio::test]
async fn production_login_wall_rejects_anonymous_business_routes_before_handlers() {
    let state = user_route_state().await;
    let (governance, logger, worker, _records) = governance();
    let tiers = RouteTiers {
        public: Router::new().route("/health", get(health)).nest(
            "/api/auth",
            rhenium_user::auth_public_routes::<UserRouteState>(),
        ),
        optional_auth: None,
        authenticated: Router::new()
            .route("/api-docs/openapi.json", get(openapi_json))
            .nest(
                "/api/users",
                rhenium_user::user_public_routes::<UserRouteState>(),
            )
            .nest("/api", rhenium_problem::public_routes::<UserRouteState>())
            .nest(
                "/api",
                rhenium_user::notice_public_routes::<UserRouteState>(),
            )
            .nest(
                "/api",
                rhenium_user::system_public_routes::<UserRouteState>(),
            )
            .nest(
                "/api",
                rhenium_user::upload_public_routes::<UserRouteState>(),
            )
            .nest(
                "/api",
                rhenium_user::issue_optional_routes::<UserRouteState>(),
            )
            .nest(
                "/api",
                rhenium_problem::problem_optional_routes::<UserRouteState>(),
            )
            .nest(
                "/api",
                rhenium_contest::contest_optional_routes::<UserRouteState>(),
            )
            .nest(
                "/api",
                rhenium_submission::submission_optional_routes::<UserRouteState>(),
            ),
        authenticated_uploads: None,
        authenticated_testcase_uploads: None,
        admin_monitor: Router::new(),
    };
    let app = assemble_five_tier_router(
        state.clone(),
        state.sessions.clone(),
        tiers,
        governance,
        4096,
        4096,
    );

    for path in [
        "/api/problems",
        "/api/submissions",
        "/api/contests",
        "/api/notices",
        "/api/system/config",
        "/api/users/rank",
        "/api-docs/openapi.json",
    ] {
        let response = response_for(&app, "GET", path, None, None).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "GET {path}");
        assert_eq!(json_body(response).await["code"], "AUTH_UNAUTHORIZED");
    }

    assert_eq!(
        response_for(&app, "GET", "/health", None, None)
            .await
            .status(),
        StatusCode::OK
    );
    for (method, path) in [
        ("POST", "/api/auth/login"),
        ("POST", "/api/auth/register"),
        ("POST", "/api/auth/logout"),
    ] {
        assert_ne!(
            response_for(&app, method, path, None, None).await.status(),
            StatusCode::UNAUTHORIZED,
            "{method} {path}"
        );
    }

    drop(app);
    drop(logger);
    worker.shutdown(Duration::from_secs(1)).await;
}

async fn user_route_probe(
    OptionalUser(user): OptionalUser,
    _request: axum::extract::Request,
    _next: axum::middleware::Next,
) -> ApiResponse<Value> {
    ApiResponse::ok(json!({"user_id": user.map(|session| session.user_id.get())}))
}

#[tokio::test]
async fn user_routes_merge_public_and_authenticated_paths_with_static_precedence() {
    let state = user_route_state().await;
    let issued = state
        .sessions
        .issue_session(&test_session(42, "user", &["user"], &[]))
        .await
        .unwrap();
    let (governance, logger, worker, _records) = governance();
    let tiers = RouteTiers {
        public: Router::new()
            .nest(
                "/api/auth",
                rhenium_user::auth_public_routes::<UserRouteState>(),
            )
            .nest(
                "/api/users",
                rhenium_user::user_public_routes::<UserRouteState>(),
            )
            .route_layer(axum::middleware::from_fn(user_route_probe)),
        optional_auth: None,
        authenticated: Router::new()
            .nest(
                "/api/users",
                rhenium_user::user_authenticated_routes::<UserRouteState>(),
            )
            .route_layer(axum::middleware::from_fn(user_route_probe)),
        authenticated_uploads: None,
        authenticated_testcase_uploads: None,
        admin_monitor: Router::new(),
    };
    let app = assemble_four_tier_router(
        state.clone(),
        state.sessions.clone(),
        tiers,
        governance,
        4096,
    );
    // The probe replaces business I/O after route matching and tier middleware.
    for (method, uri) in [
        ("POST", "/api/auth/login"),
        ("POST", "/api/auth/register"),
        ("POST", "/api/auth/logout"),
        ("GET", "/api/users/rank"),
        ("GET", "/api/users/42"),
    ] {
        for bearer in [None, Some("invalid-token")] {
            let response = response_for(&app, method, uri, bearer, None).await;
            assert_eq!(response.status(), StatusCode::OK, "{method} {uri}");
            assert_eq!(json_body(response).await["data"]["user_id"], Value::Null);
        }
    }
    for (method, uri) in [
        ("GET", "/api/users/me"),
        ("PUT", "/api/users/me"),
        ("PUT", "/api/users/me/password"),
        ("PUT", "/api/users/me/password/first"),
    ] {
        for bearer in [None, Some("invalid-token")] {
            let response = response_for(&app, method, uri, bearer, None).await;
            assert_eq!(
                response.status(),
                StatusCode::UNAUTHORIZED,
                "{method} {uri}"
            );
        }
        for (bearer, cookie) in [
            (Some(issued.token.as_str()), None),
            (None, Some(issued.token.as_str())),
        ] {
            let response = response_for(&app, method, uri, bearer, cookie).await;
            assert_eq!(response.status(), StatusCode::OK, "{method} {uri}");
            assert_eq!(json_body(response).await["data"]["user_id"], 42);
        }
    }
    assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 0);
    drop(app);
    drop(logger);
    worker.shutdown(Duration::from_secs(1)).await;
}

#[tokio::test]
async fn user_admin_permissions_and_monitor_protection_remain_independent() {
    let state = user_route_state().await;
    let ordinary = state
        .sessions
        .issue_session(&test_session(1, "ordinary", &["user"], &[]))
        .await
        .unwrap();
    let online = state
        .sessions
        .issue_session(&test_session(
            2,
            "online",
            &["teacher"],
            &[perm::ONLINE_VIEW],
        ))
        .await
        .unwrap();
    let monitor = state
        .sessions
        .issue_session(&test_session(
            3,
            "monitor",
            &["teacher"],
            &[perm::MONITOR_VIEW],
        ))
        .await
        .unwrap();
    let sysadmin = state
        .sessions
        .issue_session(&test_session(4, "sysadmin", &["sysadmin"], &[]))
        .await
        .unwrap();
    let (governance, logger, worker, _records) = governance();
    let tiers = RouteTiers {
        public: Router::new(),
        optional_auth: None,
        authenticated: Router::new()
            .nest("/api/admin", rhenium_user::admin_routes::<UserRouteState>()),
        authenticated_uploads: Some(Router::new().nest(
            "/api",
            rhenium_user::upload_authenticated_routes::<UserRouteState>(),
        )),
        authenticated_testcase_uploads: None,
        admin_monitor: Router::new().nest(
            "/api/admin/monitor",
            rhenium_monitor::admin_routes::<UserRouteState>(),
        ),
    };
    let app = assemble_four_tier_router(
        state.clone(),
        state.sessions.clone(),
        tiers,
        governance,
        4096,
    );
    for (method, uri) in [
        ("GET", "/api/admin/users?page=bad"),
        ("POST", "/api/admin/users"),
        ("POST", "/api/admin/users/import"),
        ("PUT", "/api/admin/users/bad"),
        ("GET", "/api/admin/roles"),
        ("GET", "/api/admin/roles/bad/permissions"),
        ("PUT", "/api/admin/roles/bad/permissions"),
        ("GET", "/api/admin/roles/bad/users"),
        ("PUT", "/api/admin/users/bad/roles"),
        ("GET", "/api/admin/permissions"),
        ("GET", "/api/admin/online-users"),
        ("DELETE", "/api/admin/online-users/bad"),
        ("GET", "/api/admin/login-logs?size=bad"),
        ("GET", "/api/admin/login-logs/stats"),
        ("GET", "/api/admin/users/bad/ip-strategy"),
        ("PUT", "/api/admin/users/bad/ip-strategy"),
        ("POST", "/api/admin/ip-strategies/import/parse"),
        ("POST", "/api/admin/ip-strategies/import"),
        ("GET", "/api/admin/notices?page=bad"),
        ("DELETE", "/api/admin/issues/bad"),
        ("PUT", "/api/admin/system-configs/site.basic"),
        ("POST", "/api/admin/uploads/site"),
    ] {
        for (token, status, code) in [
            (None, StatusCode::UNAUTHORIZED, "AUTH_UNAUTHORIZED"),
            (
                Some("invalid-token"),
                StatusCode::UNAUTHORIZED,
                "AUTH_TOKEN_EXPIRED",
            ),
            (
                Some(ordinary.token.as_str()),
                StatusCode::FORBIDDEN,
                "PERM_FORBIDDEN",
            ),
            (
                Some(monitor.token.as_str()),
                StatusCode::FORBIDDEN,
                "PERM_FORBIDDEN",
            ),
        ] {
            let response = response_for(&app, method, uri, token, None).await;
            assert_eq!(response.status(), status, "{method} {uri}");
            assert_eq!(json_body(response).await["code"], code, "{method} {uri}");
        }
    }
    assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 0);
    for (token, uri, status) in [
        (&online.token, "/api/admin/online-users", StatusCode::OK),
        (
            &online.token,
            "/api/admin/monitor/system",
            StatusCode::FORBIDDEN,
        ),
        (&sysadmin.token, "/api/admin/online-users", StatusCode::OK),
    ] {
        for (bearer, cookie) in [(Some(token.as_str()), None), (None, Some(token.as_str()))] {
            assert_eq!(
                response_for(&app, "GET", uri, bearer, cookie)
                    .await
                    .status(),
                status,
                "{uri}"
            );
        }
    }
    assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 0);
    for (method, uri, expected_status) in [
        (
            "GET",
            "/api/admin/notices?page=bad",
            StatusCode::BAD_REQUEST,
        ),
        ("DELETE", "/api/admin/issues/bad", StatusCode::BAD_REQUEST),
        (
            "PUT",
            "/api/admin/system-configs/%FF",
            StatusCode::BAD_REQUEST,
        ),
        ("POST", "/api/admin/uploads/site", StatusCode::BAD_REQUEST),
    ] {
        let response = response_for(&app, method, uri, Some(&sysadmin.token), None).await;
        assert_eq!(response.status(), expected_status, "{uri}");
    }
    assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 4);
    drop(app);
    drop(logger);
    worker.shutdown(Duration::from_secs(1)).await;
}

#[tokio::test]
async fn user_admin_method_permissions_and_role_prefix_run_before_handler_extraction() {
    let state = user_route_state().await;
    let (governance, logger, worker, _records) = governance();
    let tiers = RouteTiers {
        public: Router::new(),
        optional_auth: None,
        authenticated: Router::new()
            .nest("/api/admin", rhenium_user::admin_routes::<UserRouteState>()),
        authenticated_uploads: None,
        authenticated_testcase_uploads: None,
        admin_monitor: Router::new(),
    };
    let app = assemble_four_tier_router(
        state.clone(),
        state.sessions.clone(),
        tiers,
        governance,
        4096,
    );
    for (permission, method, uri) in [
        (perm::USER_VIEW_ALL, "POST", "/api/admin/users"),
        (perm::USER_CREATE, "GET", "/api/admin/users"),
        (
            perm::ROLE_VIEW_ALL,
            "PUT",
            "/api/admin/roles/bad/permissions",
        ),
        (perm::ROLE_UPDATE, "GET", "/api/admin/roles/bad/permissions"),
        (
            perm::WHITELIST_VIEW,
            "PUT",
            "/api/admin/users/bad/ip-strategy",
        ),
        (
            perm::WHITELIST_MANAGE,
            "GET",
            "/api/admin/users/bad/ip-strategy",
        ),
        ("role:viewing", "GET", "/api/admin/roles"),
    ] {
        let issued = state
            .sessions
            .issue_session(&test_session(42, "admin", &["teacher"], &[permission]))
            .await
            .unwrap();
        let response = response_for(&app, method, uri, Some(&issued.token), None).await;
        assert_eq!(
            response.status(),
            StatusCode::FORBIDDEN,
            "{permission} {method} {uri}"
        );
        assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 0);
    }
    for permission in [perm::ROLE_VIEW, perm::ROLE_VIEW_ALL] {
        let issued = state
            .sessions
            .issue_session(&test_session(42, "admin", &["teacher"], &[permission]))
            .await
            .unwrap();
        let before = state.pool_extractions.load(Ordering::SeqCst);
        let response =
            response_for(&app, "GET", "/api/admin/roles", Some(&issued.token), None).await;
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(state.pool_extractions.load(Ordering::SeqCst), before + 1);
    }
    drop(app);
    drop(logger);
    worker.shutdown(Duration::from_secs(1)).await;
}

#[tokio::test]
async fn actual_monitor_routes_enforce_read_and_manage_permissions_before_extractors() {
    let state = user_route_state().await;
    let ordinary = state
        .sessions
        .issue_session(&test_session(90, "ordinary", &["user"], &[]))
        .await
        .unwrap();
    let viewer = state
        .sessions
        .issue_session(&test_session(
            91,
            "viewer",
            &["teacher"],
            &[perm::MONITOR_VIEW],
        ))
        .await
        .unwrap();
    let (governance, logger, worker, _) = governance();
    let tiers = RouteTiers {
        public: Router::new(),
        optional_auth: None,
        authenticated: Router::new(),
        authenticated_uploads: None,
        authenticated_testcase_uploads: None,
        admin_monitor: Router::new().nest(
            "/api/admin/monitor",
            rhenium_monitor::admin_routes::<UserRouteState>(),
        ),
    };
    let app = assemble_four_tier_router(
        state.clone(),
        state.sessions.clone(),
        tiers,
        governance,
        4096,
    );
    for (method, path) in [
        ("GET", "system"),
        ("GET", "overview"),
        ("GET", "stuck-submissions"),
        ("GET", "errors"),
        ("GET", "errors/1"),
        ("PATCH", "errors/1/resolve"),
        ("POST", "errors/resolve-batch"),
        ("GET", "operation-logs"),
    ] {
        let uri = format!("/api/admin/monitor/{path}");
        for (token, status, code) in [
            (None, StatusCode::UNAUTHORIZED, "AUTH_UNAUTHORIZED"),
            (
                Some(ordinary.token.as_str()),
                StatusCode::FORBIDDEN,
                "PERM_FORBIDDEN",
            ),
        ] {
            let response = response_for(&app, method, &uri, token, None).await;
            assert_eq!(response.status(), status, "{method} {uri}");
            assert_eq!(json_body(response).await["code"], code);
        }
    }
    for (method, path) in [
        ("PATCH", "errors/1/resolve"),
        ("POST", "errors/resolve-batch"),
    ] {
        let response = response_for(
            &app,
            method,
            &format!("/api/admin/monitor/{path}"),
            Some(&viewer.token),
            None,
        )
        .await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert_eq!(json_body(response).await["code"], "PERM_FORBIDDEN");
    }
    assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 0);
    for token in [None, Some(viewer.token.as_str())] {
        let response = response_for(&app, "GET", "/api/admin/monitor/ping", token, None).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
    drop(app);
    drop(logger);
    worker.shutdown(Duration::from_secs(1)).await;
}
