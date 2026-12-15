use crate::{executor::JudgeExecutor, sandbox::SandboxClient};
use axum::{
    body::{to_bytes, Body},
    extract::{Json, State},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
    Router,
};
use rhenium_core::{response::ApiResponse, AppResult, ErrorCode};
use serde::{Deserialize, Serialize};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;
use tokio::sync::Mutex;

#[derive(Clone)]
pub struct HttpState {
    pub executor: JudgeExecutor,
    pub sandbox: Arc<dyn SandboxClient>,
    pub internal_token: Option<String>,
    pub node_id: String,
    pub max_concurrency: usize,
    pub started: Instant,
    probe: Arc<Mutex<Option<(Instant, bool)>>>,
}

#[derive(Debug, Serialize)]
pub struct JudgerMetrics {
    pub available_sandbox_permits: usize,
    pub max_concurrency: usize,
    pub active_tasks: usize,
    pub uptime_secs: u64,
    pub memory_used_mb: f64,
    pub go_judge_reachable: bool,
    pub node_id: String,
}
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompileRequest {
    pub code: String,
    pub language: String,
}
#[derive(Debug, Serialize)]
pub struct DryRunCompileResult {
    pub ok: bool,
    pub compile_output: Option<String>,
}

impl HttpState {
    pub fn new(
        executor: JudgeExecutor,
        sandbox: Arc<dyn SandboxClient>,
        internal_token: Option<String>,
        node_id: String,
        max_concurrency: usize,
    ) -> Self {
        Self {
            executor,
            sandbox,
            internal_token,
            node_id,
            max_concurrency,
            started: Instant::now(),
            probe: Arc::new(Mutex::new(None)),
        }
    }
}

pub fn router(state: HttpState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/metrics/system", get(metrics_system))
        .route("/internal/compile-spj", post(compile_spj))
        .route("/internal/compile-interactive", post(compile_interactive))
        .with_state(state)
}
async fn health() -> AppResult<ApiResponse<&'static str>> {
    Ok(ApiResponse::ok("judger healthy"))
}
pub async fn metrics_system(
    State(state): State<HttpState>,
) -> AppResult<ApiResponse<JudgerMetrics>> {
    let reachable = probe(&state).await;
    let value = JudgerMetrics {
        available_sandbox_permits: state.executor.available_permits(),
        max_concurrency: state.max_concurrency,
        active_tasks: state.executor.active_tasks(),
        uptime_secs: state.started.elapsed().as_secs(),
        memory_used_mb: memory_used_mb().await,
        go_judge_reachable: reachable,
        node_id: state.node_id.clone(),
    };
    Ok(ApiResponse::ok(value))
}
async fn probe(state: &HttpState) -> bool {
    let cached = *state.probe.lock().await;
    if let Some((at, value)) = cached {
        if at.elapsed() < Duration::from_secs(5) {
            return value;
        }
    }
    let value = tokio::time::timeout(Duration::from_secs(1), state.sandbox.ping_version())
        .await
        .is_ok_and(|result| result.unwrap_or(false));
    *state.probe.lock().await = Some((Instant::now(), value));
    value
}
async fn memory_used_mb() -> f64 {
    let Ok(status) = tokio::fs::read_to_string("/proc/self/status").await else {
        return 0.0;
    };
    status
        .lines()
        .find_map(|line| {
            line.strip_prefix("VmRSS:")
                .and_then(|value| value.split_whitespace().next())
                .and_then(|value| value.parse::<u64>().ok())
        })
        .map_or(0.0, |kb| kb as f64 / 1024.0)
}
pub async fn compile_spj(
    State(state): State<HttpState>,
    headers: HeaderMap,
    body: Body,
) -> (StatusCode, Json<ApiResponse<DryRunCompileResult>>) {
    compile(state, headers, body).await
}
pub async fn compile_interactive(
    State(state): State<HttpState>,
    headers: HeaderMap,
    body: Body,
) -> (StatusCode, Json<ApiResponse<DryRunCompileResult>>) {
    compile(state, headers, body).await
}
async fn compile(
    state: HttpState,
    headers: HeaderMap,
    body: Body,
) -> (StatusCode, Json<ApiResponse<DryRunCompileResult>>) {
    if state.internal_token.as_deref().is_none_or(str::is_empty) {
        return error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            ErrorCode::ServiceUnavailable,
            "internal token is not configured",
        );
    }
    let Some(supplied) = headers
        .get("X-Internal-Token")
        .and_then(|value| value.to_str().ok())
    else {
        return error_response(
            StatusCode::UNAUTHORIZED,
            ErrorCode::AuthUnauthorized,
            "unauthorized",
        );
    };
    let expected = state.internal_token.as_deref().unwrap_or_default();
    if !bool::from(expected.as_bytes().ct_eq(supplied.as_bytes())) {
        return error_response(
            StatusCode::UNAUTHORIZED,
            ErrorCode::AuthUnauthorized,
            "unauthorized",
        );
    }
    if headers
        .get("Content-Length")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<usize>().ok())
        .is_some_and(|length| length > 128 * 1024)
    {
        return error_response(
            StatusCode::BAD_REQUEST,
            ErrorCode::ValidationFailed,
            "request body too large",
        );
    }
    let body = match to_bytes(body, 128 * 1024).await {
        Ok(body) => body,
        Err(_) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                ErrorCode::ValidationFailed,
                "invalid request body",
            )
        }
    };
    let request: CompileRequest = match serde_json::from_slice(&body) {
        Ok(request) => request,
        Err(_) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                ErrorCode::ValidationFailed,
                "invalid request body",
            )
        }
    };
    if request.code.is_empty() || request.code.len() > 65_536 || request.code.contains('\0') {
        return error_response(
            StatusCode::BAD_REQUEST,
            ErrorCode::ValidationFailed,
            "invalid code",
        );
    }
    if !state.executor.supports_spj_language(&request.language) {
        return error_response(
            StatusCode::BAD_REQUEST,
            ErrorCode::ValidationFailed,
            "unsupported checker language",
        );
    }
    match state
        .executor
        .compile_dry_run(&request.language, &request.code)
        .await
    {
        Ok(Ok(output)) => (
            StatusCode::OK,
            Json(ApiResponse::ok(DryRunCompileResult {
                ok: true,
                compile_output: output.map(|text| crate::executor::sanitize_payload(&text, 16_384)),
            })),
        ),
        Ok(Err(diagnostic)) => (
            StatusCode::OK,
            Json(ApiResponse::ok(DryRunCompileResult {
                ok: false,
                compile_output: Some(crate::executor::sanitize_payload(&diagnostic, 16_384)),
            })),
        ),
        Err(_) => error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            ErrorCode::ServiceUnavailable,
            "compiler service unavailable",
        ),
    }
}
fn error_response(
    status: StatusCode,
    code: ErrorCode,
    message: &str,
) -> (StatusCode, Json<ApiResponse<DryRunCompileResult>>) {
    (
        status,
        Json(ApiResponse {
            code,
            message: message.to_owned(),
            data: None,
            trace_id: rhenium_core::current_or_new_trace_id(),
        }),
    )
}
