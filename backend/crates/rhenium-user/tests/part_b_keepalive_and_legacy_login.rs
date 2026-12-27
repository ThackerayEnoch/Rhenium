use axum::{
    body::{to_bytes, Body},
    extract::State,
    http::{header, Request, StatusCode},
    response::{IntoResponse, Response},
    Extension, Json,
};
use rhenium_auth::{AuthSession, CurrentUser, LoginGuard, LoginGuardConfig, SessionStore};
use rhenium_core::{AppResult, RequestContext, UserId};
use rhenium_infra::{config::HttpConfig, db::PgPool};
use rhenium_user::{
    auth::{dto::RegisterRequest, register},
    legacy_hustoj::{
        login_legacy, LegacyHustoj, LegacyUser, LegacyUserSource, MySqlLegacyUserSource,
    },
};
use serde_json::Value;
use sqlx::types::time::{Date, OffsetDateTime, PrimitiveDateTime, Time};
use std::{
    future::Future,
    path::PathBuf,
    pin::Pin,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
};
use tokio::sync::Barrier;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const EMAIL: &str = "shared-part-b@example.org";
const LEGACY: &str = "/api/auth/login/legacy";

#[tokio::test]
async fn keepalive_returns_fresh_nonces_and_disables_caching() -> Result {
    let actor = AuthSession {
        user_id: UserId::try_from(1)?,
        username: "fixture".into(),
        roles: vec![],
        perms: vec![],
        login_ip: None,
        login_at: None,
    };
    let mut nonces = Vec::new();
    for _ in 0..2 {
        let response = rhenium_user::auth::keepalive(CurrentUser(actor.clone()))
            .await?
            .into_response();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        let value = body(response).await?;
        let nonce = value["data"].as_str().ok_or("response has no nonce")?;
        assert_eq!(nonce.len(), 32);
        assert!(nonce
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
        nonces.push(nonce.to_owned());
    }
    assert_ne!(nonces[0], nonces[1]);
    Ok(())
}

#[derive(Default)]
struct Source {
    calls: AtomicUsize,
    gate: Option<Arc<Barrier>>,
}

impl LegacyUserSource for Source {
    fn lookup<'a>(
        &'a self,
        identity: &'a str,
    ) -> Pin<Box<dyn Future<Output = AppResult<Option<LegacyUser>>> + Send + 'a>> {
        Box::pin(async move {
            self.calls.fetch_add(1, Ordering::SeqCst);
            if let Some(gate) = &self.gate {
                gate.wait().await;
                gate.wait().await;
            }
            let reg_time = if identity == "expired_legacy" {
                Date::from_ordinal_date(2000, 1)
                    .ok()
                    .map(|date| PrimitiveDateTime::new(date, Time::MIDNIGHT))
            } else {
                let now = OffsetDateTime::now_utc();
                Some(PrimitiveDateTime::new(now.date(), now.time()))
            };
            Ok(Some(LegacyUser {
                user_id: identity.to_owned(),
                password: Some("fixture_hash".into()),
                nick: Some("Legacy fixture".into()),
                email: Some(EMAIL.into()),
                reg_time,
                school: Some("Fixture school".into()),
                defunct: Some(
                    if identity == "defunct_legacy" {
                        "Y"
                    } else {
                        "N"
                    }
                    .into(),
                ),
            }))
        })
    }
}

struct Fixture {
    pool: PgPool,
    store: SessionStore,
    guard: LoginGuard,
    dir: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Fixture {
    async fn new() -> Result<Self> {
        let pool = PgPool::connect(&std::env::var("RHENIUM_PART_B_PG_URL")?).await?;
        let store = SessionStore::in_memory().with_epoch_pool(pool.clone());
        let guard = LoginGuard::in_memory(LoginGuardConfig {
            ip_rate_limit: 100,
            ..Default::default()
        })?;
        let dir = std::env::temp_dir().join(format!("rhenium-b1-{}", uuid::Uuid::now_v7()));
        std::fs::create_dir(&dir)?;
        Ok(Self {
            pool,
            store,
            guard,
            dir,
        })
    }

    fn adapter(&self, source: Option<Arc<dyn LegacyUserSource>>) -> AppResult<LegacyHustoj> {
        LegacyHustoj::new(Some(self.dir.clone()), 1440, source, HttpConfig::default())
    }

    fn request(&self, identity: &str) -> Result<Request<Body>> {
        let sid = uuid::Uuid::now_v7().simple().to_string();
        std::fs::write(
            self.dir.join(format!("sess_{sid}")),
            format!("UJNOJ_user_id|s:{}:\"{identity}\";", identity.len()),
        )?;
        Ok(Request::post(LEGACY)
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::HOST, "fixture.example")
            .header(header::ORIGIN, "http://fixture.example")
            .header(header::COOKIE, format!("PHPSESSID={sid}"))
            .body(Body::from("{}"))?)
    }

