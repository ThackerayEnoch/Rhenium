use std::{fmt, sync::Arc, time::Duration};

use axum::{
    extract::{rejection::JsonRejection, FromRef, State},
    middleware,
    routing::post,
    Json, Router,
};
use reqwest::{
    header::{HeaderValue, InvalidHeaderValue},
    StatusCode,
};
use rhenium_auth::{perm, require_permission_middleware};
use rhenium_core::{ApiResponse, AppError, AppResult, ErrorCode};
use serde::{Deserialize, Serialize};
use tokio::sync::Semaphore;
use utoipa::ToSchema;

const MAX_CONCURRENT_COMPILES: usize = 8;

#[derive(Clone)]
pub struct JudgerCompileClient {
    client: reqwest::Client,
    base_url: String,
    internal_token: Option<String>,
    permits: Arc<Semaphore>,
}

impl fmt::Debug for JudgerCompileClient {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("JudgerCompileClient")
            .field("internal_token", &"[REDACTED]")
            .finish_non_exhaustive()
    }
}

impl JudgerCompileClient {
    pub fn new(base_url: &str, internal_token: Option<String>) -> AppResult<Self> {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(35))
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .build()
            .map_err(|_| AppError::internal("failed to initialize judger compile HTTP client"))?;
        Ok(Self {
            client,
            base_url: base_url.trim_end_matches('/').to_owned(),
            internal_token,
            permits: Arc::new(Semaphore::new(MAX_CONCURRENT_COMPILES)),
        })
    }

    async fn compile(
        &self,
        path: &'static str,
        request: Result<Json<CompileCheckerRequest>, JsonRejection>,
    ) -> AppResult<CompileCheckerResponse> {
        let token = self
            .internal_token
            .as_deref()
            .filter(|token| !token.is_empty())
            .ok_or_else(|| {
                AppError::biz(
                    ErrorCode::ServiceUnavailable,
                    "judger compile service is not configured",
                )
            })?;
        let Json(request) = request.map_err(|_| invalid_checker())?;
        if !valid_field(&request.code, 65_536) || !valid_field(&request.language, 64) {
            return Err(invalid_checker());
        }

        let _permit = self.permits.try_acquire().map_err(|_| unavailable())?;
        let mut token = HeaderValue::from_str(token).map_err(|_: InvalidHeaderValue| {
            tracing::warn!(path, "Invalid judger compile token header");
            unavailable()
        })?;
        token.set_sensitive(true);
        let response = self
            .client
            .post(format!("{}{path}", self.base_url))
            .header("X-Internal-Token", token)
            .json(&request)
            .send()
            .await
            .map_err(|error| {
                tracing::warn!(
                    path,
                    timeout = error.is_timeout(),
                    "Judger compile HTTP request failed"
                );
                unavailable()
            })?;
        match response.status() {
            StatusCode::OK => response
                .json::<ApiResponse<CompileCheckerResponse>>()
                .await
                .ok()
                .and_then(|envelope| envelope.data)
                .ok_or_else(|| {
                    tracing::warn!(path, "Invalid judger compile response");
                    unavailable()
                }),
            StatusCode::BAD_REQUEST => Err(invalid_checker()),
            status => {
                tracing::warn!(
                    path,
                    status = status.as_u16(),
                    "Judger compile returned an unexpected status"
                );
                Err(unavailable())
            }
        }
    }
}

fn valid_field(value: &str, max_bytes: usize) -> bool {
    value.len() <= max_bytes && !value.trim().is_empty() && !value.contains('\0')
}

fn invalid_checker() -> AppError {
    AppError::biz(
        ErrorCode::ValidationFailed,
        "invalid checker language or code",
    )
}

fn unavailable() -> AppError {
    AppError::biz(
        ErrorCode::ServiceUnavailable,
        "judger compile service is unavailable",
    )
}

#[derive(Debug, Deserialize, Serialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CompileCheckerRequest {
    pub code: String,
    pub language: String,
}

#[derive(Debug, Deserialize, Serialize, ToSchema)]
pub struct CompileCheckerResponse {
    pub ok: bool,
    pub compile_output: Option<String>,
}

pub fn admin_routes<S>() -> Router<S>
where
    JudgerCompileClient: FromRef<S>,
    S: Clone + Send + Sync + 'static,
{
    Router::new()
        .route("/problems/compile-spj", post(compile_spj))
        .route("/problems/compile-interactive", post(compile_interactive))
        .route_layer(middleware::from_fn_with_state(
            perm::PROBLEM_UPDATE,
            require_permission_middleware,
        ))
}

#[utoipa::path(
    post,
    path = "/api/admin/problems/compile-spj",
    operation_id = "compile_spj",
    tag = "Problems",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    request_body = CompileCheckerRequest,
    responses((status = 200, body = ApiResponse<CompileCheckerResponse>))
)]
pub async fn compile_spj(
    State(client): State<JudgerCompileClient>,
    request: Result<Json<CompileCheckerRequest>, JsonRejection>,
) -> AppResult<Json<ApiResponse<CompileCheckerResponse>>> {
    client
        .compile("/internal/compile-spj", request)
        .await
        .map(|data| Json(ApiResponse::ok(data)))
}

#[utoipa::path(
    post,
    path = "/api/admin/problems/compile-interactive",
    operation_id = "compile_interactive",
    tag = "Problems",
    security(("bearer_auth" = []), ("cookie_auth" = [])),
    request_body = CompileCheckerRequest,
    responses((status = 200, body = ApiResponse<CompileCheckerResponse>))
)]
pub async fn compile_interactive(
    State(client): State<JudgerCompileClient>,
    request: Result<Json<CompileCheckerRequest>, JsonRejection>,
) -> AppResult<Json<ApiResponse<CompileCheckerResponse>>> {
    client
        .compile("/internal/compile-interactive", request)
        .await
        .map(|data| Json(ApiResponse::ok(data)))
}
