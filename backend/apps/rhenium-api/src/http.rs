use std::net::{IpAddr, SocketAddr};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::header::{self, HeaderName, HeaderValue};
use axum::http::{HeaderMap, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::Json;
use axum::Router;
use rhenium_auth::{AuthenticatedUserId, RequestTransport};
use rhenium_core::{
    resolve_request_id, ApiResponse, ErrorCode, InternalErrorDiagnostic, RequestContext,
};
use rhenium_infra::config::HttpConfig;
use rhenium_infra::error_log::{ErrorLevel, ErrorService, SystemErrorLogger, SystemErrorRecord};
use rhenium_infra::metrics::ApiMetrics;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::trace::TraceLayer;
use tracing::field::Empty;
use tracing::Instrument;

#[derive(Clone)]
pub struct HttpGovernance {
    error_logger: SystemErrorLogger,
    metrics: ApiMetrics,
    trust_proxy_headers: bool,
    cors_allowed_origins: Vec<HeaderValue>,
    request_timeout: Duration,
    max_body_bytes: usize,
}

impl HttpGovernance {
    pub fn from_config(
        config: &HttpConfig,
        error_logger: SystemErrorLogger,
        metrics: ApiMetrics,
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
            metrics,
            trust_proxy_headers: config.trust_proxy_headers,
            cors_allowed_origins,
            request_timeout: Duration::from_secs(config.request_timeout_secs),
            max_body_bytes: config.max_body_bytes,
        })
    }

    pub fn max_body_bytes(&self) -> usize {
        self.max_body_bytes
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
            metrics: ApiMetrics::new(),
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

#[cfg(test)]
pub fn apply_http_governance(router: Router, governance: HttpGovernance) -> Router {
    let max_body_bytes = governance.max_body_bytes;
    let router = router
        .layer(axum::extract::DefaultBodyLimit::max(max_body_bytes))
        .layer(tower_http::limit::RequestBodyLimitLayer::new(
            max_body_bytes,
        ));
    apply_http_governance_without_body_limit(router, governance)
}

pub fn apply_http_governance_without_body_limit(
    router: Router,
    governance: HttpGovernance,
) -> Router {
    let cors_origins = governance.cors_allowed_origins.clone();
    let router = router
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
    let transport = request_transport(&request, governance.trust_proxy_headers);
    request.extensions_mut().insert(transport);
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
    let started = Instant::now();
    let result = rhenium_core::scope_trace_id(trace_id.clone(), async move {
        tokio::time::timeout(timeout, next.run(request))
            .instrument(span)
            .await
    })
    .await;
    let timed_out = result.is_err();
    let mut response = match result {
        Ok(response) => response,
        Err(_) => {
            tracing::warn!(trace_id = %trace_id, "HTTP request timed out");
            timeout_response(&trace_id)
        }
    };
    normalize_payload_too_large(&mut response, &trace_id);
    governance
        .metrics
        .record(response.status().as_u16(), started.elapsed(), timed_out);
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

fn request_transport(request: &Request<Body>, trust_proxy_headers: bool) -> RequestTransport {
    let forwarded_proto = trust_proxy_headers
        .then(|| {
            request
                .headers()
                .get_all("x-forwarded-proto")
                .iter()
                .filter_map(|value| std::str::from_utf8(value.as_bytes()).ok())
                .flat_map(|value| value.split(','))
                .map(str::trim)
                .find(|value| !value.is_empty())
        })
        .flatten();
    let is_https = match forwarded_proto {
        Some(proto) if proto.eq_ignore_ascii_case("https") => true,
        Some(proto) if proto.eq_ignore_ascii_case("http") => false,
        _ => request
            .uri()
            .scheme_str()
            .is_some_and(|scheme| scheme.eq_ignore_ascii_case("https")),
    };
    RequestTransport { is_https }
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
#[path = "http_tests.rs"]
mod http_tests;
