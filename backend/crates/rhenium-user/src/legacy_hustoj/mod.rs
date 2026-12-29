mod mysql_migrator;
mod session_file;

pub(crate) use mysql_migrator::ensure_local_match;
pub use mysql_migrator::{LegacyUser, LegacyUserSource, MySqlLegacyUserSource};

use crate::audit::{record_login_log, LoginLog};
use crate::auth::{dto::LoginUserDto, finish_login, LoginVerification};
use crate::config::read_registration_policy;
use axum::{
    extract::{FromRequest, Request, State},
    http::{header, HeaderMap, Uri},
    response::Response,
    Extension, Json,
};
use rhenium_auth::{LoginGuard, RequestTransport, SessionStore};
use rhenium_core::{ApiResponse, AppError, AppResult, ErrorCode, RequestContext, UserId};
use rhenium_infra::{config::HttpConfig, db::PgPool};
use serde::Deserialize;
use std::{path::PathBuf, sync::Arc, time::Duration};
use utoipa::ToSchema;

#[cfg(test)]
mod tests;

#[derive(Clone)]
pub struct LegacyHustoj {
    directory: Option<PathBuf>,
    max_age: Duration,
    source: Option<Arc<dyn LegacyUserSource>>,
    http: HttpConfig,
}

impl LegacyHustoj {
    pub fn new(
        directory: Option<PathBuf>,
        max_age_secs: u64,
        source: Option<Arc<dyn LegacyUserSource>>,
        http: HttpConfig,
    ) -> AppResult<Self> {
        if !(1..=86_400).contains(&max_age_secs) {
            return Err(AppError::internal(
                "HUSTOJ_SESSION_MAX_AGE_SECS must be in 1..=86400",
            ));
        }
        Ok(Self {
            directory,
            max_age: Duration::from_secs(max_age_secs),
            source,
            http,
        })
    }
}

#[derive(Deserialize, ToSchema)]
#[serde(
    deny_unknown_fields,
    try_from = "serde_json::Map<String, serde_json::Value>"
)]
pub struct LegacyLoginRequest {}

impl TryFrom<serde_json::Map<String, serde_json::Value>> for LegacyLoginRequest {
    type Error = &'static str;

    fn try_from(fields: serde_json::Map<String, serde_json::Value>) -> Result<Self, Self::Error> {
        if fields.is_empty() {
            Ok(Self {})
        } else {
            Err("expected an empty JSON object")
        }
    }
}

