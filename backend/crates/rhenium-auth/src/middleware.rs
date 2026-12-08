use crate::{AuthSession, SessionStore};
use axum::extract::{FromRequestParts, Request, State};
use axum::http::header::{AUTHORIZATION, COOKIE};
use axum::http::request::Parts;
use axum::middleware::Next;
use axum::response::Response;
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
    let token = extract_token(&request)
        .ok_or_else(|| AppError::biz(ErrorCode::AuthUnauthorized, "请先登录"))?;
    let session = store
        .get_and_renew(&token)
        .await?
        .ok_or_else(|| AppError::biz(ErrorCode::AuthTokenExpired, "登录态已过期，请重新登录"))?;
    let user_id = session.user_id;
    request.extensions_mut().insert(session);
    let mut response = next.run(request).await;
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
    if let Some(token) = extract_token(&request) {
        match store.get_and_renew(&token).await {
            Ok(Some(session)) => {
                let user_id = session.user_id;
                request.extensions_mut().insert(session);
                let mut response = next.run(request).await;
                response
                    .extensions_mut()
                    .insert(AuthenticatedUserId(user_id));
                return response;
            }
            Ok(None) => {}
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

fn extract_token(request: &Request) -> Option<String> {
    if let Some(value) = request
        .headers()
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
    request
        .headers()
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
mod tests {
    use super::{extract_token, AuthenticatedUserId, CurrentUser, OptionalUser};
    use crate::{AuthSession, SessionStore};
    use axum::body::{to_bytes, Body};
    use axum::extract::FromRequestParts;
    use axum::http::{header::COOKIE, Request};
    use axum::{middleware, routing::get, Router};
    use rhenium_core::UserId;
    use tower::ServiceExt;

    async fn assert_error_code(response: axum::response::Response, expected: &str) {
        let bytes = to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("response body reads");
        let body: serde_json::Value =
            serde_json::from_slice(&bytes).expect("error response is valid JSON");
        assert_eq!(body["code"], expected);
    }

    fn session(user_id: i64) -> AuthSession {
        AuthSession {
            user_id: UserId::new(user_id).expect("valid test user id"),
            username: "example".to_owned(),
            roles: vec![],
            perms: vec![],
        }
    }

    #[test]
    fn bearer_precedes_cookie_and_cookie_headers_are_all_examined() {
        let request = Request::builder()
            .header("authorization", "Bearer bearer-token")
            .header(COOKIE, "x=1")
            .header(COOKIE, "Authorization=cookie-token")
            .body(Body::empty())
            .expect("request builds");
        assert_eq!(extract_token(&request), Some("bearer-token".to_owned()));
        let request = Request::builder()
            .header(COOKIE, "x=1")
            .header(COOKIE, "Authorization = cookie-token ")
            .body(Body::empty())
            .expect("request builds");
        assert_eq!(extract_token(&request), Some("cookie-token".to_owned()));
        let request = Request::builder()
            .header("authorization", "Bearer ")
            .header(COOKIE, "Authorization= cookie-token ")
            .body(Body::empty())
            .expect("request builds");
        assert_eq!(extract_token(&request), Some("cookie-token".to_owned()));
    }

    #[tokio::test]
    async fn extractors_read_extensions_directly_and_support_anonymous_requests() {
        let request = Request::new(());
        let mut parts = request.into_parts().0;
        assert!(CurrentUser::from_request_parts(&mut parts, &())
            .await
            .is_err());
        assert!(OptionalUser::from_request_parts(&mut parts, &())
            .await
            .unwrap()
            .0
            .is_none());
        parts.extensions.insert(session(42));
        assert_eq!(
            CurrentUser::from_request_parts(&mut parts, &())
                .await
                .unwrap()
                .0
                .user_id
                .get(),
            42
        );
        assert_eq!(
            OptionalUser::from_request_parts(&mut parts, &())
                .await
                .unwrap()
                .0
                .unwrap()
                .user_id
                .get(),
            42
        );
    }

    #[tokio::test]
    async fn store_issues_a_session_for_middleware_lookup() {
        let store = SessionStore::in_memory();
        let issued = store
            .issue_session(&session(42))
            .await
            .expect("session issues");
        assert_eq!(issued.token.len(), 43);
        assert!(issued
            .token
            .bytes()
            .all(|value| value.is_ascii_alphanumeric() || value == b'_' || value == b'-'));
        let stored = store
            .get_and_renew(&issued.token)
            .await
            .expect("lookup works")
            .expect("session exists");
        assert_eq!(AuthenticatedUserId(stored.user_id).0.get(), 42);
    }

    #[tokio::test]
    async fn required_middleware_rejects_missing_and_expired_and_marks_valid_responses() {
        let store = SessionStore::in_memory_at(10_000);
        let issued = store.issue_session(&session(42)).await.unwrap();
        let app = Router::new()
            .route(
                "/",
                get(|CurrentUser(user): CurrentUser| async move { user.user_id.get().to_string() }),
            )
            .layer(middleware::from_fn_with_state(
                store.clone(),
                super::require_auth_middleware,
            ));

        let missing = app
            .clone()
            .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(missing.status(), axum::http::StatusCode::UNAUTHORIZED);
        assert_error_code(missing, "AUTH_UNAUTHORIZED").await;

        let invalid = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/")
                    .header("authorization", "Bearer invalid-token")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(invalid.status(), axum::http::StatusCode::UNAUTHORIZED);
        assert_error_code(invalid, "AUTH_TOKEN_EXPIRED").await;

        for request in [
            Request::builder()
                .uri("/")
                .header(COOKIE, format!("foo=1; Authorization={}", issued.token))
                .body(Body::empty())
                .unwrap(),
            Request::builder()
                .uri("/")
                .header(COOKIE, "foo=1")
                .header(COOKIE, format!("Authorization={}", issued.token))
                .body(Body::empty())
                .unwrap(),
            Request::builder()
                .uri("/")
                .header("authorization", format!("Bearer {}", issued.token))
                .header(COOKIE, "Authorization=invalid-cookie-token")
                .body(Body::empty())
                .unwrap(),
        ] {
            let response = app.clone().oneshot(request).await.unwrap();
            assert_eq!(response.status(), axum::http::StatusCode::OK);
        }

        let expired_request = Request::builder()
            .uri("/")
            .header("authorization", format!("Bearer {}", issued.token))
            .body(Body::empty())
            .unwrap();
        store.set_test_now(issued.expires_at_unix + 1);
        let expired = app.clone().oneshot(expired_request).await.unwrap();
        assert_eq!(expired.status(), axum::http::StatusCode::UNAUTHORIZED);
        assert_error_code(expired, "AUTH_TOKEN_EXPIRED").await;

        let store = SessionStore::in_memory();
        let issued = store.issue_session(&session(42)).await.unwrap();
        let app = Router::new()
            .route(
                "/",
                get(|CurrentUser(user): CurrentUser| async move { user.user_id.get().to_string() }),
            )
            .layer(middleware::from_fn_with_state(
                store,
                super::require_auth_middleware,
            ));
        let valid = Request::builder()
            .uri("/")
            .header("authorization", format!("Bearer {}", issued.token))
            .body(Body::empty())
            .unwrap();
        let response = app.oneshot(valid).await.unwrap();
        assert_eq!(response.status(), axum::http::StatusCode::OK);
        assert_eq!(
            response
                .extensions()
                .get::<AuthenticatedUserId>()
                .unwrap()
                .0
                .get(),
            42
        );
    }

    #[tokio::test]
    async fn optional_middleware_handles_anonymous_cookie_and_bearer_precedence() {
        let store = SessionStore::in_memory_at(10_000);
        let bearer = store.issue_session(&session(1)).await.unwrap();
        let cookie = store.issue_session(&session(2)).await.unwrap();
        let expired = store.issue_session(&session(3)).await.unwrap();
        let app = Router::new()
            .route(
                "/",
                get(|OptionalUser(user): OptionalUser| async move {
                    user.map(|value| value.user_id.get().to_string())
                        .unwrap_or_else(|| "anonymous".to_owned())
                }),
            )
            .layer(middleware::from_fn_with_state(
                store.clone(),
                super::optional_auth_middleware,
            ));

        let anonymous = app
            .clone()
            .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(anonymous.status(), axum::http::StatusCode::OK);
        assert_eq!(
            axum::body::to_bytes(anonymous.into_body(), usize::MAX)
                .await
                .unwrap(),
            "anonymous"
        );
        let from_cookie = Request::builder()
            .uri("/")
            .header(COOKIE, "other=1")
            .header(COOKIE, format!("Authorization={}", cookie.token))
            .body(Body::empty())
            .unwrap();
        let response = app.clone().oneshot(from_cookie).await.unwrap();
        assert_eq!(
            axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap(),
            "2"
        );
        let precedence = Request::builder()
            .uri("/")
            .header("authorization", format!("Bearer {}", bearer.token))
            .header(COOKIE, format!("Authorization={}", cookie.token))
            .body(Body::empty())
            .unwrap();
        let response = app.clone().oneshot(precedence).await.unwrap();
        assert_eq!(
            axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap(),
            "1"
        );
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/")
                    .header("authorization", format!("Bearer {}", cookie.token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            response
                .extensions()
                .get::<AuthenticatedUserId>()
                .unwrap()
                .0
                .get(),
            2
        );
        let corrupt_store = SessionStore::in_memory();
        corrupt_store.mark_corrupt_for_test("corrupt-token");
        let corrupt_app = Router::new()
            .route(
                "/",
                get(|OptionalUser(user): OptionalUser| async move {
                    user.map(|value| value.user_id.get().to_string())
                        .unwrap_or_else(|| "anonymous".to_owned())
                }),
            )
            .layer(middleware::from_fn_with_state(
                corrupt_store,
                super::optional_auth_middleware,
            ));
        let response = corrupt_app
            .oneshot(
                Request::builder()
                    .uri("/")
                    .header("authorization", "Bearer corrupt-token")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap(),
            "anonymous"
        );
        let expiry_before = store.expires_at_for_test(&bearer.token).unwrap();
        store.set_test_now(expiry_before - 1_000);
        let renewed = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/")
                    .header("authorization", format!("Bearer {}", bearer.token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(renewed.status(), axum::http::StatusCode::OK);
        assert!(store.expires_at_for_test(&bearer.token).unwrap() > expiry_before);
        store.set_test_now(expired.expires_at_unix + 1);
        let invalid = Request::builder()
            .uri("/")
            .header("authorization", format!("Bearer {}", expired.token))
            .body(Body::empty())
            .unwrap();
        let response = app.oneshot(invalid).await.unwrap();
        assert_eq!(
            axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap(),
            "anonymous"
        );
    }

    #[tokio::test]
    async fn current_user_extractor_without_auth_middleware_returns_unauthorized() {
        let app = Router::new().route(
            "/",
            get(|CurrentUser(user): CurrentUser| async move { user.username }),
        );
        let response = app
            .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), axum::http::StatusCode::UNAUTHORIZED);
        assert_error_code(response, "AUTH_UNAUTHORIZED").await;
    }
}
