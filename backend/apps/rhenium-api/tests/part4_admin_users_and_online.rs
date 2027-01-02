use axum::{
    body::{to_bytes, Body},
    extract::FromRef,
    http::{header, HeaderMap, Method, Request, StatusCode},
    middleware, Extension, Router,
};
use rhenium_auth::{
    hash_password, require_auth_middleware, verify_password, AuthSession, LoginGuard,
    PasswordPolicyConfig, SessionConfig, SessionStore, VerifyOutcome,
};
use rhenium_core::{ErrorCode, RequestContext, UserId};
use rhenium_infra::cache::{CacheClient, RedisKey};
use rhenium_user::{admin::import::FixedInitialPassword, security::dto::OnlineUsersPageDto};
use serde_json::{json, Value};
use sqlx::PgPool;
use std::collections::HashMap;
use tower::ServiceExt;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const FIXED: &str = "FixtureOwner83";
const ORIGINAL: &str = "FixtureOriginal26!";
const CHANGED: &str = "FixtureChanged52!";
const MANUAL_A: &str = "weak";
const MANUAL_B: &str = " 密码 123 ";
const ONLINE: &str = "/api/admin/online-users";
const IMPORT: &str = "/api/admin/users/import";
const DEFAULT_PASSWORD: &str = "/api/admin/users/default-password";
const FIRST_CHANGE: &str = "/api/users/me/password/first";

#[derive(Clone, FromRef)]
struct State {
    pool: PgPool,
    cache: CacheClient,
    sessions: SessionStore,
    guard: LoginGuard,
    policy: PasswordPolicyConfig,
    config: SessionConfig,
}

impl State {
    fn router(&self, fixed: Option<FixedInitialPassword>) -> Router {
        let mut admin = rhenium_user::admin_routes();
        if let Some(fixed) = fixed {
            admin = admin.layer(Extension(fixed));
        }
        Router::new()
            .nest("/api/admin", admin)
            .nest("/api/users", rhenium_user::user_authenticated_routes())
            .route_layer(middleware::from_fn_with_state(
                self.sessions.clone(),
                require_auth_middleware,
            ))
            .nest("/api/auth", rhenium_user::auth_public_routes())
            .layer(Extension(RequestContext {
                trace_id: "part4-admin-users-online".to_owned(),
                client_ip: Some(std::net::Ipv4Addr::new(192, 0, 2, 42).into()),
            }))
            .with_state(self.clone())
    }

    async fn account(&self, username: &str, nickname: &str, role: &str) -> TestResult<UserId> {
        let id = sqlx::query_scalar(
            "INSERT INTO user_account(username, nickname, password_hash, password_initialized)
             VALUES($1, $2, $3, TRUE) RETURNING id",
        )
        .bind(username)
        .bind(nickname)
        .bind(hash_password(ORIGINAL.to_owned()).await?)
        .fetch_one(&self.pool)
        .await?;
        let assigned = sqlx::query(
            "INSERT INTO user_role(user_id, role_id) SELECT $1, id FROM role WHERE code = $2",
        )
        .bind(id)
        .bind(role)
        .execute(&self.pool)
        .await?;
        assert_eq!(assigned.rows_affected(), 1);
        Ok(id)
    }

    async fn credentials(&self, id: UserId) -> TestResult<(String, bool, bool)> {
        Ok(sqlx::query_as(
            "SELECT password_hash, password_initialized, must_change_initial_password
             FROM user_account WHERE id = $1",
        )
        .bind(id)
        .fetch_one(&self.pool)
        .await?)
    }
}

async fn request(
    router: &Router,
    method: Method,
    path: &str,
    cookie: Option<&str>,
    data: Value,
    status: StatusCode,
) -> TestResult<(Value, HeaderMap)> {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header(header::CONTENT_TYPE, "application/json");
    if let Some(cookie) = cookie {
        request = request.header(header::COOKIE, cookie);
    }
    let response = router
        .clone()
        .oneshot(request.body(Body::from(data.to_string()))?)
        .await?;
    assert_eq!(response.status(), status, "{path}");
    let headers = response.headers().clone();
    let bytes = to_bytes(response.into_body(), 128 * 1024).await?;
    Ok((serde_json::from_slice(&bytes)?, headers))
}

