use axum::{
    body::{to_bytes, Body},
    extract::State,
    http::{header, HeaderMap, Request, StatusCode},
    response::{IntoResponse, Response},
    Extension, Json,
};
use rhenium_auth::{hash_password, LoginGuard, LoginGuardConfig, SessionStore};
use rhenium_core::{AppResult, RequestContext};
use rhenium_infra::{config::HttpConfig, db::PgPool};
use rhenium_user::{
    auth::{dto::LoginRequest, login},
    legacy_hustoj::{login_legacy, LegacyHustoj},
};
use sqlx::postgres::PgConnectOptions;
use std::path::{Path, PathBuf};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const EXEMPT_IP: &str = "172.16.226.97";
const USERNAME: &str = "exempt_fixture";
const PASSWORD: &str = "Isolated-login-test-password!";
const FIXTURE_DB: &str = "rhenium_login_exempt";

struct LegacySession {
    directory: PathBuf,
    id: String,
}

impl LegacySession {
    fn new() -> Result<Self> {
        let id = uuid::Uuid::now_v7().simple().to_string();
        let directory = std::env::temp_dir().join(format!("rhenium-login-exempt-{id}"));
        std::fs::create_dir(&directory)?;
        let session = Self { directory, id };
        let identity = USERNAME.to_ascii_uppercase();
        std::fs::write(
            session.directory.join(format!("sess_{}", session.id)),
            format!("UJNOJ_user_id|s:{}:\"{identity}\";", identity.len()),
        )?;
        Ok(session)
    }

    fn request(&self) -> Result<Request<Body>> {
        Ok(Request::post("/api/auth/login/legacy")
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::HOST, "fixture.example")
            .header(header::ORIGIN, "http://fixture.example")
            .header(header::COOKIE, format!("PHPSESSID={}", self.id))
            .body(Body::from("{}"))?)
    }
}

impl Drop for LegacySession {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

async fn fixture_pool() -> Result<PgPool> {
    let options: PgConnectOptions = std::env::var("RHENIUM_LOGIN_EXEMPT_PG_URL")?.parse()?;
    let disposable_socket = options.get_socket().is_some_and(|socket| {
        socket.starts_with(Path::new("/tmp")) && !matches!(options.get_port(), 0 | 5432)
    });
    let disposable_loopback = options.get_socket().is_none()
        && options.get_host() == "127.0.0.1"
        && !matches!(options.get_port(), 0 | 5432);
    if !(disposable_socket || disposable_loopback) || options.get_database() != Some(FIXTURE_DB) {
        return Err("use a disposable rhenium_login_exempt database on a temporary loopback port or private /tmp socket".into());
    }
    Ok(PgPool::connect_with(options).await?)
}

async fn password_login(
    pool: &PgPool,
    store: &SessionStore,
    guard: &LoginGuard,
    context: RequestContext,
    password: &str,
) -> AppResult<Response> {
    login(
        State(pool.clone()),
        State(store.clone()),
        State(guard.clone()),
        context,
        None,
        HeaderMap::new(),
        Json(LoginRequest {
            username: format!(" {} ", USERNAME.to_ascii_uppercase()),
            password: password.to_owned(),
        }),
    )
    .await
}

async fn expect_response(
    response: AppResult<Response>,
    status: StatusCode,
    code: Option<&str>,
) -> Result {
    let response = response.into_response();
    assert_eq!(response.status(), status);
    assert_eq!(
        response.headers().contains_key(header::SET_COOKIE),
        code.is_none()
    );
    let body: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 65_536).await?)?;
    if let Some(code) = code {
        assert_eq!(body["code"], code);
    } else {
        assert_eq!(body["data"]["username"], USERNAME);
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL initialized with db/DB_init.sql"]
async fn webvpn_exemption_preserves_password_and_legacy_login_controls() -> Result {
    let pool = fixture_pool().await?;
    let store = SessionStore::in_memory().with_epoch_pool(pool.clone());
    let guard = LoginGuard::in_memory(LoginGuardConfig {
        max_fail_attempts: 2,
        ip_rate_limit: 1,
        ip_exempt_list: vec![EXEMPT_IP.to_owned()],
        ..Default::default()
    })?;
    let context = RequestContext {
        trace_id: "login-ip-exempt-fixture".to_owned(),
        client_ip: Some(EXEMPT_IP.parse()?),
    };
    let session = LegacySession::new()?;
    let adapter = LegacyHustoj::new(
        Some(session.directory.clone()),
        1440,
        None,
        HttpConfig::default(),
    )?;

    let mut tx = pool.begin().await?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO user_account (username, password_hash, nickname, password_initialized)
         VALUES ($1, $2, $1, TRUE) RETURNING id",
    )
    .bind(USERNAME)
    .bind(hash_password(PASSWORD.to_owned()).await?)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO legacy_hustoj_user_binding (legacy_user_id, user_id, bound_source)
         VALUES ($1, $2, 'fixture')",
    )
    .bind(USERNAME)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE system_config SET value = jsonb_set(value, '{allow_legacy_login}', 'true')
         WHERE key = 'auth.policy'",
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    let password = |value| password_login(&pool, &store, &guard, context.clone(), value);
    let legacy = || -> Result<_> {
        Ok(login_legacy(
            State(pool.clone()),
            State(store.clone()),
            State(guard.clone()),
            Extension(adapter.clone()),
            context.clone(),
            session.request()?,
        ))
    };

    for _ in 0..2 {
        expect_response(password(PASSWORD).await, StatusCode::OK, None).await?;
        expect_response(legacy()?.await, StatusCode::OK, None).await?;
    }
    for _ in 0..2 {
        expect_response(
            password("wrong password").await,
            StatusCode::UNAUTHORIZED,
            Some("AUTH_INVALID_CREDENTIALS"),
        )
        .await?;
    }
    for response in [password(PASSWORD).await, legacy()?.await] {
        expect_response(response, StatusCode::FORBIDDEN, Some("AUTH_ACCOUNT_LOCKED")).await?;
    }

    guard.clear_login_failures(USERNAME).await?;
    sqlx::query(
        "INSERT INTO user_ip_strategy (user_id, ipv4_mode, is_enabled, created_by)
         VALUES ($1, 'DENY_ALL', TRUE, $1)",
    )
    .bind(id)
    .execute(&pool)
    .await?;
    for response in [password(PASSWORD).await, legacy()?.await] {
        expect_response(response, StatusCode::FORBIDDEN, Some("AUTH_IP_BLOCKED")).await?;
    }

    let logs: Vec<(String, bool, Option<String>)> = sqlx::query_as(
        "SELECT ip, is_success, failure_reason FROM login_log WHERE username = $1 ORDER BY id",
    )
    .bind(USERNAME)
    .fetch_all(&pool)
    .await?;
    assert_eq!(logs.len(), 10);
    for (index, (ip, succeeded, reason)) in logs.into_iter().enumerate() {
        assert_eq!(ip, EXEMPT_IP, "audit row {index}");
        assert_eq!(succeeded, index < 4, "audit row {index}");
        assert_eq!(reason.is_none(), succeeded, "audit row {index}");
    }
    Ok(())
}
