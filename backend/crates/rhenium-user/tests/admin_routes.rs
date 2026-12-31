#![allow(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

use axum::body::{to_bytes, Body};
use axum::extract::{FromRef, Request};
use axum::http::{header, Method, StatusCode};
use axum::response::Response;
use axum::{middleware, Extension, Router, ServiceExt};
use rhenium_auth::{perm, role, AuthSession, PasswordPolicyConfig, SessionStore};
use rhenium_core::{ErrorCode, UserId};
use rhenium_infra::cache::CacheClient;
use rhenium_user::admin::import::FixedInitialPassword;
use serde_json::{json, Value};
use sqlx::PgPool;
use std::convert::Infallible;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

#[derive(Clone)]
struct TestState {
    pool: PgPool,
    pool_extractions: Arc<AtomicUsize>,
    sessions: SessionStore,
}

impl FromRef<TestState> for PgPool {
    fn from_ref(state: &TestState) -> Self {
        state.pool_extractions.fetch_add(1, Ordering::SeqCst);
        state.pool.clone()
    }
}

impl FromRef<TestState> for CacheClient {
    #[allow(clippy::panic)]
    fn from_ref(_: &TestState) -> Self {
        panic!("router test crossed the Redis isolation boundary")
    }
}

impl FromRef<TestState> for SessionStore {
    fn from_ref(state: &TestState) -> Self {
        state.sessions.clone()
    }
}

impl FromRef<TestState> for PasswordPolicyConfig {
    fn from_ref(_: &TestState) -> Self {
        Self::default()
    }
}

async fn state() -> TestState {
    let pool = PgPool::connect_lazy("postgresql://unused:unused@127.0.0.1:1/unused").unwrap();
    pool.close().await;
    TestState {
        pool,
        pool_extractions: Arc::new(AtomicUsize::new(0)),
        sessions: SessionStore::in_memory(),
    }
}

fn actor(permission: Option<&str>, sysadmin: bool) -> AuthSession {
    AuthSession {
        user_id: UserId::new(1).unwrap(),
        username: "tester".to_owned(),
        roles: if sysadmin {
            vec![role::SYSADMIN.to_owned()]
        } else {
            vec![]
        },
        perms: permission.into_iter().map(str::to_owned).collect(),
        login_ip: None,
        login_at: None,
    }
}

fn request(method: Method, uri: &str, actor: Option<AuthSession>) -> Request {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(Body::from("{invalid"))
        .unwrap();
    if let Some(actor) = actor {
        request.extensions_mut().insert(actor);
    }
    request
}

// ServiceExt exposes its Service supertrait, so existing Axum dependencies are
// sufficient to drive the real router without a new Tower test dependency.
async fn call<S>(mut service: S, request: Request) -> Response
where
    S: ServiceExt<Request, Response = Response, Error = Infallible>,
{
    std::future::poll_fn(|context| service.poll_ready(context))
        .await
        .unwrap();
    service.call(request).await.unwrap()
}

fn components() -> [Router<TestState>; 4] {
    [
        rhenium_user::admin::routes(),
        rhenium_user::rbac::routes(),
        rhenium_user::security::routes(),
        rhenium_user::admin_routes(),
    ]
}

#[sqlx::test(migrations = "../../../db/migrations")]
#[ignore = "requires a disposable PostgreSQL instance via DATABASE_URL"]
async fn issue_listing_intersects_closed_filter_with_status_and_visibility(
    pool: PgPool,
) -> Result<(), Box<dyn std::error::Error>> {
    sqlx::query(
        "INSERT INTO issue (user_id, title, status, is_visible)
         VALUES (1, 'open', 0, TRUE), (1, 'closed', 4, TRUE), (1, 'hidden', 0, FALSE)",
    )
    .execute(&pool)
    .await?;
    let router = Router::new()
        .nest("/api", rhenium_user::issue_optional_routes::<PgPool>())
        .with_state(pool);
    for (query, total, statuses) in [
        ("", 2, &[4, 0][..]),
        ("?exclude_closed=false", 2, &[4, 0][..]),
        ("?exclude_closed=true", 1, &[0][..]),
        ("?status=4", 1, &[4][..]),
        ("?status=4&exclude_closed=true", 0, &[][..]),
        ("?exclude_closed=true&page=2&page_size=1", 1, &[][..]),
    ] {
        let uri = format!("/api/issues{query}");
        let response = call(router.clone(), request(Method::GET, &uri, None)).await;
        assert_eq!(response.status(), StatusCode::OK, "{uri}");
        let body = to_bytes(response.into_body(), usize::MAX).await?;
        let page: rhenium_core::ApiResponse<
            rhenium_core::PageData<rhenium_user::issue::dto::IssueDto>,
        > = serde_json::from_slice(&body)?;
        let page = page.data.ok_or("successful issue list has no data")?;
        assert_eq!(page.total, total, "{uri}");
        let actual: Vec<_> = page.items.iter().map(|issue| issue.status).collect();
        assert_eq!(actual, statuses, "{uri}");
    }
    Ok(())
}