#[utoipa::path(
    post, path = "/api/auth/login/legacy", tag = "auth", operation_id = "auth_login_legacy",
    request_body = LegacyLoginRequest,
    responses(
        (status = 200, body = ApiResponse<LoginUserDto>, headers(("Set-Cookie" = String, description = "HttpOnly session cookie"))),
        (status = 400, description = "Expected a JSON request with an empty object"),
        (status = 401, description = "Invalid legacy session or binding"),
        (status = 403, description = "Policy, origin, IP or account blocked"),
        (status = 409, description = "Same-name local account is a system administrator without an explicit binding or is bound to another legacy identity"),
        (status = 429, description = "Login rate limited"),
        (status = 503, description = "Login policy or legacy service unavailable, including session file access denied by the operating system")
    )
)]
pub async fn login_legacy(
    State(pool): State<PgPool>,
    State(store): State<SessionStore>,
    State(guard): State<LoginGuard>,
    Extension(legacy): Extension<LegacyHustoj>,
    context: RequestContext,
    request: Request,
) -> AppResult<Response> {
    let request_is_https = request
        .extensions()
        .get::<RequestTransport>()
        .is_some_and(|transport| transport.is_https);
    let ip = context
        .client_ip
        .map_or_else(|| "unknown".to_owned(), |ip| ip.to_string());
    let user_agent = request
        .headers()
        .get(header::USER_AGENT)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let mut event = Attempt::default();
    let result = async {
        if !read_registration_policy(&pool).await?.allow_legacy_login {
            return Err(AppError::biz(ErrorCode::PermForbidden, "旧系统登录未开放"));
        }
        require_same_origin(request.headers(), request.uri(), &legacy.http)?;
        let headers = request.headers().clone();
        let invalid_body =
            || AppError::biz(ErrorCode::BadRequest, "请求须为 application/json 的空对象");
        let is_json = headers
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(';').next())
            .is_some_and(|mime| mime.trim().eq_ignore_ascii_case("application/json"));
        if !is_json {
            return Err(invalid_body());
        }
        let Json(LegacyLoginRequest {}) = Json::from_request(request, &())
            .await
            .map_err(|_| invalid_body())?;
        guard.check_ip_rate_limit(&ip).await?;
        event.identity =
            session_file::read_identity(legacy.directory, legacy.max_age, &headers).await?;
        guard.ensure_account_not_locked(&event.identity).await?;
        let account =
            mysql_migrator::resolve_account(&pool, legacy.source.as_deref(), &event.identity)
                .await?;
        event.user_id = Some(account.id);
        let verification = if account.explicitly_bound {
            LoginVerification::LegacyBinding
        } else {
            LoginVerification::LegacyUsername(&event.identity)
        };
        let response = finish_login(
            &pool,
            &store,
            context.client_ip,
            account.id,
            verification,
            request_is_https,
        )
        .await?;
        guard.clear_login_failures(&event.identity).await?;
        Ok(response)
    }
    .await;

    let failure = result.as_ref().err().map(|error| match error {
        AppError::Business { code, .. } => format!("Legacy login: {code:?}"),
        AppError::Internal(_) => "Legacy login: internal error".to_owned(),
    });
    record_login_log(
        &pool,
        LoginLog {
            user_id: event.user_id,
            username: &event.identity,
            ip: &ip,
            user_agent: user_agent.as_deref(),
            is_success: result.is_ok(),
            failure_reason: failure.as_deref(),
        },
    )
    .await?;
    result
}

#[derive(Default)]
struct Attempt {
    user_id: Option<UserId>,
    identity: String,
}

fn require_same_origin(headers: &HeaderMap, uri: &Uri, http: &HttpConfig) -> AppResult<()> {
    let forbidden = || AppError::biz(ErrorCode::PermForbidden, "不允许跨站旧系统登录");
    if headers
        .get_all("sec-fetch-site")
        .iter()
        .any(|value| value.as_bytes().eq_ignore_ascii_case(b"cross-site"))
    {
        return Err(forbidden());
    }
    let mut origins = headers.get_all(header::ORIGIN).iter();
    let Some(origin) = origins.next() else {
        return Ok(());
    };
    let origin = origin.to_str().map_err(|_| forbidden())?;
    let (scheme, authority) = origin.split_once("://").ok_or_else(forbidden)?;
    if origins.next().is_some()
        || !matches!(scheme, "http" | "https")
        || authority.contains(['@', '*'])
        || authority.parse::<axum::http::uri::Authority>().is_err()
    {
        return Err(forbidden());
    }

    let forwarded_scheme = http
        .trust_proxy_headers
        .then(|| headers.get("x-forwarded-proto"))
        .flatten()
        .and_then(|value| value.to_str().ok())
        .filter(|scheme| matches!(*scheme, "http" | "https"));
    let request_scheme = forwarded_scheme.or(uri.scheme_str()).unwrap_or("http");
    let host = uri.authority().map(|value| value.as_str()).or_else(|| {
        headers
            .get(header::HOST)
            .and_then(|value| value.to_str().ok())
    });
    if (scheme == request_scheme && host.is_some_and(|host| authority.eq_ignore_ascii_case(host)))
        || http
            .cors_allowed_origins
            .iter()
            .any(|allowed| allowed.eq_ignore_ascii_case(origin))
    {
        return Ok(());
    }
    Err(forbidden())
}

fn unavailable() -> AppError {
    AppError::biz(ErrorCode::ServiceUnavailable, "旧系统登录服务暂不可用")
}