fn assert_no_credentials(response: &Value, passwords: &[&str]) {
    let response = response.to_string();
    for password in passwords {
        let encoded = json!(password).to_string();
        assert!(!response.contains(&encoded[1..encoded.len() - 1]));
    }
    assert!(!response.contains("\"password_hash\""));
}

async fn login(router: &Router, username: &str, password: &str) -> TestResult<(Value, String)> {
    let (response, headers) = request(
        router,
        Method::POST,
        "/api/auth/login",
        None,
        json!({"username": username, "password": password}),
        StatusCode::OK,
    )
    .await?;
    assert_no_credentials(&response, &[password]);
    let cookie = headers
        .get(header::SET_COOKIE)
        .ok_or("missing login cookie")?
        .to_str()?;
    Ok((
        response["data"].clone(),
        cookie
            .split(';')
            .next()
            .ok_or("malformed cookie")?
            .to_owned(),
    ))
}

async fn update(
    router: &Router,
    id: UserId,
    cookie: &str,
    payload: Value,
    status: StatusCode,
) -> TestResult<Value> {
    Ok(request(
        router,
        Method::PUT,
        &format!("/api/admin/users/{id}"),
        Some(cookie),
        payload,
        status,
    )
    .await?
    .0)
}

async fn get(
    router: &Router,
    path: &str,
    cookie: Option<&str>,
    status: StatusCode,
) -> TestResult<Value> {
    Ok(
        request(router, Method::GET, path, cookie, Value::Null, status)
            .await?
            .0,
    )
}

async fn me(router: &Router, cookie: &str, status: StatusCode) -> TestResult<Value> {
    get(router, "/api/users/me", Some(cookie), status).await
}

