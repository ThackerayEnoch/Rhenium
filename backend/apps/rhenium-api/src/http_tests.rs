use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::{to_bytes, Body};
use axum::extract::ConnectInfo;
use axum::http::{header, Request, StatusCode};
use axum::middleware;
use axum::routing::{get, post};
use axum::Router;
use rhenium_auth::{require_auth_middleware, AuthSession, AuthenticatedUserId, SessionStore};
use rhenium_core::UserId;
use rhenium_core::{ApiResponse, AppError, ErrorCode, RequestContext};
use rhenium_infra::error_log::{spawn_with_sink, SystemErrorLogWorker, SystemErrorRecord};
use tower::ServiceExt;

use super::{apply_http_governance, extract_client_ip, record_internal_error, HttpGovernance};

type Records = Arc<Mutex<Vec<SystemErrorRecord>>>;

fn logger() -> (
    rhenium_infra::error_log::SystemErrorLogger,
    SystemErrorLogWorker,
    Records,
) {
    let records = Arc::new(Mutex::new(Vec::new()));
    let sink_records = Arc::clone(&records);
    let (logger, worker) = spawn_with_sink(16, move |record| {
        let records = Arc::clone(&sink_records);
        async move {
            records
                .lock()
                .map_err(|error| error.to_string())?
                .push(record);
            Ok(())
        }
    });
    (logger, worker, records)
}

fn governance(logger: rhenium_infra::error_log::SystemErrorLogger) -> HttpGovernance {
    HttpGovernance::for_test(logger, true, &[], Duration::from_secs(2), 1024)
}

fn make_request(uri: &str) -> Request<Body> {
    Request::builder().uri(uri).body(Body::empty()).unwrap()
}

fn is_uuid_v7_string(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 36
        && [8, 13, 18, 23].iter().all(|index| bytes[*index] == b'-')
        && bytes[14] == b'7'
        && bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| [8, 13, 18, 23].contains(&index) || byte.is_ascii_hexdigit())
}

async fn json_body(response: axum::response::Response) -> serde_json::Value {
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn request_ids_are_shared_by_header_context_and_json() {
    let (logger, worker, _) = logger();
    let app = Router::new().route(
        "/",
        get(|context: RequestContext| async move { ApiResponse::ok(context.trace_id) }),
    );
    let app = apply_http_governance(app, governance(logger));
    let mut request = make_request("/");
    request
        .headers_mut()
        .insert("x-request-id", "client-id:42".parse().unwrap());
    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.headers()["x-request-id"], "client-id:42");
    let body = json_body(response).await;
    assert_eq!(body["trace_id"], "client-id:42");
    assert_eq!(body["data"], "client-id:42");

    for invalid in [Some("bad id"), None] {
        let mut request = make_request("/");
        if let Some(invalid) = invalid {
            request
                .headers_mut()
                .insert("x-request-id", invalid.parse().unwrap());
        }
        let response = app.clone().oneshot(request).await.unwrap();
        let header = response.headers()["x-request-id"]
            .to_str()
            .unwrap()
            .to_owned();
        assert!(is_uuid_v7_string(&header));
        let body = json_body(response).await;
        assert_eq!(body["trace_id"], header);
        assert_eq!(body["data"], header);
    }
    drop(app);
    worker.shutdown(Duration::from_secs(1)).await;
}

#[test]
fn client_ip_uses_proxy_precedence_and_peer_fallback() {
    let peer: SocketAddr = "192.0.2.9:8080".parse().unwrap();
    let mut headers = axum::http::HeaderMap::new();
    headers.insert(
        "x-forwarded-for",
        "198.51.100.1, 198.51.100.2".parse().unwrap(),
    );
    assert_eq!(
        extract_client_ip(&headers, Some(peer), true),
        Some("198.51.100.1".parse().unwrap())
    );
    headers.insert("x-real-ip", "203.0.113.8".parse().unwrap());
    assert_eq!(
        extract_client_ip(&headers, Some(peer), true),
        Some("203.0.113.8".parse().unwrap())
    );
    headers.insert("x-real-ip", "invalid".parse().unwrap());
    assert_eq!(
        extract_client_ip(&headers, Some(peer), true),
        Some("198.51.100.1".parse().unwrap())
    );
    headers.insert("x-forwarded-for", "invalid, 198.51.100.2".parse().unwrap());
    assert_eq!(
        extract_client_ip(&headers, Some(peer), true),
        Some(peer.ip())
    );
    assert_eq!(
        extract_client_ip(&headers, Some(peer), false),
        Some(peer.ip())
    );
}

