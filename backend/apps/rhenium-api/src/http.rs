use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use axum::body::Body;
use axum::extract::{ConnectInfo, DefaultBodyLimit, Request, State};
use axum::http::header::{self, HeaderName, HeaderValue};
use axum::http::{HeaderMap, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::Json;
use axum::Router;
use rhenium_auth::AuthenticatedUserId;
use rhenium_core::{
    resolve_request_id, ApiResponse, ErrorCode, InternalErrorDiagnostic, RequestContext,
};
use rhenium_infra::config::HttpConfig;
use rhenium_infra::error_log::{ErrorLevel, ErrorService, SystemErrorLogger, SystemErrorRecord};
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::trace::TraceLayer;
use tracing::field::Empty;
use tracing::Instrument;

#[derive(Clone)]
pub struct HttpGovernance {
    error_logger: SystemErrorLogger,
    trust_proxy_headers: bool,
    cors_allowed_origins: Vec<HeaderValue>,
    request_timeout: Duration,
    max_body_bytes: usize,
}

impl HttpGovernance {
    pub fn from_config(
        config: &HttpConfig,
        error_logger: SystemErrorLogger,
    ) -> rhenium_core::AppResult<Self> {
        let cors_allowed_origins = config
            .cors_allowed_origins
            .iter()
            .map(|origin| HeaderValue::from_str(origin))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| rhenium_core::AppError::internal("invalid HTTP configuration"))?;
        if config.request_timeout_secs == 0 || config.max_body_bytes == 0 {
            return Err(rhenium_core::AppError::internal(
                "invalid HTTP configuration",
            ));
        }
        Ok(Self {
            error_logger,
            trust_proxy_headers: config.trust_proxy_headers,
            cors_allowed_origins,
            request_timeout: Duration::from_secs(config.request_timeout_secs),
            max_body_bytes: config.max_body_bytes,
        })
    }

    #[cfg(test)]
    fn for_test(
        error_logger: SystemErrorLogger,
        trust_proxy_headers: bool,
        cors_allowed_origins: &[&str],
        request_timeout: Duration,
        max_body_bytes: usize,
    ) -> Self {
        Self {
            error_logger,
            trust_proxy_headers,
            cors_allowed_origins: cors_allowed_origins
                .iter()
                .filter_map(|origin| HeaderValue::from_str(origin).ok())
                .collect(),
            request_timeout,
            max_body_bytes,
        }
    }
}

pub fn apply_http_governance(router: Router, governance: HttpGovernance) -> Router {
    let max_body_bytes = governance.max_body_bytes;
    let cors_origins = governance.cors_allowed_origins.clone();
    let router = router
        .layer(DefaultBodyLimit::max(max_body_bytes))
        .layer(RequestBodyLimitLayer::new(max_body_bytes))
        .layer(TraceLayer::new_for_http())
        .layer(middleware::from_fn_with_state(
            governance,
            governance_middleware,
        ));
    let router = if cors_origins.is_empty() {
        router
    } else {
        router.layer(
            CorsLayer::new()
                .allow_origin(AllowOrigin::list(cors_origins))
                .allow_methods([
                    Method::GET,
                    Method::POST,
                    Method::PUT,
                    Method::PATCH,
                    Method::DELETE,
                    Method::OPTIONS,
                ])
                .allow_headers([
                    header::AUTHORIZATION,
                    header::CONTENT_TYPE,
                    HeaderName::from_static("x-request-id"),
                ])
                .expose_headers([HeaderName::from_static("x-request-id")])
                .allow_credentials(true),
        )
    };
    router.layer(middleware::from_fn(ensure_request_id_response_header))
}

async fn ensure_request_id_response_header(request: Request<Body>, next: Next) -> Response {
    let raw_request_id = request
        .headers()
        .get("x-request-id")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let mut response = next.run(request).await;
    if !response.headers().contains_key("x-request-id") {
        let trace_id = resolve_request_id(raw_request_id.as_deref());
        if let Ok(value) = HeaderValue::from_str(&trace_id) {
            response.headers_mut().insert("x-request-id", value);
        }
    }
    response
}