#[sqlx::test]
async fn remaining_admin_routes_reject_missing_permissions_without_business_io() {
    let state = state().await;
    for (component, method, uri) in [
        (0, Method::POST, "/users/import"),
        (0, Method::PUT, "/users/bad"),
        (1, Method::GET, "/roles"),
        (1, Method::GET, "/roles/bad/users?page=bad"),
        (1, Method::PUT, "/users/bad/roles"),
        (1, Method::GET, "/permissions"),
        (2, Method::GET, "/online-users?page=bad"),
        (2, Method::DELETE, "/online-users/bad"),
        (2, Method::GET, "/login-logs?size=bad"),
        (2, Method::GET, "/login-logs/stats"),
        (2, Method::POST, "/ip-strategies/import/parse"),
        (2, Method::POST, "/ip-strategies/import"),
    ] {
        for router in [
            components().into_iter().nth(component).unwrap(),
            rhenium_user::admin_routes(),
        ] {
            let response = call(
                router.with_state(state.clone()),
                request(method.clone(), uri, Some(actor(None, false))),
            )
            .await;
            assert_eq!(response.status(), StatusCode::FORBIDDEN, "{method} {uri}");
        }
    }
    assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 0);
}

#[sqlx::test]
async fn merged_and_component_routes_enforce_each_method_before_extraction() {
    let state = state().await;
    let pairs = [
        (0, Method::GET, "/users?page=bad", perm::USER_VIEW_ALL),
        (0, Method::POST, "/users", perm::USER_CREATE),
        (
            1,
            Method::GET,
            "/roles/bad/permissions",
            perm::ROLE_VIEW_ALL,
        ),
        (1, Method::PUT, "/roles/bad/permissions", perm::ROLE_UPDATE),
        (
            2,
            Method::GET,
            "/users/bad/ip-strategy",
            perm::WHITELIST_VIEW,
        ),
        (
            2,
            Method::PUT,
            "/users/bad/ip-strategy",
            perm::WHITELIST_MANAGE,
        ),
    ];
    for (component, method, uri, permission) in pairs {
        for router in [
            components().into_iter().nth(component).unwrap(),
            rhenium_user::admin_routes(),
        ] {
            let router = router.with_state(state.clone());
            let denied = call(
                router.clone(),
                request(method.clone(), uri, Some(actor(None, false))),
            )
            .await;
            assert_eq!(denied.status(), StatusCode::FORBIDDEN, "{method} {uri}");
            // A malformed query/path/body produces 400 only after the permission
            // middleware admitted the request. No business I/O is reached.
            for allowed in [actor(Some(permission), false), actor(None, true)] {
                let response =
                    call(router.clone(), request(method.clone(), uri, Some(allowed))).await;
                assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{method} {uri}");
            }
        }
    }
}

#[sqlx::test]
async fn same_path_permissions_cannot_authorize_the_other_method() {
    let state = state().await;
    let router = rhenium_user::admin_routes().with_state(state.clone());
    for (uri, get_permission, write_method, write_permission) in [
        (
            "/users?page=bad",
            perm::USER_VIEW_ALL,
            Method::POST,
            perm::USER_CREATE,
        ),
        (
            "/roles/bad/permissions",
            perm::ROLE_VIEW_ALL,
            Method::PUT,
            perm::ROLE_UPDATE,
        ),
        (
            "/users/bad/ip-strategy",
            perm::WHITELIST_VIEW,
            Method::PUT,
            perm::WHITELIST_MANAGE,
        ),
    ] {
        for (method, permission) in [
            (Method::GET, write_permission),
            (write_method, get_permission),
        ] {
            let response = call(
                router.clone(),
                request(method, uri, Some(actor(Some(permission), false))),
            )
            .await;
            assert_eq!(response.status(), StatusCode::FORBIDDEN);
        }
    }
    assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 0);
}

