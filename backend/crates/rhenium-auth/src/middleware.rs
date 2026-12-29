use crate::{
    authz::{expired, AuthzContext},
    build_session_cookie, AuthSession, RequestTransport, SessionStore,
};
use axum::extract::{FromRequestParts, MatchedPath, Request, State};
use axum::http::header::{AUTHORIZATION, COOKIE, SET_COOKIE};
use axum::http::request::Parts;
use axum::http::{HeaderMap, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use rhenium_core::{AppError, AppResult, ErrorCode, UserId};
use rhenium_infra::cache::CacheClient;
use std::convert::Infallible;

const MAX_COOKIE_AUTH_CANDIDATES: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthenticatedUserId(pub UserId);

#[derive(Debug, Clone)]
pub struct CurrentUser(pub AuthSession);

#[derive(Debug, Clone)]
pub struct OptionalUser(pub Option<AuthSession>);

impl<S> FromRequestParts<S> for CurrentUser
where
    S: Send + Sync,
{
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<AuthSession>()
            .cloned()
            .map(Self)
            .ok_or_else(|| AppError::biz(ErrorCode::AuthUnauthorized, "请先登录"))
    }
}

impl<S> FromRequestParts<S> for OptionalUser
where
    S: Send + Sync,
{
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        Ok(Self(parts.extensions.get::<AuthSession>().cloned()))
    }
}

pub async fn require_auth_middleware(
    State(store): State<SessionStore>,
    request: Request,
    next: Next,
) -> AppResult<Response> {
    if let Some(bearer) = bearer_token(request.headers()) {
        let context = store
            .authenticate_with_context(bearer)
            .await?
            .ok_or_else(expired)?;
        let token = TokenSource::Bearer(bearer.to_owned());
        return run_authenticated(&store, request, next, token, context).await;
    }
    let candidates = cookie_tokens(request.headers(), MAX_COOKIE_AUTH_CANDIDATES);
    if candidates.is_empty() {
        return Err(AppError::biz(ErrorCode::AuthUnauthorized, "请先登录"));
    }
    let (token, context) = match authenticate_cookies(&store, candidates).await {
        Ok(Some(winner)) => winner,
        Ok(None)
        | Err(AppError::Business {
            code: ErrorCode::AuthTokenExpired,
            ..
        }) => {
            return Err(AppError::biz(
                ErrorCode::AuthTokenExpired,
                "登录状态已失效，请重新登录",
            ));
        }
        Err(error) => return Err(error),
    };
    run_authenticated(&store, request, next, token, context).await
}

pub async fn optional_auth_middleware(
    State(store): State<SessionStore>,
    request: Request,
    next: Next,
) -> Response {
    if let Some(bearer) = bearer_token(request.headers()) {
        match store.authenticate_with_context(bearer).await {
            Ok(Some(context)) => {
                let token = TokenSource::Bearer(bearer.to_owned());
                return run_authenticated(&store, request, next, token, context)
                    .await
                    .into_response();
            }
            Ok(None) => {}
            Err(
                error @ AppError::Business {
                    code: ErrorCode::AuthTokenExpired | ErrorCode::ServiceUnavailable,
                    ..
                },
            ) => return error.into_response(),
            Err(error) => tracing::warn!(%error, "Ignoring unreadable optional auth session"),
        }
        return next.run(request).await;
    }

    let candidates = cookie_tokens(request.headers(), MAX_COOKIE_AUTH_CANDIDATES);
    match authenticate_cookies(&store, candidates).await {
        Ok(Some((token, context))) => run_authenticated(&store, request, next, token, context)
            .await
            .into_response(),
        Ok(None) => next.run(request).await,
        Err(error) => error.into_response(),
    }
}

async fn authenticate_cookies(
    store: &SessionStore,
    candidates: Vec<&str>,
) -> AppResult<Option<(TokenSource, AuthzContext)>> {
    let mut first_expired = None;
    for token in candidates {
        match store.authenticate_with_context(token).await {
            Ok(Some(context)) => return Ok(Some((TokenSource::Cookie(token.to_owned()), context))),
            Ok(None) => {}
            Err(
                error @ AppError::Business {
                    code: ErrorCode::AuthTokenExpired,
                    ..
                },
            ) => {
                first_expired.get_or_insert(error);
            }
            Err(error) => return Err(error),
        }
    }
    first_expired.map_or(Ok(None), Err)
}