async fn governance_middleware(
    State(governance): State<HttpGovernance>,
    mut request: Request<Body>,
    next: Next,
) -> Response {
    let trace_id = resolve_request_id(
        request
            .headers()
            .get("x-request-id")
            .and_then(|value| value.to_str().ok()),
    );
    let peer_addr = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(address)| *address);
    let client_ip = extract_client_ip(request.headers(), peer_addr, governance.trust_proxy_headers);
    request.extensions_mut().insert(RequestContext {
        trace_id: trace_id.clone(),
        client_ip,
    });
    let method = request.method().to_string();
    let uri = request.uri().to_string();
    let timeout = governance.request_timeout;
    let span = tracing::info_span!(
        "http_request",
        trace_id = %trace_id,
        method = %method,
        uri = %uri,
        error = Empty,
    );
    let result = rhenium_core::scope_trace_id(trace_id.clone(), async move {
        tokio::time::timeout(timeout, next.run(request))
            .instrument(span)
            .await
    })
    .await;
    let mut response = match result {
        Ok(response) => response,
        Err(_) => {
            tracing::warn!(trace_id = %trace_id, "HTTP request timed out");
            timeout_response(&trace_id)
        }
    };
    normalize_payload_too_large(&mut response, &trace_id);
    record_internal_error(
        &mut response,
        &governance.error_logger,
        &trace_id,
        &method,
        &uri,
        client_ip,
    );
    if let Ok(value) = HeaderValue::from_str(&trace_id) {
        response.headers_mut().insert("x-request-id", value);
    }
    response
}

fn extract_client_ip(
    headers: &HeaderMap,
    peer_addr: Option<SocketAddr>,
    trust_proxy_headers: bool,
) -> Option<IpAddr> {
    if trust_proxy_headers {
        if let Some(address) = headers
            .get("x-real-ip")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.trim().parse().ok())
        {
            return Some(address);
        }
        if let Some(address) = headers
            .get("x-forwarded-for")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(',').next())
            .and_then(|value| value.trim().parse().ok())
        {
            return Some(address);
        }
    }
    peer_addr.map(|address| address.ip())
}

fn timeout_response(trace_id: &str) -> Response {
    (
        StatusCode::REQUEST_TIMEOUT,
        Json(ApiResponse::<()> {
            code: ErrorCode::ServiceUnavailable,
            message: "请求处理超时".to_owned(),
            data: None,
            trace_id: trace_id.to_owned(),
        }),
    )
        .into_response()
}

fn normalize_payload_too_large(response: &mut Response, trace_id: &str) {
    if response.status() == StatusCode::PAYLOAD_TOO_LARGE {
        *response = (
            StatusCode::PAYLOAD_TOO_LARGE,
            Json(ApiResponse::<()> {
                code: ErrorCode::BadRequest,
                message: "请求体超过大小限制".to_owned(),
                data: None,
                trace_id: trace_id.to_owned(),
            }),
        )
            .into_response();
    }
}

fn record_internal_error(
    response: &mut Response,
    logger: &SystemErrorLogger,
    trace_id: &str,
    method: &str,
    uri: &str,
    client_ip: Option<IpAddr>,
) {
    let user_id = response
        .extensions_mut()
        .remove::<AuthenticatedUserId>()
        .map(|marker| marker.0.get());
    let Some(diagnostic) = response
        .extensions_mut()
        .remove::<InternalErrorDiagnostic>()
    else {
        return;
    };
    let error_code = serde_json::to_value(diagnostic.error_code)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_else(|| "INTERNAL_ERROR".to_owned());
    let record = SystemErrorRecord::new(ErrorService::Api, "unhandled internal server error")
        .with_level(ErrorLevel::Error)
        .with_trace_id(diagnostic.trace_id)
        .with_error_code(error_code)
        .with_detail(diagnostic.detail)
        .with_context(serde_json::json!({
            "method": method,
            "uri": uri,
            "client_ip": client_ip.map(|address| address.to_string()),
            "user_id": user_id,
        }));
    if !logger.record(record) {
        tracing::warn!(trace_id, "Failed to enqueue internal HTTP error log");
    }
}

#[cfg(test)]
mod tests {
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
}