#[sqlx::test]
async fn role_view_prefix_reaches_the_handler_only_for_matching_permissions() {
    let state = state().await;
    for router in [rhenium_user::rbac::routes(), rhenium_user::admin_routes()] {
        let router = router.with_state(state.clone());
        for permission in [None, Some("role:viewing"), Some(perm::ROLE_UPDATE)] {
            let before = state.pool_extractions.load(Ordering::SeqCst);
            let response = call(
                router.clone(),
                request(Method::GET, "/roles", Some(actor(permission, false))),
            )
            .await;
            assert_eq!(response.status(), StatusCode::FORBIDDEN);
            assert_eq!(state.pool_extractions.load(Ordering::SeqCst), before);
        }
        for allowed in [
            actor(Some(perm::ROLE_VIEW), false),
            actor(Some(perm::ROLE_VIEW_ALL), false),
            actor(None, true),
        ] {
            let before = state.pool_extractions.load(Ordering::SeqCst);
            let response = call(
                router.clone(),
                request(Method::GET, "/roles", Some(allowed)),
            )
            .await;
            // The closed pool deliberately stops list_roles at its first query.
            // The extraction counter independently proves handler entry.
            assert_eq!(state.pool_extractions.load(Ordering::SeqCst), before + 1);
            assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        }
    }
}

#[sqlx::test]
async fn auth_wrapper_rejects_missing_sessions_and_admits_real_memory_sessions(
) -> Result<(), Box<dyn std::error::Error>> {
    let state = state().await;
    let router = rhenium_user::admin_routes::<TestState>()
        .route_layer(middleware::from_fn_with_state(
            state.sessions.clone(),
            rhenium_auth::require_auth_middleware,
        ))
        .with_state(state.clone());
    for (method, uri) in [
        (Method::GET, "/users?page=bad"),
        (Method::POST, "/users"),
        (Method::PUT, "/roles/bad/permissions"),
        (Method::GET, "/users/bad/ip-strategy"),
    ] {
        let response = call(router.clone(), request(method, uri, None)).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }
    assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 0);
    for (permission, expected) in [
        (None, StatusCode::FORBIDDEN),
        (Some(perm::ONLINE_VIEW), StatusCode::OK),
    ] {
        let issued = state
            .sessions
            .issue_session(&actor(permission, false))
            .await?;
        let uri = if expected == StatusCode::OK {
            "/online-users?page=2&page_size=100"
        } else {
            "/online-users"
        };
        let mut request = request(Method::GET, uri, None);
        request
            .headers_mut()
            .insert("authorization", format!("Bearer {}", issued.token).parse()?);
        let response = call(router.clone(), request).await;
        assert_eq!(response.status(), expected);
        if expected == StatusCode::OK {
            let body = to_bytes(response.into_body(), 8192).await?;
            let body: serde_json::Value = serde_json::from_slice(&body)?;
            assert_eq!(body["data"]["items"], serde_json::json!([]));
            assert_eq!(body["data"]["total"], 1);
        } else {
            assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 0);
        }
    }
    assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 1);
    Ok(())
}