#[tokio::test]
async fn middleware_uses_restored_client_ip_over_forwarded_chain() {
    let (logger, worker, _) = logger();
    let app = Router::new().route(
        "/",
        get(|context: RequestContext| async move {
            ApiResponse::ok(context.client_ip.map(|ip| ip.to_string()))
        }),
    );
    let app = apply_http_governance(app, governance(logger));

    for (real_ip, forwarded_for) in [
        ("8.8.8.8", "172.16.226.97, 8.8.8.8"),
        ("172.16.226.97", "10.2.3.4, 172.16.226.97"),
    ] {
        let request = Request::builder()
            .uri("/")
            .header("x-real-ip", real_ip)
            .header("x-forwarded-for", forwarded_for)
            .extension(ConnectInfo("192.0.2.4:9000".parse::<SocketAddr>().unwrap()))
            .body(Body::empty())
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(json_body(response).await["data"], real_ip);
    }
    drop(app);
    worker.shutdown(Duration::from_secs(1)).await;
}

#[tokio::test]
async fn middleware_reads_connect_info_when_proxy_headers_are_untrusted() {
    let (logger, worker, _) = logger();
    let app = Router::new().route(
        "/",
        get(|context: RequestContext| async move {
            ApiResponse::ok(context.client_ip.map(|ip| ip.to_string()))
        }),
    );
    let app = apply_http_governance(
        app,
        HttpGovernance::for_test(logger, false, &[], Duration::from_secs(1), 1024),
    );
    let mut request = make_request("/");
    request
        .extensions_mut()
        .insert(ConnectInfo("192.0.2.4:9000".parse::<SocketAddr>().unwrap()));
    request
        .headers_mut()
        .insert("x-real-ip", "203.0.113.4".parse().unwrap());
    let response = app.oneshot(request).await.unwrap();
    let body = json_body(response).await;
    assert_eq!(body["data"], "192.0.2.4");
    worker.shutdown(Duration::from_secs(1)).await;
}

#[tokio::test]
async fn internal_errors_are_redacted_and_written_to_error_sink() {
    let (logger, worker, records) = logger();
    let app = Router::new().route(
        "/private",
        get(|| async { Err::<(), _>(AppError::internal("pg secret")) }),
    );
    let app = apply_http_governance(app, governance(logger));
    let mut request = make_request("/private");
    request
        .headers_mut()
        .insert("x-request-id", "req-internal-1".parse().unwrap());
    request
        .headers_mut()
        .insert("x-real-ip", "203.0.113.7".parse().unwrap());
    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(response.headers()["x-request-id"], "req-internal-1");
    let body = json_body(response).await;
    assert_eq!(body["code"], "INTERNAL_ERROR");
    assert_eq!(body["trace_id"], "req-internal-1");
    assert!(!body.to_string().contains("pg secret"));
    worker.shutdown(Duration::from_secs(1)).await;
    let records = records.lock().unwrap();
    assert_eq!(records.len(), 1);
    let entry = &records[0];
    assert_eq!(entry.service.as_str(), "api");
    assert_eq!(entry.level.as_str(), "ERROR");
    assert_eq!(entry.trace_id.as_deref(), Some("req-internal-1"));
    assert_eq!(entry.error_code.as_deref(), Some("INTERNAL_ERROR"));
    assert_eq!(entry.detail.as_deref(), Some("pg secret"));
    assert_eq!(entry.context["method"], "GET");
    assert_eq!(entry.context["uri"], "/private");
    assert_eq!(entry.context["client_ip"], "203.0.113.7");
}