    async fn login(&self, adapter: LegacyHustoj, request: Request<Body>) -> Response {
        login_legacy(
            State(self.pool.clone()),
            State(self.store.clone()),
            State(self.guard.clone()),
            Extension(adapter),
            RequestContext {
                trace_id: "part-b-fixture".into(),
                client_ip: Some([192, 0, 2, 10].into()),
            },
            request,
        )
        .await
        .into_response()
    }

    async fn policy(&self, enabled: bool) -> Result {
        sqlx::query("UPDATE system_config SET value=jsonb_set(value,'{allow_legacy_login}',to_jsonb($1::boolean)) WHERE key='auth.policy'")
            .bind(enabled).execute(&self.pool).await?;
        Ok(())
    }

    async fn writes(&self) -> Result<(i64, i64, i64, i64, i64)> {
        Ok(sqlx::query_as(
            "SELECT (SELECT count(*) FROM user_account), (SELECT count(*) FROM user_statistics),
            (SELECT count(*) FROM user_role), (SELECT count(*) FROM legacy_hustoj_user_binding),
            (SELECT version FROM cache_epoch WHERE scope='user_create' AND entity_id=0)",
        )
        .fetch_one(&self.pool)
        .await?)
    }

    async fn local_account(&self, username: &str, role: &str) -> Result<i64> {
        let mut tx = self.pool.begin().await?;
        let id = sqlx::query_scalar(
            "INSERT INTO user_account (username,password_hash,nickname,password_initialized)
             VALUES ($1,'fixture',$1,TRUE) RETURNING id",
        )
        .bind(username)
        .fetch_one(&mut *tx)
        .await?;
        let assigned = sqlx::query(
            "INSERT INTO user_role (user_id,role_id) SELECT $1,id FROM role WHERE code=$2",
        )
        .bind(id)
        .bind(role)
        .execute(&mut *tx)
        .await?;
        assert_eq!(assigned.rows_affected(), 1);
        tx.commit().await?;
        Ok(id)
    }