async fn verify_reset(
    state: &State,
    router: &Router,
    owner: &str,
    admin: &str,
    owner_id: UserId,
) -> TestResult<String> {
    let target = state
        .account("part4_target", "Target nickname", "user")
        .await?;
    let (original_login, old_cookie) = login(router, "part4_target", ORIGINAL).await?;
    assert_eq!(original_login["roles"], json!(["user"]));
    let before = state.credentials(target).await?;
    let mode = json!({"reset_password_mode": "OWNER_DEFAULT"});
    let conflict = update(
        router,
        target,
        owner,
        json!({"reset_password_mode": "OWNER_DEFAULT", "reset_password": CHANGED}),
        StatusCode::BAD_REQUEST,
    )
    .await?;
    assert_eq!(conflict["code"], json!(ErrorCode::ValidationFailed));
    assert_no_credentials(&conflict, &[CHANGED, FIXED]);
    for fixed in [
        None,
        Some(FixedInitialPassword::configured(
            Some("weak.".to_owned()),
            state.policy,
        )),
    ] {
        let unavailable = update(
            &state.router(fixed),
            target,
            owner,
            mode.clone(),
            StatusCode::BAD_REQUEST,
        )
        .await?;
        assert_eq!(
            unavailable["code"],
            json!(ErrorCode::InitialPasswordModeUnavailable)
        );
        assert_no_credentials(&unavailable, &[FIXED, "weak."]);
        let after = state.credentials(target).await?;
        assert!(after == before);
        me(router, &old_cookie, StatusCode::OK).await?;
    }
    let owner_before = state.credentials(owner_id).await?;
    let hierarchy = update(router, owner_id, admin, mode.clone(), StatusCode::FORBIDDEN).await?;
    assert_eq!(hierarchy["code"], json!(ErrorCode::PermForbidden));
    assert!(state.credentials(owner_id).await? == owner_before);
    let forbidden = update(
        router,
        target,
        &old_cookie,
        mode.clone(),
        StatusCode::FORBIDDEN,
    )
    .await?;
    assert_eq!(forbidden["code"], json!(ErrorCode::PermForbidden));

    state
        .cache
        .set_json(RedisKey::UserProfile(target), &json!("stale fixture"))
        .await?;
    let reset = update(router, target, owner, mode.clone(), StatusCode::OK).await?;
    assert_no_credentials(&reset, &[FIXED, ORIGINAL]);
    assert!(reset["data"].get("reset_password").is_none());
    assert_eq!(reset["data"]["password_initialized"], false);
    assert_eq!(reset["data"]["max_role_rank"], 0);
    let (hash, initialized, restricted) = state.credentials(target).await?;
    assert!(!initialized && restricted && hash.starts_with("$argon2id$"));
    assert!(state
        .cache
        .get_json::<Value>(RedisKey::UserProfile(target))
        .await
        .is_none());
    let stale = me(router, &old_cookie, StatusCode::UNAUTHORIZED).await?;
    assert_eq!(stale["code"], json!(ErrorCode::AuthTokenExpired));
    let (first, first_cookie) = login(router, "part4_target", FIXED).await?;
    assert_eq!(first["first_password_required"], true);
    assert_eq!(first["roles"], json!([]));
    assert_eq!(first["perms"], json!([]));
    let blocked = me(router, &first_cookie, StatusCode::FORBIDDEN).await?;
    assert_eq!(blocked["code"], json!(ErrorCode::AuthFirstPasswordRequired));
    let (blocked, _) = request(
        router,
        Method::GET,
        DEFAULT_PASSWORD,
        Some(&first_cookie),
        Value::Null,
        StatusCode::FORBIDDEN,
    )
    .await?;
    assert_eq!(blocked["code"], json!(ErrorCode::AuthFirstPasswordRequired));
    assert_no_credentials(&blocked, &[FIXED]);
    let first_change = request(
        router,
        Method::PUT,
        FIRST_CHANGE,
        Some(&first_cookie),
        json!({"new_password": CHANGED}),
        StatusCode::OK,
    )
    .await?;
    assert_no_credentials(&first_change.0, &[CHANGED, FIXED]);
    me(router, &first_cookie, StatusCode::UNAUTHORIZED).await?;
    let (changed, changed_cookie) = login(router, "part4_target", CHANGED).await?;
    assert_ne!(changed["first_password_required"], true);
    assert_eq!(changed["password_initialized"], true);
    assert_eq!(changed["roles"], original_login["roles"]);
    assert_eq!(changed["perms"], original_login["perms"]);
    me(router, &changed_cookie, StatusCode::OK).await?;

    update(router, target, owner, mode, StatusCode::OK).await?;
    let custom = update(
        router,
        target,
        owner,
        json!({"reset_password": ORIGINAL}),
        StatusCode::OK,
    )
    .await?;
    assert_no_credentials(&custom, &[ORIGINAL, FIXED]);
    let (hash, initialized, restricted) = state.credentials(target).await?;
    assert!(!initialized && !restricted && hash.starts_with("$argon2id$"));
    let (custom_login, cookie) = login(router, "part4_target", ORIGINAL).await?;
    assert_ne!(custom_login["first_password_required"], true);
    assert_eq!(custom_login["roles"], original_login["roles"]);
    let audits: Vec<Value> = sqlx::query_scalar(
        "SELECT to_jsonb(l) FROM operation_log l WHERE target_id=$1 AND target_type='user' AND op_type='UPDATE'",
    ).bind(target.get()).fetch_all(&state.pool).await?;
    assert_eq!(audits.len(), 3);
    for audit in audits {
        assert!(audit["detail"].is_null());
        assert_no_credentials(&audit, &[ORIGINAL, FIXED, CHANGED]);
    }
    Ok(cookie)
}