#[tokio::test]
async fn authenticated_and_anonymous_internal_errors_record_user_context() {
    let store = SessionStore::in_memory();
    let issued = store
        .issue_session(&AuthSession {
            login_ip: None,
            login_at: None,
            user_id: UserId::new(42).unwrap(),
            username: "user".to_owned(),
            roles: vec![],
            perms: vec![],
        })
        .await
        .unwrap();
    let protected = Router::new()
        .route(
            "/",
            get(|| async { Err::<(), _>(AppError::internal("hidden detail")) }),
        )
        .layer(middleware::from_fn_with_state(
            store,
            require_auth_middleware,
        ));
    let (logger, worker, records) = logger();
    let governance = governance(logger.clone());
    let app = apply_http_governance(protected, governance.clone());
    let anonymous_app = apply_http_governance(
        Router::new().route(
            "/",
            get(|| async { Err::<(), _>(AppError::internal("anonymous detail")) }),
        ),
        governance,
    );
    let request = Request::builder()
        .uri("/")
        .header("authorization", format!("Bearer {}", issued.token))
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    let body = json_body(response).await;
    assert_eq!(body["message"], "服务器内部错误，请凭 trace_id 联系管理员");
    let response = anonymous_app
        .clone()
        .oneshot(make_request("/"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    drop(app);
    drop(anonymous_app);
    drop(logger);
    worker.shutdown(Duration::from_secs(1)).await;
    assert_eq!(records.lock().unwrap()[0].context["user_id"], 42);
    assert_eq!(
        records.lock().unwrap()[1].context["user_id"],
        serde_json::Value::Null
    );
}

#[tokio::test]
async fn response_user_marker_is_removed_without_internal_diagnostic() {
    let (logger, worker, _) = logger();
    let mut response = axum::response::Response::new(Body::empty());
    response
        .extensions_mut()
        .insert(AuthenticatedUserId(UserId::new(42).unwrap()));
    record_internal_error(&mut response, &logger, "trace", "GET", "/", None);
    assert!(response.extensions().get::<AuthenticatedUserId>().is_none());
    drop(logger);
    worker.shutdown(Duration::from_secs(1)).await;
}

#[tokio::test]
async fn business_errors_are_not_written_to_error_sink() {
    let (logger, worker, records) = logger();
    let app = Router::new().route(
        "/bad",
        get(|| async { Err::<(), _>(AppError::biz(ErrorCode::BadRequest, "bad input")) }),
    );
    let app = apply_http_governance(app, governance(logger));
    let mut request = make_request("/bad");
    request
        .headers_mut()
        .insert("x-request-id", "req-business-1".parse().unwrap());
    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(response.headers()["x-request-id"], "req-business-1");
    let body = json_body(response).await;
    assert_eq!(body["trace_id"], "req-business-1");
    worker.shutdown(Duration::from_secs(1)).await;
    assert!(records.lock().unwrap().is_empty());
}

#[tokio::test]
async fn oversized_body_returns_standard_json_envelope() {
    let (logger, worker, _) = logger();
    let app = Router::new().route("/upload", post(|body: String| async move { body }));
    let app = apply_http_governance(
        app,
        HttpGovernance::for_test(logger, true, &[], Duration::from_secs(1), 32),
    );
    let request = Request::builder()
        .method("POST")
        .uri("/upload")
        .header("content-length", "64")
        .header("x-request-id", "req-large-1")
        .body(Body::from("x".repeat(64)))
        .unwrap();
    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert!(response.headers()[header::CONTENT_TYPE]
        .to_str()
        .unwrap()
        .starts_with("application/json"));
    assert_eq!(response.headers()["x-request-id"], "req-large-1");
    let body = json_body(response).await;
    assert_eq!(body["code"], "BAD_REQUEST");
    assert_eq!(body["trace_id"], "req-large-1");
    worker.shutdown(Duration::from_secs(1)).await;
}

#[tokio::test]
async fn timed_out_requests_return_standard_json_envelope() {
    let (logger, worker, _) = logger();
    let app = Router::new().route(
        "/slow",
        get(|| async {
            tokio::time::sleep(Duration::from_millis(200)).await;
            "late"
        }),
    );
    let app = apply_http_governance(
        app,
        HttpGovernance::for_test(logger, true, &[], Duration::from_millis(50), 1024),
    );
    let mut request = make_request("/slow");
    request
        .headers_mut()
        .insert("x-request-id", "req-timeout-1".parse().unwrap());
    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::REQUEST_TIMEOUT);
    assert_eq!(response.headers()["x-request-id"], "req-timeout-1");
    let body = json_body(response).await;
    assert_eq!(body["code"], "SERVICE_UNAVAILABLE");
    assert_eq!(body["trace_id"], "req-timeout-1");
    worker.shutdown(Duration::from_secs(1)).await;
}

#[tokio::test]
async fn cors_only_allows_configured_origins() {
    let (logger_instance, worker, _) = logger();
    let app = Router::new().route("/", get(|| async { "ok" }));
    let app = apply_http_governance(app, governance(logger_instance));
    let mut request = make_request("/");
    request
        .headers_mut()
        .insert("origin", "http://localhost:5173".parse().unwrap());
    let response = app.oneshot(request).await.unwrap();
    assert!(response
        .headers()
        .get("access-control-allow-origin")
        .is_none());
    worker.shutdown(Duration::from_secs(1)).await;

    let (logger_instance, worker, _) = logger();
    let app = Router::new().route("/", get(|| async { "ok" }));
    let app = apply_http_governance(
        app,
        HttpGovernance::for_test(
            logger_instance,
            true,
            &["http://localhost:5173"],
            Duration::from_secs(1),
            1024,
        ),
    );
    let mut request = make_request("/");
    request
        .headers_mut()
        .insert("origin", "http://localhost:5173".parse().unwrap());
    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(
        response.headers()["access-control-allow-origin"],
        "http://localhost:5173"
    );
    assert!(response.headers()["access-control-expose-headers"]
        .to_str()
        .unwrap()
        .contains("x-request-id"));
    let preflight = Request::builder()
        .method("OPTIONS")
        .uri("/")
        .header("origin", "http://localhost:5173")
        .header("access-control-request-method", "GET")
        .header("access-control-request-headers", "x-request-id")
        .header("x-request-id", "req-preflight-1")
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(preflight).await.unwrap();
    assert_eq!(response.headers()["x-request-id"], "req-preflight-1");
    let mut request = make_request("/");
    request
        .headers_mut()
        .insert("origin", "https://not-allowed.example".parse().unwrap());
    let response = app.oneshot(request).await.unwrap();
    assert!(response
        .headers()
        .get("access-control-allow-origin")
        .is_none());
    worker.shutdown(Duration::from_secs(1)).await;
}

#[tokio::test]
async fn governance_records_completed_and_timed_out_requests_in_shared_metrics() {
    let (logger, worker, _) = logger();
    let config = rhenium_infra::config::HttpConfig {
        request_timeout_secs: 1,
        ..Default::default()
    };
    let metrics = rhenium_infra::metrics::ApiMetrics::new();
    let mut governance = HttpGovernance::from_config(&config, logger, metrics.clone()).unwrap();
    governance.request_timeout = Duration::from_millis(20);
    let app = apply_http_governance(
        Router::new()
            .route("/ok", get(|| async { StatusCode::NO_CONTENT }))
            .route("/bad", get(|| async { StatusCode::BAD_REQUEST }))
            .route("/error", get(|| async { StatusCode::SERVICE_UNAVAILABLE }))
            .route(
                "/slow",
                get(|| async {
                    std::future::pending::<()>().await;
                }),
            ),
        governance,
    );
    for (path, status) in [("/ok", 204), ("/bad", 400), ("/error", 503), ("/slow", 408)] {
        assert_eq!(
            app.clone()
                .oneshot(make_request(path))
                .await
                .unwrap()
                .status()
                .as_u16(),
            status
        );
    }
    let snapshot = metrics.snapshot();
    assert_eq!(snapshot.total_requests, 4);
    assert_eq!(
        (
            snapshot.status_2xx,
            snapshot.status_4xx,
            snapshot.status_5xx
        ),
        (1, 2, 1)
    );
    assert_eq!(snapshot.timeouts, 1);
    assert_eq!(
        (
            snapshot.requests_5m,
            snapshot.errors_5xx_5m,
            snapshot.timeouts_5m
        ),
        (4, 1, 1)
    );
    assert_eq!(snapshot.latency_buckets.iter().sum::<u64>(), 4);
    drop(app);
    worker.shutdown(Duration::from_secs(1)).await;
}
