use super::{extract_token_from_headers, AuthSession, SessionStore};
use crate::middleware::require_auth_middleware;
use axum::{
    body::Body,
    http::{
        header::{COOKIE, SET_COOKIE},
        Request, StatusCode,
    },
    middleware,
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use rhenium_core::UserId;
use tower::ServiceExt;

fn session(id: i64) -> AuthSession {
    AuthSession {
        user_id: UserId::new(id).expect("id"),
        username: "cookie".into(),
        roles: vec![],
        perms: vec![],
        login_ip: None,
        login_at: None,
    }
}
async fn ok() -> &'static str {
    "ok"
}
async fn unauthorized() -> StatusCode {
    StatusCode::UNAUTHORIZED
}
async fn unrelated_only() -> Response {
    [(SET_COOKIE, "theme=dark")].into_response()
}
async fn clear_only() -> Response {
    [(SET_COOKIE, "Authorization=; Max-Age=0")].into_response()
}
async fn unrelated_and_clear() -> Response {
    let mut response = ([(SET_COOKIE, "theme=dark")], "ok").into_response();
    response.headers_mut().append(
        SET_COOKIE,
        "aUtHoRiZaTiOn=; Max-Age=0".parse().expect("header"),
    );
    response
}
#[tokio::test]
async fn cookie_renewal_preserves_unrelated_and_clear_headers() {
    let store = SessionStore::in_memory_at(10_000);
    let issued = store.issue_session(&session(1)).await.expect("issue");
    store.set_test_now(issued.expires_at_unix - 1);
    let result = Router::new()
        .route("/", get(unrelated_and_clear))
        .layer(middleware::from_fn_with_state(
            store,
            require_auth_middleware,
        ))
        .oneshot(
            Request::builder()
                .uri("/")
                .header(COOKIE, format!("Authorization={}", issued.token))
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    let cookies: Vec<_> = result
        .headers()
        .get_all(SET_COOKIE)
        .iter()
        .map(|v| v.to_str().expect("cookie"))
        .collect();
    assert!(cookies.iter().any(|v| v.starts_with("theme=dark")));
    assert!(cookies
        .iter()
        .any(|v| v.starts_with("aUtHoRiZaTiOn=; Max-Age=0")));
    assert_eq!(cookies.len(), 2);
}

#[tokio::test]
async fn cookie_renewal_appends_only_for_cookie_and_not_for_unauthorized() {
    let store = SessionStore::in_memory_at(20_000);
    let issued = store.issue_session(&session(2)).await.expect("issue");
    store.set_test_now(issued.expires_at_unix - 1);
    let response = Router::new()
        .route("/", get(unauthorized))
        .layer(middleware::from_fn_with_state(
            store.clone(),
            require_auth_middleware,
        ))
        .oneshot(
            Request::builder()
                .uri("/")
                .header(COOKIE, format!("Authorization={}", issued.token))
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert!(response.headers().get(SET_COOKIE).is_none());
    let response = Router::new()
        .route("/", get(ok))
        .layer(middleware::from_fn_with_state(
            store,
            require_auth_middleware,
        ))
        .oneshot(
            Request::builder()
                .uri("/")
                .header("Authorization", format!("Bearer {}", issued.token))
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert!(response.headers().get(SET_COOKIE).is_none());
}

#[tokio::test]
async fn renewal_above_threshold_does_not_append_cookie() {
    let store = SessionStore::in_memory_at(30_000);
    let issued = store.issue_session(&session(3)).await.expect("issue");
    let response = Router::new()
        .route("/", get(ok))
        .layer(middleware::from_fn_with_state(
            store,
            require_auth_middleware,
        ))
        .oneshot(
            Request::builder()
                .uri("/")
                .header(COOKIE, format!("Authorization={}", issued.token))
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::OK);
    assert!(response.headers().get(SET_COOKIE).is_none());
}

#[test]
fn bearer_precedence_remains_stable() {
    let mut headers = axum::http::HeaderMap::new();
    headers.insert("authorization", "Bearer a".parse().expect("header"));
    headers.insert("cookie", "Authorization=b".parse().expect("header"));
    assert_eq!(extract_token_from_headers(&headers), Some("a".into()));
}

#[tokio::test]
#[ignore = "requires dedicated Redis 7.4.12 via RHENIUM_PART_B_REDIS_URL"]
async fn redis_cookie_renewal_covers_ttl_header_and_bearer_guards(
) -> Result<(), Box<dyn std::error::Error>> {
    use redis::{aio::ConnectionManager, AsyncCommands};
    use rhenium_infra::cache::{CacheClient, RedisKey};
    let client = redis::Client::open(std::env::var("RHENIUM_PART_B_REDIS_URL")?)?;
    let mut redis = ConnectionManager::new(client).await?;
    let config = rhenium_infra::config::SessionConfig {
        token_ttl_secs: 1800,
        renew_threshold_secs: 300,
        cookie_secure: true,
    };
    let store = SessionStore::with_config(CacheClient::new(redis.clone()), config)?;
    let issued = store.issue_session(&session(44)).await?;
    let token_key = RedisKey::LoginToken(&issued.token).as_key();
    let user_key = RedisKey::LoginUser(UserId::new(44).ok_or("user id")?).as_key();
    let index_key = RedisKey::OnlineTokenIndex.as_key();
    let _: () = redis.expire(&token_key, 20).await?;
    let _: () = redis.expire(&user_key, 20).await?;
    let past_score = issued.expires_at_unix - 1780;
    let _: () = redis.zadd(&index_key, &issued.token, past_score).await?;
    let response = Router::new()
        .route("/", get(ok))
        .layer(middleware::from_fn_with_state(
            store.clone(),
            require_auth_middleware,
        ))
        .oneshot(
            Request::builder()
                .uri("/")
                .header(COOKIE, format!("Authorization={}", issued.token))
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    let cookie = response
        .headers()
        .get(SET_COOKIE)
        .ok_or("renewal cookie missing")?
        .to_str()?;
    assert!(cookie.contains("Max-Age=1800; Secure"));
    assert!(redis.ttl::<_, i64>(&token_key).await? > 1700);
    assert!(redis.ttl::<_, i64>(&user_key).await? > 1700);
    let score: Option<f64> = redis.zscore(&index_key, &issued.token).await?;
    assert!(score.is_some_and(|value| value > past_score as f64));

    let bearer = store.issue_session(&session(45)).await?;
    let bearer_key = RedisKey::LoginToken(&bearer.token).as_key();
    let _: () = redis.expire(&bearer_key, 20).await?;
    let response = Router::new()
        .route("/", get(ok))
        .layer(middleware::from_fn_with_state(
            store.clone(),
            require_auth_middleware,
        ))
        .oneshot(
            Request::builder()
                .uri("/")
                .header("Authorization", format!("Bearer {}", bearer.token))
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(response.headers().get(SET_COOKIE).is_none());
    assert!(redis.ttl::<_, i64>(&bearer_key).await? > 1700);

    let unrelated_app =
        Router::new()
            .route("/", get(unrelated_only))
            .layer(middleware::from_fn_with_state(
                store.clone(),
                require_auth_middleware,
            ));
    let clear_app =
        Router::new()
            .route("/", get(clear_only))
            .layer(middleware::from_fn_with_state(
                store.clone(),
                require_auth_middleware,
            ));
    for (id, expected_cookie, app) in [
        (46, "theme=dark", unrelated_app),
        (47, "Authorization=; Max-Age=0", clear_app),
    ] {
        let next = store.issue_session(&session(id)).await?;
        let key = RedisKey::LoginToken(&next.token).as_key();
        let _: () = redis.expire(&key, 20).await?;
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/")
                    .header(COOKIE, format!("Authorization={}", next.token))
                    .body(Body::empty())?,
            )
            .await?;
        assert!(response
            .headers()
            .get_all(SET_COOKIE)
            .iter()
            .any(|value| value
                .to_str()
                .is_ok_and(|value| value.starts_with(expected_cookie))));
        let middleware_cookie_count = response
            .headers()
            .get_all(SET_COOKIE)
            .iter()
            .filter(|value| {
                value.to_str().is_ok_and(|value| {
                    value.starts_with("Authorization=") && !value.starts_with("Authorization=;")
                })
            })
            .count();
        assert_eq!(middleware_cookie_count, usize::from(id == 46));
    }

    let unauthorized_session = store.issue_session(&session(48)).await?;
    let unauthorized_key = RedisKey::LoginToken(&unauthorized_session.token).as_key();
    let _: () = redis.expire(&unauthorized_key, 20).await?;
    let response = Router::new()
        .route("/", get(unauthorized))
        .layer(middleware::from_fn_with_state(
            store.clone(),
            require_auth_middleware,
        ))
        .oneshot(
            Request::builder()
                .uri("/")
                .header(
                    COOKIE,
                    format!("Authorization={}", unauthorized_session.token),
                )
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert!(response.headers().get(SET_COOKIE).is_none());

    let bearer_clear = store.issue_session(&session(49)).await?;
    let bearer_clear_key = RedisKey::LoginToken(&bearer_clear.token).as_key();
    let _: () = redis.expire(&bearer_clear_key, 20).await?;
    let response = Router::new()
        .route("/", get(clear_only))
        .layer(middleware::from_fn_with_state(
            store,
            require_auth_middleware,
        ))
        .oneshot(
            Request::builder()
                .uri("/")
                .header("Authorization", format!("Bearer {}", bearer_clear.token))
                .body(Body::empty())?,
        )
        .await?;
    assert!(response
        .headers()
        .get_all(SET_COOKIE)
        .iter()
        .any(|value| value
            .to_str()
            .is_ok_and(|value| value.starts_with("Authorization=; Max-Age=0"))));
    assert_eq!(response.headers().get_all(SET_COOKIE).iter().count(), 1);
    Ok(())
}

#[tokio::test]
async fn restricted_admission_error_precedes_in_memory_renewal() {
    use super::renew_admitted;
    let store = SessionStore::in_memory_at(50_000);
    let issued = store.issue_session(&session(55)).await.expect("issue");
    store.set_test_now(issued.expires_at_unix - 1);
    let request = Request::get("/api/auth/keepalive")
        .body(Body::empty())
        .expect("request");
    let admission = super::enforce_first_password(&request, true);
    let result = renew_admitted(
        &store,
        &super::TokenSource::Cookie(issued.token.clone()),
        session(55).user_id,
        admission,
    )
    .await;
    assert!(matches!(
        result,
        Err(rhenium_core::AppError::Business {
            code: rhenium_core::ErrorCode::AuthFirstPasswordRequired,
            ..
        })
    ));
    assert_eq!(
        store.expires_at_for_test(&issued.token),
        Some(issued.expires_at_unix)
    );
}

#[tokio::test]
#[ignore = "requires PostgreSQL and Redis via RHENIUM_PART_B_PG_URL and RHENIUM_PART_B_REDIS_URL"]
async fn restricted_keepalive_is_rejected_before_redis_ttl_and_index_renewal(
) -> Result<(), Box<dyn std::error::Error>> {
    use redis::{aio::ConnectionManager, AsyncCommands};
    use rhenium_infra::cache::{CacheClient, RedisKey};
    use rhenium_infra::db::PgPool;
    let pool = PgPool::connect(&std::env::var("RHENIUM_PART_B_PG_URL")?).await?;
    let user = UserId::new(std::env::var("RHENIUM_PART_B_RESTRICTED_USER_ID")?.parse()?)
        .ok_or("restricted fixture user id")?;
    let client = redis::Client::open(std::env::var("RHENIUM_PART_B_REDIS_URL")?)?;
    let mut conn = ConnectionManager::new(client).await?;
    let config = rhenium_infra::config::SessionConfig {
        token_ttl_secs: 1800,
        renew_threshold_secs: 300,
        cookie_secure: true,
    };
    let store = SessionStore::with_config(CacheClient::new(conn.clone()), config)?
        .with_epoch_pool(pool.clone());
    let actor = AuthSession {
        user_id: user,
        username: "partb_restricted".to_owned(),
        roles: vec!["user".to_owned()],
        perms: vec![],
        login_ip: None,
        login_at: None,
    };
    let issued = store.issue_with_epoch(&actor, 0).await?;
    let token_key = RedisKey::LoginToken(&issued.token).as_key();
    let user_key = RedisKey::LoginUser(user).as_key();
    let index_key = RedisKey::OnlineTokenIndex.as_key();
    let _: () = conn.expire(&token_key, 20).await?;
    let _: () = conn.expire(&user_key, 20).await?;
    let _: () = conn
        .zadd(&index_key, &issued.token, issued.expires_at_unix - 1780)
        .await?;
    let ttl_token_before: i64 = conn.pttl(&token_key).await?;
    let ttl_user_before: i64 = conn.pttl(&user_key).await?;
    let score_before: Option<f64> = conn.zscore(&index_key, &issued.token).await?;
    let app = Router::new()
        .route("/api/auth/keepalive", get(ok))
        .route(
            "/api/users/me/password/first",
            axum::routing::put(clear_only),
        )
        .route_layer(middleware::from_fn_with_state(
            store,
            require_auth_middleware,
        ));
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/auth/keepalive")
                .header(COOKIE, format!("Authorization={}", issued.token))
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(response.headers().get(SET_COOKIE).is_none());
    let body: serde_json::Value =
        serde_json::from_slice(&axum::body::to_bytes(response.into_body(), usize::MAX).await?)?;
    assert_eq!(body["code"], "AUTH_FIRST_PASSWORD_REQUIRED");
    assert!((1..=ttl_token_before).contains(&conn.pttl::<_, i64>(&token_key).await?));
    assert!((1..=ttl_user_before).contains(&conn.pttl::<_, i64>(&user_key).await?));
    let score_after: Option<f64> = conn.zscore(&index_key, &issued.token).await?;
    assert_eq!(score_after, score_before);

    for bearer in [false, true] {
        let _: () = conn.expire(&token_key, 20).await?;
        let request = Request::put("/api/users/me/password/first");
        let request = if bearer {
            request.header("Authorization", format!("Bearer {}", issued.token))
        } else {
            request.header(COOKIE, format!("Authorization={}", issued.token))
        };
        let response = app.clone().oneshot(request.body(Body::empty())?).await?;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers().get_all(SET_COOKIE).iter().count(), 1);
        assert_eq!(response.headers()[SET_COOKIE], "Authorization=; Max-Age=0");
        assert!(conn.ttl::<_, i64>(&token_key).await? > 1700);
    }
    pool.close().await;
    Ok(())
}
