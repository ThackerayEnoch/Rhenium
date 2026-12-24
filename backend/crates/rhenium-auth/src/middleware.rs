use crate::{
    authz::{expired, AuthzContext},
    build_session_cookie, AuthSession, SessionStore,
};
use axum::extract::{FromRequestParts, MatchedPath, Request, State};
use axum::http::header::{AUTHORIZATION, COOKIE, SET_COOKIE};
use axum::http::request::Parts;
use axum::http::{Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use rhenium_core::{AppError, AppResult, ErrorCode, UserId};
use rhenium_infra::cache::CacheClient;
use std::convert::Infallible;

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
    let token = extract_token_with_source(request.headers())
        .ok_or_else(|| AppError::biz(ErrorCode::AuthUnauthorized, "请先登录"))?;
    let context = store
        .authenticate_with_context(token.value())
        .await?
        .ok_or_else(expired)?;
    run_authenticated(&store, request, next, token, context).await
}

pub async fn optional_auth_middleware(
    State(store): State<SessionStore>,
    request: Request,
    next: Next,
) -> Response {
    if let Some(token) = extract_token_with_source(request.headers()) {
        match store.authenticate_with_context(token.value()).await {
            Ok(Some(context)) => {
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
    }
    next.run(request).await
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
            response
                .headers_mut()
                .append(SET_COOKIE, build_session_cookie(&value, store.config())?);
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

pub fn extract_token_from_headers(headers: &axum::http::HeaderMap) -> Option<String> {
    extract_token_with_source(headers).map(|source| match source {
        TokenSource::Bearer(token) | TokenSource::Cookie(token) => token,
    })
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

fn extract_token_with_source(headers: &axum::http::HeaderMap) -> Option<TokenSource> {
    if let Some(value) = headers
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
    {
        if let Some(token) = value
            .strip_prefix("Bearer ")
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            return Some(TokenSource::Bearer(token.to_owned()));
        }
    }
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|header| header.to_str().ok())
        .flat_map(|header| header.split(';'))
        .find_map(|part| {
            let (name, value) = part.trim().split_once('=')?;
            (name.trim() == "Authorization")
                .then(|| value.trim())
                .filter(|value| !value.is_empty())
                .map(|value| TokenSource::Cookie(value.to_owned()))
        })
}

#[cfg(test)]
#[path = "middleware_tests.rs"]
mod middleware_tests;

#[cfg(test)]
#[path = "cookie_renewal_tests.rs"]
mod cookie_renewal_tests;