    async fn bind(&self, identity: &str, id: i64) -> Result {
        sqlx::query(
            "INSERT INTO legacy_hustoj_user_binding (legacy_user_id,user_id,bound_source)
             VALUES ($1,$2,'fixture')",
        )
        .bind(identity)
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

async fn body(response: Response) -> Result<Value> {
    Ok(serde_json::from_slice(
        &to_bytes(response.into_body(), 65_536).await?,
    )?)
}

async fn denied(response: Response, status: u16, code: &str) -> Result {
    assert_eq!(response.status().as_u16(), status);
    assert!(!response.headers().contains_key(header::SET_COOKIE));
    assert_eq!(body(response).await?["code"], code);
    Ok(())
}

fn session_cookie(response: &Response) -> Result<String> {
    let cookie = response.headers()[header::SET_COOKIE].to_str()?;
    assert!(cookie.contains("; HttpOnly"));
    let token = cookie
        .split(';')
        .next()
        .and_then(|value| value.strip_prefix("Authorization="))
        .ok_or("missing session token")?;
    Ok(token.to_owned())
}

async fn success(response: Response, initialized: bool) -> Result<i64> {
    assert_eq!(response.status(), StatusCode::OK);
    assert!(!session_cookie(&response)?.is_empty());
    let value = body(response).await?;
    assert_eq!(value["data"]["password_initialized"], initialized);
    assert!(value["data"].get("token").is_none());
    Ok(value["data"]["id"].as_i64().ok_or("missing user id")?)
}

async fn admission(f: &Fixture) -> Result {
    let source = Arc::new(Source::default());
    let missing_dir = LegacyHustoj::new(None, 1440, Some(source.clone()), HttpConfig::default())?;
    f.policy(false).await?;
    denied(
        f.login(missing_dir.clone(), f.request("blocked")?).await,
        403,
        "PERM_FORBIDDEN",
    )
    .await?;
    f.policy(true).await?;
    let mut cross_site = f.request("blocked")?;
    cross_site
        .headers_mut()
        .insert("sec-fetch-site", "cross-site".parse()?);
    denied(
        f.login(missing_dir.clone(), cross_site).await,
        403,
        "PERM_FORBIDDEN",
    )
    .await?;
    let mut wrong_origin = f.request("blocked")?;
    wrong_origin
        .headers_mut()
        .insert(header::ORIGIN, "https://foreign.example".parse()?);
    denied(
        f.login(missing_dir.clone(), wrong_origin).await,
        403,
        "PERM_FORBIDDEN",
    )
    .await?;
    let mut wrong_type = f.request("blocked")?;
    wrong_type.headers_mut().remove(header::CONTENT_TYPE);
    denied(
        f.login(missing_dir.clone(), wrong_type).await,
        400,
        "BAD_REQUEST",
    )
    .await?;
    for _ in 0..98 {
        f.guard.check_ip_rate_limit("192.0.2.10").await?;
    }
    denied(
        f.login(missing_dir.clone(), f.request("blocked")?).await,
        503,
        "SERVICE_UNAVAILABLE",
    )
    .await?;
    denied(
        f.login(missing_dir, f.request("blocked")?).await,
        429,
        "RATE_LIMIT_EXCEEDED",
    )
    .await?;
    assert_eq!(source.calls.load(Ordering::SeqCst), 0);
    f.guard.clear_login_failures("blocked").await?;
    Ok(())
}

async fn native_register(
    f: &Fixture,
    username: &str,
    student_no: Option<&str>,
) -> AppResult<Response> {
    register(
        State(f.pool.clone()),
        State(Default::default()),
        Json(RegisterRequest {
            username: username.into(),
            password: "Fixture-password1".into(),
            nickname: None,
            email: None,
            student_no: student_no.map(str::to_owned),
        }),
    )
    .await
}

async fn existing_accounts(f: &Fixture) -> Result {
    let source = Arc::new(Source::default());
    let adapter = f.adapter(Some(source.clone()))?;
    f.local_account("orphan_fixture", "user").await?;
    f.bind("orphan_fixture", 9223372036854775000).await?;
    let before = f.writes().await?;
    let sessions = f.store.count_online_sessions().await?;
    denied(
        f.login(adapter.clone(), f.request("orphan_fixture")?).await,
        401,
        "AUTH_INVALID_CREDENTIALS",
    )
    .await?;
    assert_eq!(source.calls.load(Ordering::SeqCst), 0);
    assert_eq!(f.writes().await?, before);
    assert_eq!(f.store.count_online_sessions().await?, sessions);

    for role in ["user", "teacher", "admin"] {
        let username = format!("native_{role}");
        let id = f.local_account(&username, role).await?;
        let before = f.writes().await?;
        let first = f
            .login(f.adapter(None)?, f.request(&username.to_ascii_uppercase())?)
            .await;
        let token = session_cookie(&first)?;
        assert_eq!(success(first, true).await?, id);
        let session = f
            .store
            .get_session(&token)
            .await?
            .ok_or("missing session")?;
        assert_eq!(session.roles, [role]);
        assert_eq!(
            success(f.login(adapter.clone(), f.request(&username)?).await, true).await?,
            id
        );
        assert!(f.store.get_session(&token).await?.is_none());
        assert_eq!(f.writes().await?, before);
        let successful_logins: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM login_log WHERE user_id=$1 AND username=$2 AND is_success",
        )
        .bind(id)
        .bind(&username)
        .fetch_one(&f.pool)
        .await?;
        assert_eq!(successful_logins, 2);
    }

    let sysadmin = f.local_account("native_sysadmin", "sysadmin").await?;
    let other = f.local_account("native_bound_elsewhere", "user").await?;
    f.bind("different_identity", other).await?;
    let before = f.writes().await?;
    let sessions = f.store.count_online_sessions().await?;
    denied(
        f.login(adapter.clone(), f.request("native_bound_elsewhere")?)
            .await,
        409,
        "USER_ALREADY_EXISTS",
    )
    .await?;
    for enabled in [true, false] {
        sqlx::query("UPDATE role SET is_enabled=$1 WHERE code='sysadmin'")
            .bind(enabled)
            .execute(&f.pool)
            .await?;
        denied(
            f.login(adapter.clone(), f.request("native_sysadmin")?)
                .await,
            409,
            "USER_ALREADY_EXISTS",
        )
        .await?;
    }
    assert_eq!(f.store.count_online_sessions().await?, sessions);
    assert_eq!(f.writes().await?, before);
    sqlx::query("UPDATE role SET is_enabled=TRUE WHERE code='sysadmin'")
        .execute(&f.pool)
        .await?;
    f.local_account("bound_sysadmin", "user").await?;
    f.bind("bound_sysadmin", sysadmin).await?;
    let before = f.writes().await?;
    let response = f.login(adapter, f.request("bound_sysadmin")?).await;
    let token = session_cookie(&response)?;
    assert_eq!(success(response, true).await?, sysadmin);
    let session = f
        .store
        .get_session(&token)
        .await?
        .ok_or("missing session")?;
    assert_eq!(session.roles, ["sysadmin"]);
    assert_eq!(f.writes().await?, before);
    assert_eq!(source.calls.load(Ordering::SeqCst), 0);
    Ok(())
}

async fn concurrent_creation(f: &Fixture) -> Result<i64> {
    let before = f.writes().await?;
    let gate = Arc::new(Barrier::new(2));
    let racing = f.adapter(Some(Arc::new(Source {
        gate: Some(gate.clone()),
        ..Default::default()
    })))?;
    let native = native_while_legacy_waits(f, &gate, "native_race", None);
    let (legacy, native) = tokio::join!(f.login(racing, f.request("native_race")?), native);
    assert_eq!(native?.status(), StatusCode::CREATED);
    let native_id: i64 =
        sqlx::query_scalar("SELECT id FROM user_account WHERE username='native_race'")
            .fetch_one(&f.pool)
            .await?;
    assert_eq!(success(legacy, true).await?, native_id);
    let after = f.writes().await?;
    assert_eq!(
        after,
        (
            before.0 + 1,
            before.1 + 1,
            before.2 + 1,
            before.3,
            before.4 + 1
        )
    );

    let source = Arc::new(Source {
        gate: Some(Arc::new(Barrier::new(2))),
        ..Default::default()
    });
    let adapter = f.adapter(Some(source.clone()))?;
    let (a, b) = tokio::join!(
        f.login(adapter.clone(), f.request("one_binding")?),
        f.login(adapter.clone(), f.request("one_binding")?)
    );
    let id = success(a, false).await?;
    assert_eq!(success(b, false).await?, id);
    assert_eq!(source.calls.load(Ordering::SeqCst), 2);
    assert_eq!(
        f.writes().await?,
        (
            after.0 + 1,
            after.1 + 1,
            after.2 + 1,
            after.3 + 1,
            after.4 + 1
        )
    );
    let assigned: (String, String, String, bool, bool) = sqlx::query_as(
        "SELECT b.bound_source, r.code, a.password_hash, a.must_change_initial_password,
                a.expire_at > now() FROM legacy_hustoj_user_binding b
        JOIN user_role u ON u.user_id=b.user_id JOIN role r ON r.id=u.role_id
        JOIN user_account a ON a.id=b.user_id WHERE b.user_id=$1",
    )
    .bind(id)
    .fetch_one(&f.pool)
    .await?;
    assert_eq!(
        assigned,
        (
            "mysql_on_demand".into(),
            "user".into(),
            "{md5}fixture_hash".into(),
            false,
            true
        )
    );
    assert_eq!(
        success(f.login(adapter, f.request("one_binding")?).await, false).await?,
        id
    );
    assert_eq!(source.calls.load(Ordering::SeqCst), 2);
    Ok(id)
}

async fn concurrent_account_conflicts(f: &Fixture) -> Result {
    let bound_target = f.local_account("late_explicit_target", "sysadmin").await?;
    for (identity, role) in [
        ("late_explicit_binding", None),
        ("late_native_sysadmin", Some("sysadmin")),
        ("late_native_binding", Some("user")),
    ] {
        let gate = Arc::new(Barrier::new(2));
        let source = Arc::new(Source {
            gate: Some(gate.clone()),
            ..Default::default()
        });
        let adapter = f.adapter(Some(source.clone()))?;
        let request = f.request(identity)?;
        let sessions = f.store.count_online_sessions().await?;
        let (response, expected_writes) = tokio::join!(f.login(adapter, request), async {
            gate.wait().await;
            let result = register_legacy_conflict(f, identity, role, bound_target).await;
            let writes = f.writes().await;
            gate.wait().await;
            result?;
            writes
        });
        if role.is_some() {
            denied(response, 409, "USER_ALREADY_EXISTS").await?;
            assert_eq!(f.store.count_online_sessions().await?, sessions);
        } else {
            assert_eq!(success(response, true).await?, bound_target);
        }
        assert_eq!(f.writes().await?, expected_writes?);
        assert_eq!(source.calls.load(Ordering::SeqCst), 1);
    }
    Ok(())
}

async fn register_legacy_conflict(
    f: &Fixture,
    identity: &str,
    role: Option<&str>,
    bound_target: i64,
) -> Result {
    match role {
        Some("user") => {
            let id = f.local_account(identity, "user").await?;
            f.bind("late_different_identity", id).await
        }
        Some(role) => {
            f.local_account(identity, role).await?;
            Ok(())
        }
        None => f.bind(identity, bound_target).await,
    }
}

async fn native_while_legacy_waits(
    f: &Fixture,
    gate: &Barrier,
    username: &str,
    student: Option<&str>,
) -> AppResult<Response> {
    gate.wait().await;
    let result = native_register(f, username, student).await;
    gate.wait().await;
    result
}

async fn unique_fallback(f: &Fixture) -> Result {
    sqlx::query("UPDATE user_account SET email=NULL WHERE username='one_binding'")
        .execute(&f.pool)
        .await?;
    let gate = Arc::new(Barrier::new(3));
    let source = Arc::new(Source {
        gate: Some(gate.clone()),
        ..Default::default()
    });
    let adapter = f.adapter(Some(source))?;
    let (a, b, native) = tokio::join!(
        f.login(adapter.clone(), f.request("duplicate_a")?),
        f.login(adapter, f.request("duplicate_b")?),
        native_while_legacy_waits(f, &gate, "reserved_student", Some("duplicate_a"))
    );
    assert_eq!(native?.status(), StatusCode::CREATED);
    let ids = vec![success(a, false).await?, success(b, false).await?];
    let checks: (i64, i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE email=$1), count(*) FILTER (WHERE profile->>'legacy_duplicate_email'=$1),
            count(*) FILTER (WHERE username='duplicate_a' AND student_no IS NULL) FROM user_account WHERE id=ANY($2)"
    ).bind(EMAIL).bind(ids).fetch_one(&f.pool).await?;
    assert_eq!(checks, (1, 1, 1));
    Ok(())
}