#[tokio::test]
async fn default_password_requires_update_permission_and_valid_configuration(
) -> Result<(), Box<dyn std::error::Error>> {
    const PATH: &str = "/api/admin/users/default-password";
    const FIXED: &str = "InitPass123";
    let state = state().await;
    let router = Router::new()
        .nest("/api/admin", rhenium_user::admin_routes())
        .route_layer(middleware::from_fn_with_state(
            state.sessions.clone(),
            rhenium_auth::require_auth_middleware,
        ))
        .with_state(state.clone());
    let configured = |value: &str| {
        Extension(FixedInitialPassword::configured(
            Some(value.to_owned()),
            PasswordPolicyConfig::default(),
        ))
    };
    let valid = router.clone().layer(configured(FIXED));

    let response = call(valid.clone(), request(Method::GET, PATH, None)).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    for permission in [None, Some(perm::USER_VIEW_ALL)] {
        let issued = state
            .sessions
            .issue_session(&actor(permission, false))
            .await?;
        let request = Request::get(PATH)
            .header(header::AUTHORIZATION, format!("Bearer {}", issued.token))
            .body(Body::empty())?;
        let response = call(valid.clone(), request).await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        let body: Value = serde_json::from_slice(&to_bytes(response.into_body(), 8192).await?)?;
        assert!(body["data"].is_null());
    }

    let issued = state
        .sessions
        .issue_session(&actor(Some(perm::USER_UPDATE), false))
        .await?;
    let request = || {
        Request::get(PATH)
            .header(header::AUTHORIZATION, format!("Bearer {}", issued.token))
            .body(Body::empty())
    };
    let response = call(valid, request()?).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    let body: Value = serde_json::from_slice(&to_bytes(response.into_body(), 8192).await?)?;
    assert_eq!(body["data"], json!({"password": FIXED}));

    for router in [router.clone(), router.layer(configured("short1"))] {
        let response = call(router, request()?).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let body: Value = serde_json::from_slice(&to_bytes(response.into_body(), 8192).await?)?;
        assert_eq!(
            body["code"],
            json!(ErrorCode::InitialPasswordModeUnavailable)
        );
        assert!(body["data"].is_null());
    }
    assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 0);
    Ok(())
}

#[tokio::test]
async fn import_conflict_check_requires_unrestricted_create_permission(
) -> Result<(), Box<dyn std::error::Error>> {
    const PATH: &str = "/api/admin/users/import/check";
    let state = state().await;
    let router = Router::new()
        .nest("/api/admin", rhenium_user::admin_routes())
        .route_layer(middleware::from_fn_with_state(
            state.sessions.clone(),
            rhenium_auth::require_auth_middleware,
        ))
        .with_state(state.clone());
    assert_eq!(
        call(router.clone(), request(Method::POST, PATH, None))
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    for (session, restricted, code) in [
        (
            actor(Some(perm::USER_VIEW_ALL), false),
            false,
            ErrorCode::PermForbidden,
        ),
        (
            actor(Some(perm::USER_CREATE), true),
            true,
            ErrorCode::AuthFirstPasswordRequired,
        ),
    ] {
        let issued = state.sessions.issue_session(&session).await?;
        if restricted {
            state
                .sessions
                .require_first_password_for_test(&issued.token)?;
        }
        let mut req = request(Method::POST, PATH, None);
        req.headers_mut().insert(
            header::AUTHORIZATION,
            format!("Bearer {}", issued.token).parse()?,
        );
        let response = call(router.clone(), req).await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        let body: Value = serde_json::from_slice(&to_bytes(response.into_body(), 8192).await?)?;
        assert_eq!(body["code"], json!(code));
    }
    assert_eq!(state.pool_extractions.load(Ordering::SeqCst), 0);
    Ok(())
}

#[tokio::test]
async fn import_conflict_check_rejects_invalid_counts_identifiers_and_fields(
) -> Result<(), Box<dyn std::error::Error>> {
    let state = state().await;
    let router = Router::new()
        .nest("/api/admin", rhenium_user::admin_routes())
        .with_state(state);
    for payload in [
        json!({"items": []}),
        json!({"items": vec![json!({"username": "candidate"}); 2001]}),
        json!({"items": [{"username": "bad!"}]}),
        json!({"items": [{"username": "candidate", "email": "invalid@example"}]}),
        json!({"items": [{"username": "candidate", "student_no": "NO/123"}]}),
        json!({"items": [{"username": "candidate", "password": "fixture"}]}),
        json!({"items": [{"username": "candidate", "profile": {}}]}),
        json!({"items": [{"username": "candidate", "nickname": "fixture"}]}),
        json!({"items": [{"username": "candidate", "unknown": true}]}),
        json!({"items": [{"username": "candidate"}], "unknown": true}),
    ] {
        let req = Request::post("/api/admin/users/import/check")
            .header(header::CONTENT_TYPE, "application/json")
            .extension(actor(Some(perm::USER_CREATE), false))
            .body(Body::from(payload.to_string()))?;
        let response = call(router.clone(), req).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let body: Value = serde_json::from_slice(&to_bytes(response.into_body(), 8192).await?)?;
        assert_eq!(body["code"], json!(ErrorCode::ValidationFailed));
        assert!(body["data"].is_null());
    }
    Ok(())
}
