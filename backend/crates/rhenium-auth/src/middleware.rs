use crate::{AuthSession, SessionStore};
use axum::extract::{FromRequestParts, Request, State};
use axum::http::header::{AUTHORIZATION, COOKIE};
use axum::http::request::Parts;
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
    mut request: Request,
    next: Next,
) -> AppResult<Response> {
    let token = extract_token_from_headers(request.headers())
        .ok_or_else(|| AppError::biz(ErrorCode::AuthUnauthorized, "请先登录"))?;
    let context = store
        .get_and_renew_with_context(&token)
        .await?
        .ok_or_else(|| AppError::biz(ErrorCode::AuthTokenExpired, "登录态已过期，请重新登录"))?;
    let user_id = context.actor().user_id;
    request.extensions_mut().insert(context.actor().clone());
    request.extensions_mut().insert(context.clone());
    let mut response = context.scope(next.run(request)).await;
    response
        .extensions_mut()
        .insert(AuthenticatedUserId(user_id));
    Ok(response)
}

pub async fn optional_auth_middleware(
    State(store): State<SessionStore>,
    mut request: Request,
    next: Next,
) -> Response {
    if let Some(token) = extract_token_from_headers(request.headers()) {
        match store.get_and_renew_with_context(&token).await {
            Ok(Some(context)) => {
                let user_id = context.actor().user_id;
                request.extensions_mut().insert(context.actor().clone());
                request.extensions_mut().insert(context.clone());
                let mut response = context.scope(next.run(request)).await;
                response
                    .extensions_mut()
                    .insert(AuthenticatedUserId(user_id));
                return response;
            }
            Ok(None) => {}
            Err(
                error @ AppError::Business {
                    code: ErrorCode::AuthTokenExpired | ErrorCode::ServiceUnavailable,
                    ..
                },
            ) => {
                return error.into_response();
            }
            Err(error) => tracing::warn!(%error, "Ignoring unreadable optional auth session"),
        }
    }
    next.run(request).await
}

pub async fn auth_middleware(
    State(cache): State<CacheClient>,
    request: Request,
    next: Next,
) -> AppResult<Response> {
    require_auth_middleware(State(SessionStore::new(cache)), request, next).await
}

pub fn extract_token_from_headers(headers: &axum::http::HeaderMap) -> Option<String> {
    if let Some(value) = headers
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
    {
        if let Some(token) = value
            .strip_prefix("Bearer ")
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            return Some(token.to_owned());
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
                .map(str::to_owned)
        })
}

#[cfg(test)]
#[path = "middleware_tests.rs"]
mod middleware_tests;