async fn account_and_source_denials(f: &Fixture, bound_id: i64) -> Result {
    let before = f.writes().await?;
    let sessions = f.store.count_online_sessions().await?;
    let unavailable = std::net::TcpListener::bind(("127.0.0.1", 0))?;
    let url = format!("mysql://fixture@{}/fixture", unavailable.local_addr()?);
    let mysql = Arc::new(MySqlLegacyUserSource::connect_lazy(&url)?);
    for (identity, code, status, adapter) in [
        (
            "source_offline",
            "SERVICE_UNAVAILABLE",
            503,
            f.adapter(Some(mysql))?,
        ),
        (
            "defunct_legacy",
            "AUTH_ACCOUNT_LOCKED",
            403,
            f.adapter(Some(Arc::new(Source::default())))?,
        ),
        (
            "expired_legacy",
            "AUTH_ACCOUNT_LOCKED",
            403,
            f.adapter(Some(Arc::new(Source::default())))?,
        ),
        (
            "absent_legacy",
            "AUTH_INVALID_CREDENTIALS",
            401,
            f.adapter(None)?,
        ),
    ] {
        denied(f.login(adapter, f.request(identity)?).await, status, code).await?;
        assert_eq!(f.writes().await?, before);
        let log: i64 = sqlx::query_scalar("SELECT count(*) FROM login_log WHERE username=$1 AND NOT is_success AND failure_reason IS NOT NULL")
            .bind(identity).fetch_one(&f.pool).await?;
        assert_eq!(log, 1);
    }

    let source = Arc::new(Source::default());
    let adapter = f.adapter(Some(source.clone()))?;
    for (sql, code) in [
        ("UPDATE user_account SET is_disabled=TRUE WHERE id=$1", "AUTH_ACCOUNT_LOCKED"),
        ("UPDATE user_account SET is_disabled=FALSE, expire_at=now()-interval '1 day' WHERE id=$1", "AUTH_ACCOUNT_LOCKED"),
        ("UPDATE user_account SET expire_at=NULL WHERE id=$1", "AUTH_IP_BLOCKED"),
    ] {
        sqlx::query(sql).bind(bound_id).execute(&f.pool).await?;
        if code == "AUTH_IP_BLOCKED" {
            sqlx::query("INSERT INTO user_ip_strategy (user_id,ipv4_mode,is_enabled,created_by) VALUES ($1,'DENY_ALL',TRUE,$1)")
                .bind(bound_id).execute(&f.pool).await?;
        }
        denied(f.login(adapter.clone(), f.request("one_binding")?).await, 403, code).await?;
    }
    assert_eq!(source.calls.load(Ordering::SeqCst), 0);
    assert_eq!(f.writes().await?, before);
    assert_eq!(f.store.count_online_sessions().await?, sessions);
    Ok(())
}

