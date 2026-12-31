use axum::{
    body::{to_bytes, Body},
    extract::FromRef,
    http::{header, Method, Request, StatusCode},
    middleware, Extension, Router,
};
use rhenium_auth::{
    hash_password, require_auth_middleware, LoginGuard, PasswordPolicyConfig, SessionConfig,
    SessionStore,
};
use rhenium_core::{ErrorCode, RequestContext};
use rhenium_infra::{cache::CacheClient, db::PgPool};
use serde_json::json;
use tower::ServiceExt;

const SEED: &str = include_str!("../../../../db/seed/001_init_rbac_languages.sql");

#[derive(Clone, FromRef)]
struct State {
    pool: PgPool,
    cache: CacheClient,
    sessions: SessionStore,
    guard: LoginGuard,
    policy: PasswordPolicyConfig,
    config: SessionConfig,
}

#[sqlx::test(migrations = "../../../db/migrations")]
#[ignore = "requires isolated PostgreSQL and Redis via RHENIUM_ITEM76_REDIS_URL"]
async fn enrolled_inactive_accounts_stay_locked_and_active_collaborators_can_log_in(
    pool: PgPool,
) -> Result<(), Box<dyn std::error::Error>> {
    sqlx::raw_sql(SEED).execute(&pool).await?;
    let redis_url = std::env::var("RHENIUM_ITEM76_REDIS_URL")?;
    let redis = redis::Client::open(redis_url)?;
    let cache = CacheClient::new(redis::aio::ConnectionManager::new(redis).await?);
    let sessions = SessionStore::with_config(cache.clone(), SessionConfig::default())?
        .with_epoch_pool(pool.clone());
    let state = State {
        pool: pool.clone(),
        cache: cache.clone(),
        sessions,
        guard: LoginGuard::new(cache),
        policy: PasswordPolicyConfig::default(),
        config: SessionConfig::default(),
    };
    let app = Router::new()
        .nest("/api/auth", rhenium_user::auth_public_routes())
        .nest(
            "/api/admin",
            rhenium_contest::admin_routes().route_layer(middleware::from_fn_with_state(
                state.sessions.clone(),
                require_auth_middleware,
            )),
        )
        .layer(Extension(RequestContext {
            trace_id: "item76-login-rejection".to_owned(),
            client_ip: None,
        }))
        .with_state(state);

    let password = "Item76SafePassword83!";
    let password_hash = hash_password(password.to_owned()).await?;
    let owner: i64 = sqlx::query_scalar(
        "INSERT INTO user_account (username, nickname, password_hash, password_initialized)
         VALUES ('item76_owner', 'Owner', $1, TRUE) RETURNING id",
    )
    .bind(&password_hash)
    .fetch_one(&pool)
    .await?;
    sqlx::query(
        "INSERT INTO user_role (user_id, role_id)
         SELECT $1, id FROM role WHERE code = 'sysadmin'",
    )
    .bind(owner)
    .execute(&pool)
    .await?;
    let disabled: i64 = sqlx::query_scalar(
        "INSERT INTO user_account (username, nickname, password_hash, password_initialized, is_disabled)
         VALUES ('item76_disabled', 'Disabled', $1, TRUE, TRUE) RETURNING id",
    )
    .bind(&password_hash)
    .fetch_one(&pool)
    .await?;
    let expired: i64 = sqlx::query_scalar(
        "INSERT INTO user_account (username, nickname, password_hash, password_initialized, expire_at)
         VALUES ('item76_expired', 'Expired', $1, TRUE, NOW() - INTERVAL '1 day') RETURNING id",
    )
    .bind(&password_hash)
    .fetch_one(&pool)
    .await?;
    let collaborator: i64 = sqlx::query_scalar(
        "INSERT INTO user_account (username, nickname, password_hash, password_initialized)
         VALUES ('item76_active', 'Active', $1, TRUE) RETURNING id",
    )
    .bind(&password_hash)
    .fetch_one(&pool)
    .await?;
    let language: i64 = sqlx::query_scalar("SELECT id FROM language WHERE name = 'C++ 17'")
        .fetch_one(&pool)
        .await?;
    let problem: i64 = sqlx::query_scalar(
        "INSERT INTO problem (title, created_by, updated_by)
         VALUES ('Item 76 fixture problem', $1, $1) RETURNING id",
    )
    .bind(owner)
    .fetch_one(&pool)
    .await?;
    sqlx::query("INSERT INTO problem_language (problem_id, language_id) VALUES ($1, $2)")
        .bind(problem)
        .bind(language)
        .execute(&pool)
        .await?;
    let contest: i64 = sqlx::query_scalar(
        "INSERT INTO contest (creator_id, title, start_time, end_time)
         VALUES ($1, 'Item 76 login boundary', NOW(), NOW() + INTERVAL '1 hour') RETURNING id",
    )
    .bind(owner)
    .fetch_one(&pool)
    .await?;
    sqlx::query("INSERT INTO contest_collaborator (contest_id, user_id) VALUES ($1, $2)")
        .bind(contest)
        .bind(collaborator)
        .execute(&pool)
        .await?;

    let owner_cookie = login(&app, "item76_owner", password).await?;
    let resolved = request(
        &app,
        Method::POST,
        "/api/admin/contests/users/resolve",
        Some(&owner_cookie),
        json!({"usernames": ["item76_disabled", "item76_expired"]}),
        StatusCode::OK,
    )
    .await?;
    let resolved_ids = resolved["data"]["matched"]
        .as_array()
        .ok_or("resolve response omitted matched users")?
        .iter()
        .map(|user| user["user_id"].as_i64().ok_or("missing user id"))
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(resolved_ids, vec![disabled, expired]);
    request(
        &app,
        Method::POST,
        &format!("/api/admin/contests/{contest}/participants"),
        Some(&owner_cookie),
        json!({"user_ids": resolved_ids}),
        StatusCode::OK,
    )
    .await?;

    let create_payload = |participants: Vec<i64>, collaborators: Vec<i64>| {
        json!({
            "title": "Item 76 create participant test",
            "access_mode": "public",
            "is_visible": true,
            "hide_admin_in_rank": true,
            "start_time": "2099-01-01T00:00:00Z",
            "end_time": "2099-01-01T01:00:00Z",
            "language_ids": [language],
            "problems": [{"problem_id": problem, "display_seq": 0}],
            "participant_ids": participants,
            "collaborator_ids": collaborators
        })
    };
    let created = request(
        &app,
        Method::POST,
        "/api/admin/contests",
        Some(&owner_cookie),
        create_payload(vec![disabled, expired], vec![collaborator]),
        StatusCode::CREATED,
    )
    .await?;
    let created_id = created["data"]["id"]
        .as_i64()
        .ok_or("create response omitted contest id")?;
    let created_participants: Vec<i64> = sqlx::query_scalar(
        "SELECT user_id FROM contest_user WHERE contest_id = $1 ORDER BY user_id",
    )
    .bind(created_id)
    .fetch_all(&pool)
    .await?;
    assert_eq!(created_participants, vec![disabled, expired]);
    for inactive in [disabled, expired] {
        request(
            &app,
            Method::POST,
            "/api/admin/contests",
            Some(&owner_cookie),
            create_payload(Vec::new(), vec![inactive]),
            StatusCode::BAD_REQUEST,
        )
        .await?;
        request(
            &app,
            Method::PUT,
            &format!("/api/admin/contests/{contest}/collaborators"),
            Some(&owner_cookie),
            json!({"user_ids": [inactive]}),
            StatusCode::BAD_REQUEST,
        )
        .await?;
    }

    for username in ["item76_disabled", "item76_expired"] {
        let response = app
            .clone()
            .oneshot(
                Request::post("/api/auth/login")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        json!({"username": username, "password": password}).to_string(),
                    ))?,
            )
            .await?;
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert!(response.headers().get(header::SET_COOKIE).is_none());
        let body: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 4096).await?)?;
        assert_eq!(
            body["code"],
            serde_json::json!(ErrorCode::AuthAccountLocked)
        );
    }

    let response = app
        .oneshot(
            Request::post("/api/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({"username": "item76_active", "password": password}).to_string(),
                ))?,
        )
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(response.headers().get(header::SET_COOKIE).is_some());
    let body: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 4096).await?)?;
    assert_eq!(body["data"]["username"], "item76_active");

    let member_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM contest_user WHERE contest_id = $1 AND user_id = ANY($2)",
    )
    .bind(contest)
    .bind([disabled, expired])
    .fetch_one(&pool)
    .await?;
    assert_eq!(member_count, 2);
    Ok(())
}

async fn login(
    app: &Router,
    username: &str,
    password: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    let response = app
        .clone()
        .oneshot(
            Request::post("/api/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({"username": username, "password": password}).to_string(),
                ))?,
        )
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    response
        .headers()
        .get(header::SET_COOKIE)
        .and_then(|cookie| cookie.to_str().ok())
        .and_then(|cookie| cookie.split(';').next())
        .map(str::to_owned)
        .ok_or_else(|| "login did not issue a session cookie".into())
}

async fn request(
    app: &Router,
    method: Method,
    path: &str,
    cookie: Option<&str>,
    body: serde_json::Value,
    expected_status: StatusCode,
) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header(header::CONTENT_TYPE, "application/json");
    if let Some(cookie) = cookie {
        request = request.header(header::COOKIE, cookie);
    }
    let response = app
        .clone()
        .oneshot(request.body(Body::from(body.to_string()))?)
        .await?;
    assert_eq!(response.status(), expected_status, "{path}");
    Ok(serde_json::from_slice(
        &to_bytes(response.into_body(), 8192).await?,
    )?)
}
