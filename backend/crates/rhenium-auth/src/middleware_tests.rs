use super::{extract_logout_credentials, AuthenticatedUserId, CurrentUser, OptionalUser};
use crate::{AuthSession, SessionStore};
use axum::body::{to_bytes, Body};
use axum::extract::FromRequestParts;
use axum::http::{header::COOKIE, Request};
use axum::{middleware, routing::get, Router};
use rhenium_core::UserId;
use tower::ServiceExt;

fn auth_app(store: SessionStore, required: bool) -> Router {
    if required {
        Router::new()
            .route(
                "/",
                get(|CurrentUser(user): CurrentUser| async move { user.user_id.get().to_string() }),
            )
            .layer(middleware::from_fn_with_state(
                store,
                super::require_auth_middleware,
            ))
    } else {
        Router::new()
            .route(
                "/",
                get(|OptionalUser(user): OptionalUser| async move {
                    user.map_or_else(
                        || "anonymous".to_owned(),
                        |user| user.user_id.get().to_string(),
                    )
                }),
            )
            .layer(middleware::from_fn_with_state(
                store,
                super::optional_auth_middleware,
            ))
    }
}

async fn response_body(response: axum::response::Response) -> axum::body::Bytes {
    to_bytes(response.into_body(), usize::MAX).await.unwrap()
}

#[tokio::test]
async fn stale_and_duplicate_cookies_yield_only_the_winning_token_and_transport_renewal() {
    use crate::{RequestTransport, SessionConfig, SessionCookieSecure};
    use axum::http::header::SET_COOKIE;
    for required in [true, false] {
        for is_https in [true, false] {
            let store = SessionStore::in_memory_at_with_config(
                100,
                SessionConfig {
                    cookie_secure: SessionCookieSecure::Auto,
                    ..SessionConfig::default()
                },
            );
            let first = store.issue_session(&session(11)).await.unwrap();
            let second = store.issue_session(&session(12)).await.unwrap();
            store.set_test_now(first.expires_at_unix - 1);
            let response = auth_app(store.clone(), required)
                .oneshot(
                    Request::get("/")
                        .extension(RequestTransport { is_https })
                        .header(
                            COOKIE,
                            "Authorization=; other=x; Authorization=stale;".repeat(9),
                        )
                        .header(
                            COOKIE,
                            format!(
                                "Authorization={}; Authorization={}",
                                first.token, second.token
                            ),
                        )
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), 200);
            assert_eq!(response.headers().get_all(SET_COOKIE).iter().count(), 1);
            let cookie = response.headers()[SET_COOKIE].to_str().unwrap();
            assert!(cookie.starts_with(&format!("Authorization={};", first.token)));
            assert_eq!(cookie.ends_with("; Secure"), is_https);
            assert_eq!(response_body(response).await, "11");
            assert!(store.expires_at_for_test(&first.token).unwrap() > first.expires_at_unix);
            assert_eq!(
                store.expires_at_for_test(&second.token),
                Some(second.expires_at_unix)
            );
        }
    }
}

#[tokio::test]
async fn restricted_first_valid_cookie_never_renews_or_switches_identity() {
    use axum::http::header::SET_COOKIE;
    for required in [true, false] {
        let store = SessionStore::in_memory_at(100);
        let restricted = store.issue_session(&session(11)).await.unwrap();
        let normal = store.issue_session(&session(12)).await.unwrap();
        store
            .require_first_password_for_test(&restricted.token)
            .unwrap();
        store.set_test_now(restricted.expires_at_unix - 1);
        let response = auth_app(store.clone(), required)
            .oneshot(
                Request::get("/")
                    .header(
                        COOKIE,
                        format!(
                            "Authorization={}; Authorization={}",
                            restricted.token, normal.token
                        ),
                    )
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), 403);
        assert!(!response.headers().contains_key(SET_COOKIE));
        assert!(response.extensions().get::<AuthenticatedUserId>().is_none());
        assert_error_code(response, "AUTH_FIRST_PASSWORD_REQUIRED").await;
        for issued in [restricted, normal] {
            assert_eq!(
                store.expires_at_for_test(&issued.token),
                Some(issued.expires_at_unix)
            );
        }
    }
}