async fn unbound_account_denials(f: &Fixture) -> Result {
    let disabled = f.local_account("disabled_native", "user").await?;
    let expired = f.local_account("expired_native", "user").await?;
    let blocked = f.local_account("ip_blocked_native", "user").await?;
    sqlx::query("UPDATE user_account SET is_disabled=TRUE WHERE id=$1")
        .bind(disabled)
        .execute(&f.pool)
        .await?;
    sqlx::query("UPDATE user_account SET expire_at=now() WHERE id=$1")
        .bind(expired)
        .execute(&f.pool)
        .await?;
    sqlx::query("INSERT INTO user_ip_strategy (user_id,ipv4_mode,is_enabled,created_by) VALUES ($1,'DENY_ALL',TRUE,$1)")
        .bind(blocked).execute(&f.pool).await?;
    let before = f.writes().await?;
    let sessions = f.store.count_online_sessions().await?;
    for (id, identity, code) in [
        (disabled, "disabled_native", "AUTH_ACCOUNT_LOCKED"),
        (expired, "expired_native", "AUTH_ACCOUNT_LOCKED"),
        (blocked, "ip_blocked_native", "AUTH_IP_BLOCKED"),
    ] {
        denied(
            f.login(f.adapter(None)?, f.request(identity)?).await,
            403,
            code,
        )
        .await?;
        let failures: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM login_log WHERE user_id=$1 AND username=$2 AND NOT is_success",
        )
        .bind(id)
        .bind(identity)
        .fetch_one(&f.pool)
        .await?;
        assert_eq!(failures, 1);
    }
    assert_eq!(f.writes().await?, before);
    assert_eq!(f.store.count_online_sessions().await?, sessions);
    Ok(())
}

#[tokio::test]
#[ignore = "requires a dedicated empty PostgreSQL database initialized from DB_init.sql in RHENIUM_PART_B_PG_URL"]
async fn legacy_login_preserves_admission_and_binding_invariants() -> Result {
    let fixture = Fixture::new().await?;
    let mut admission_fixture = Fixture::new().await?;
    admission_fixture.guard = LoginGuard::in_memory(LoginGuardConfig {
        ip_rate_limit: 99,
        ..Default::default()
    })?;
    tokio::time::timeout(std::time::Duration::from_secs(45), async {
        admission(&admission_fixture).await?;
        existing_accounts(&fixture).await?;
        unbound_account_denials(&fixture).await?;
        let bound_id = concurrent_creation(&fixture).await?;
        concurrent_account_conflicts(&fixture).await?;
        unique_fallback(&fixture).await?;
        account_and_source_denials(&fixture, bound_id).await
    })
    .await?
}