async fn verify_manual_import(state: &State, router: &Router, owner: &str) -> TestResult {
    let oversized = "密".repeat(129);
    let control = "fixture\tinvalid";
    let reserved_message = "密码不能使用保留值 reset";
    for (password, batch_password, message) in [
        (None, None, "手动初始密码缺失"),
        (Some("   "), None, "手动初始密码缺失"),
        (Some(control), None, "手动初始密码不能包含控制字符"),
        (
            Some(oversized.as_str()),
            None,
            "手动初始密码长度不能超过 128 个字符",
        ),
        (Some("reset"), None, reserved_message),
        (Some("RESET"), None, reserved_message),
        (Some(" reset "), None, reserved_message),
        (Some(MANUAL_B), Some(FIXED), "初始化方式和密码字段不匹配"),
    ] {
        let mut row = json!({"username": "part4_manual_b"});
        if let Some(password) = password {
            row["password"] = json!(password);
        }
        let mut data = json!({
            "initial_password_mode": "MANUAL_PER_ROW",
            "items": [{"username": "part4_manual_a", "password": MANUAL_A}, row],
        });
        if let Some(batch_password) = batch_password {
            data["initial_password"] = json!(batch_password);
        }
        let (response, _) = request(
            router,
            Method::POST,
            IMPORT,
            Some(owner),
            data,
            StatusCode::BAD_REQUEST,
        )
        .await?;
        assert_eq!(response["code"], json!(ErrorCode::ValidationFailed));
        assert_eq!(response["message"], message);
        assert_no_credentials(
            &response,
            &[
                MANUAL_A, MANUAL_B, FIXED, control, &oversized, "   ", "RESET", " reset ",
            ],
        );
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM user_account WHERE username IN ('part4_manual_a', 'part4_manual_b')",
        ).fetch_one(&state.pool).await?;
        assert_eq!(count, 0);
    }
    let (response, headers) = request(
        router,
        Method::POST,
        IMPORT,
        Some(owner),
        json!({
            "initial_password_mode": "MANUAL_PER_ROW",
            "items": [
                {"username": "part4_manual_a", "password": MANUAL_A, "need_change_password": true},
                {"username": "part4_manual_b", "password": MANUAL_B, "need_change_password": false},
            ]
        }),
        StatusCode::CREATED,
    )
    .await?;
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    assert_eq!(response["data"]["created_count"], 2);
    assert_no_credentials(&response, &[MANUAL_A, MANUAL_B]);
    let rows = response["data"]["items"]
        .as_array()
        .ok_or("missing imported users")?;
    assert_eq!(rows.len(), 2);
    for (row, (name, password, initialized)) in rows.iter().zip([
        ("part4_manual_a", MANUAL_A, false),
        ("part4_manual_b", MANUAL_B, true),
    ]) {
        assert!(row["generated_password"].is_null());
        assert_eq!(row["user"]["username"], name);
        assert_eq!(row["user"]["password_initialized"], initialized);
        assert_eq!(row["user"]["max_role_rank"], 0);
        let (hash, db_initialized, restricted) = state
            .credentials(serde_json::from_value(row["user"]["id"].clone())?)
            .await?;
        assert_eq!(db_initialized, initialized);
        assert!(!restricted && hash.starts_with("$argon2id$"));
        assert!(matches!(
            verify_password(password.to_owned(), hash).await?,
            VerifyOutcome::Verified
        ));
    }
    let audit: Value =
        sqlx::query_scalar("SELECT to_jsonb(l) FROM operation_log l WHERE op_type = 'IMPORT'")
            .fetch_one(&state.pool)
            .await?;
    assert_no_credentials(&audit, &[MANUAL_A, MANUAL_B]);

    let (manual, manual_cookie) = login(router, "part4_manual_a", MANUAL_A).await?;
    assert_eq!(manual["username"], "part4_manual_a");
    assert_ne!(manual["first_password_required"], true);
    let (initialized, _) = login(router, "part4_manual_b", MANUAL_B).await?;
    assert_eq!(initialized["username"], "part4_manual_b");
    assert_ne!(initialized["first_password_required"], true);

    let (rejected, _) = request(
        router,
        Method::PUT,
        FIRST_CHANGE,
        Some(&manual_cookie),
        json!({"new_password": MANUAL_B}),
        StatusCode::BAD_REQUEST,
    )
    .await?;
    assert_eq!(rejected["code"], json!(ErrorCode::ValidationFailed));
    assert_no_credentials(&rejected, &[MANUAL_A, MANUAL_B]);
    let (changed, _) = request(
        router,
        Method::PUT,
        FIRST_CHANGE,
        Some(&manual_cookie),
        json!({"new_password": CHANGED}),
        StatusCode::OK,
    )
    .await?;
    assert_no_credentials(&changed, &[MANUAL_A, MANUAL_B, CHANGED]);
    login(router, "part4_manual_a", CHANGED).await?;
    Ok(())
}