#[tokio::test]
async fn invalid_bearer_and_ninth_distinct_cookie_cannot_use_a_valid_cookie() {
    for required in [true, false] {
        let store = SessionStore::in_memory();
        let valid = store.issue_session(&session(11)).await.unwrap();
        let valid_cookie = format!("Authorization={}", valid.token);
        let router = auth_app(store, required);
        let missing = (1..=8)
            .map(|id| format!("Authorization=stale{id}"))
            .collect::<Vec<_>>()
            .join("; ");
        for request in [
            Request::get("/")
                .header("authorization", "Bearer invalid")
                .header(COOKIE, &valid_cookie),
            Request::get("/")
                .header(COOKIE, missing)
                .header(COOKIE, &valid_cookie),
        ] {
            let response = router
                .clone()
                .oneshot(request.body(Body::empty()).unwrap())
                .await
                .unwrap();
            if required {
                assert_eq!(response.status(), 401);
                assert_error_code(response, "AUTH_TOKEN_EXPIRED").await;
            } else {
                assert_eq!(response.status(), 200);
                assert_eq!(response_body(response).await, "anonymous");
            }
        }
    }
}

#[tokio::test]
async fn cookie_store_failure_aborts_before_the_next_lookup() {
    use rhenium_core::{AppError, ErrorCode};
    for required in [true, false] {
        let store = SessionStore::in_memory();
        let valid = store.issue_session(&session(11)).await.unwrap();
        store.set_lookup_error_for_test("unavailable", || {
            AppError::biz(ErrorCode::ServiceUnavailable, "unavailable")
        });
        store.set_lookup_error_for_test(&valid.token, || {
            panic!("lookup continued past a store failure")
        });
        let response = auth_app(store, required)
            .oneshot(
                Request::get("/")
                    .header(
                        COOKIE,
                        format!("Authorization=unavailable; Authorization={}", valid.token),
                    )
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), 503);
        assert_error_code(response, "SERVICE_UNAVAILABLE").await;
    }
}

#[tokio::test]
async fn explicit_expiry_allows_fallback_and_optional_auth_preserves_first_expiry_error() {
    use rhenium_core::{AppError, ErrorCode};
    for required in [true, false] {
        let store = SessionStore::in_memory();
        let valid = store.issue_session(&session(11)).await.unwrap();
        store.set_lookup_error_for_test("first-expired", || {
            AppError::biz(ErrorCode::AuthTokenExpired, "first expiry")
        });
        store.set_lookup_error_for_test("second-expired", || {
            AppError::biz(ErrorCode::AuthTokenExpired, "second expiry")
        });
        let router = auth_app(store, required);
        let expired =
            "Authorization=missing; Authorization=first-expired; Authorization=second-expired";
        let response = router
            .clone()
            .oneshot(
                Request::get("/")
                    .header(COOKIE, expired)
                    .header(COOKIE, format!("Authorization={}", valid.token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response_body(response).await, "11");
        let response = router
            .oneshot(
                Request::get("/")
                    .header(COOKIE, expired)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), 401);
        let body: serde_json::Value =
            serde_json::from_slice(&response_body(response).await).unwrap();
        assert_eq!(body["code"], "AUTH_TOKEN_EXPIRED");
        assert_eq!(
            body["message"],
            if required {
                "登录状态已失效，请重新登录"
            } else {
                "first expiry"
            }
        );
    }
}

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
        login_ip: None,
        login_at: None,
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
    assert_eq!(
        extract_logout_credentials(request.headers()).unwrap(),
        ["bearer-token"]
    );
    let request = Request::builder()
        .header(COOKIE, "x=1")
        .header(COOKIE, "Authorization = cookie-token ")
        .body(Body::empty())
        .expect("request builds");
    assert_eq!(
        extract_logout_credentials(request.headers()).unwrap(),
        ["cookie-token"]
    );
    let request = Request::builder()
        .header("authorization", "Bearer ")
        .header(COOKIE, "Authorization= cookie-token ")
        .body(Body::empty())
        .expect("request builds");
    assert_eq!(
        extract_logout_credentials(request.headers()).unwrap(),
        ["cookie-token"]
    );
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
    corrupt_store.set_lookup_error_for_test("corrupt-token", || {
        rhenium_core::AppError::internal("invalid cached session payload")
    });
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