async fn run_authenticated(
    store: &SessionStore,
    mut request: Request,
    next: Next,
    token: TokenSource,
    context: AuthzContext,
) -> AppResult<Response> {
    let user_id = context.actor().user_id;
    let admission = enforce_first_password(&request, context.first_password_required());
    let renewed = renew_admitted(store, &token, user_id, admission).await?;
    let request_is_https = request
        .extensions()
        .get::<RequestTransport>()
        .is_some_and(|transport| transport.is_https);
    request.extensions_mut().insert(context.actor().clone());
    request.extensions_mut().insert(context.clone());
    let mut response = context.scope(next.run(request)).await;
    response
        .extensions_mut()
        .insert(AuthenticatedUserId(user_id));
    if let TokenSource::Cookie(value) = token {
        if renewed
            && response.status() != StatusCode::UNAUTHORIZED
            && !sets_authorization_cookie(&response)
        {
            response.headers_mut().append(
                SET_COOKIE,
                build_session_cookie(&value, store.config(), request_is_https)?,
            );
        }
    }
    Ok(response)
}

async fn renew_admitted(
    store: &SessionStore,
    token: &TokenSource,
    user_id: UserId,
    admission: AppResult<()>,
) -> AppResult<bool> {
    admission?;
    store
        .renew_if_needed(token.value(), user_id)
        .await?
        .ok_or_else(expired)
}

fn sets_authorization_cookie(response: &Response) -> bool {
    response.headers().get_all(SET_COOKIE).iter().any(|value| {
        let bytes = value.as_bytes();
        bytes
            .iter()
            .position(|byte| *byte == b'=')
            .is_some_and(|index| {
                bytes[..index]
                    .trim_ascii()
                    .eq_ignore_ascii_case(b"Authorization")
            })
    })
}

fn enforce_first_password(request: &Request, first_password_required: bool) -> AppResult<()> {
    if first_password_required
        && !(request.method() == Method::PUT
            && request
                .extensions()
                .get::<MatchedPath>()
                .is_some_and(|path| path.as_str() == "/api/users/me/password/first"))
    {
        return Err(AppError::biz(
            ErrorCode::AuthFirstPasswordRequired,
            "请先更换初始密码",
        ));
    }
    Ok(())
}

pub async fn auth_middleware(
    State(cache): State<CacheClient>,
    request: Request,
    next: Next,
) -> AppResult<Response> {
    require_auth_middleware(State(SessionStore::new(cache)), request, next).await
}

pub fn extract_logout_credentials(headers: &HeaderMap) -> AppResult<Vec<&str>> {
    if let Some(bearer) = bearer_token(headers) {
        return Ok(vec![bearer]);
    }
    let candidates = cookie_tokens(headers, MAX_COOKIE_AUTH_CANDIDATES + 1);
    if candidates.len() > MAX_COOKIE_AUTH_CANDIDATES {
        return Err(AppError::biz(
            ErrorCode::BadRequest,
            "检测到过多重复登录 Cookie，请清理浏览器站点 Cookie 后重试",
        ));
    }
    Ok(candidates)
}

enum TokenSource {
    Bearer(String),
    Cookie(String),
}

impl TokenSource {
    fn value(&self) -> &str {
        match self {
            Self::Bearer(value) | Self::Cookie(value) => value,
        }
    }
}

fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

fn cookie_tokens(headers: &HeaderMap, limit: usize) -> Vec<&str> {
    let values = headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|header| header.to_str().ok())
        .flat_map(|header| header.split(';'))
        .filter_map(|part| {
            let (name, value) = part.trim().split_once('=')?;
            (name.trim() == "Authorization")
                .then(|| value.trim())
                .filter(|value| !value.is_empty())
        });
    let mut candidates = Vec::new();
    for value in values {
        if !candidates.contains(&value) {
            candidates.push(value);
            if candidates.len() == limit {
                break;
            }
        }
    }
    candidates
}

#[cfg(test)]
#[path = "middleware_tests.rs"]
mod middleware_tests;

#[cfg(test)]
#[path = "cookie_renewal_tests.rs"]
mod cookie_renewal_tests;