async fn verify_online(state: &State, router: &Router, owner: &str, ordinary: &str) -> TestResult {
    let missing = UserId::new(900_004).ok_or("invalid missing user fixture")?;
    let epoch = state.sessions.authoritative_user_epoch(missing).await?;
    state
        .sessions
        .issue_with_epoch(
            &AuthSession {
                user_id: missing,
                username: "part4_missing".to_owned(),
                roles: vec!["teacher".to_owned()],
                perms: Vec::new(),
                login_ip: None,
                login_at: None,
            },
            epoch,
        )
        .await?;
    let unauthorized = get(router, ONLINE, None, StatusCode::UNAUTHORIZED).await?;
    assert_eq!(unauthorized["code"], json!(ErrorCode::AuthUnauthorized));
    let forbidden = get(router, ONLINE, Some(ordinary), StatusCode::FORBIDDEN).await?;
    assert_eq!(forbidden["code"], json!(ErrorCode::PermForbidden));
    async fn nickname_queries(pool: &PgPool) -> TestResult<i64> {
        Ok(sqlx::query_scalar(
            "SELECT COALESCE(SUM(calls), 0)::bigint FROM pg_stat_statements WHERE query = $1",
        )
        .bind("SELECT id, nickname FROM user_account WHERE id = ANY($1)")
        .fetch_one(pool)
        .await?)
    }
    let before = nickname_queries(&state.pool).await?;
    let mut nicknames = HashMap::new();
    for page in 1..=3 {
        let response = get(
            router,
            &format!("{ONLINE}?page={page}&page_size=2"),
            Some(owner),
            StatusCode::OK,
        )
        .await?;
        let result: OnlineUsersPageDto = serde_json::from_value(response["data"].clone())?;
        assert_eq!(
            (result.total, result.total_pages, result.online_admin_count),
            (4, 2, 3)
        );
        assert_eq!((result.page, result.page_size), (page, 2));
        assert_eq!(result.token_ttl_secs, 4200);
        assert_eq!(result.items.len(), if page <= 2 { 2 } else { 0 });
        assert_eq!(
            nickname_queries(&state.pool).await? - before,
            i64::from(page.min(2))
        );
        for item in result.items {
            assert!((1..=4200).contains(&item.ttl_secs));
            assert!(nicknames.insert(item.username, item.nickname).is_none());
        }
    }
    assert_eq!(
        nicknames,
        HashMap::from([
            ("part4_owner".to_owned(), "Owner nickname".to_owned()),
            ("part4_admin".to_owned(), "Admin nickname".to_owned()),
            ("part4_target".to_owned(), "Target nickname".to_owned()),
            ("part4_missing".to_owned(), "part4_missing".to_owned()),
        ])
    );
    Ok(())
}

#[tokio::test]
#[ignore = "requires seeded PostgreSQL with pg_stat_statements and dedicated Redis via RHENIUM_PART4_PG_URL and RHENIUM_PART4_REDIS_URL"]
async fn part4_admin_users_and_online() -> TestResult {
    let pool = PgPool::connect(&std::env::var("RHENIUM_PART4_PG_URL")?).await?;
    let redis = redis::Client::open(std::env::var("RHENIUM_PART4_REDIS_URL")?)?;
    let cache = CacheClient::new(redis::aio::ConnectionManager::new(redis).await?);
    let config = SessionConfig {
        token_ttl_secs: 4200,
        ..SessionConfig::default()
    };
    let policy = PasswordPolicyConfig::default();
    let state = State {
        sessions: SessionStore::with_config(cache.clone(), config)?.with_epoch_pool(pool.clone()),
        guard: LoginGuard::new(cache.clone()),
        pool,
        cache,
        policy,
        config,
    };
    let owner_id = state
        .account("part4_owner", "Owner nickname", "sysadmin")
        .await?;
    state
        .account("part4_admin", "Admin nickname", "admin")
        .await?;
    let router = state.router(Some(FixedInitialPassword::configured(
        Some(FIXED.to_owned()),
        policy,
    )));
    let (_, owner) = login(&router, "part4_owner", ORIGINAL).await?;
    let (_, admin) = login(&router, "part4_admin", ORIGINAL).await?;
    let ordinary = verify_reset(&state, &router, &owner, &admin, owner_id).await?;
    verify_online(&state, &router, &owner, &ordinary).await?;
    verify_manual_import(&state, &router, &owner).await
}
