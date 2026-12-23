//! Part A1 acceptance with disposable PostgreSQL and Redis, without a broker.
use axum::{
    body::{to_bytes, Body},
    extract::FromRef,
    http::{Method, Request, StatusCode},
    middleware, Router,
};
use redis::AsyncCommands;
use rhenium_auth::{
    require_auth_middleware, AuthSession, PasswordPolicyConfig, SessionConfig, SessionStore,
};
use rhenium_core::UserId;
use rhenium_infra::{
    cache::{CacheClient, RedisKey},
    db::load_cache_epochs,
    storage::{StoragePaths, UploadCategory},
};
use serde_json::{json, Value};
use sqlx::{PgPool, Postgres, Transaction};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::Duration,
};
use tower::ServiceExt;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error + Send + Sync>>;
const PNG: &[u8] = b"\x89PNG\r\n\x1a\nfixture";
const ORDER: &str = "C 11:10,C++ 11:20,Python 3:30,Java 17:40,Rust:50,Go:60,C 11 With O2:70,C++ 11 With O2:80,C++ 17:90,C++ 17 With O2:100,C++ 20:110,C++ 20 With O2:120";

#[tokio::test]
#[ignore = "requires a disposable database migrated through 0011 via RHENIUM_A1_UPGRADE_PG_URL"]
async fn migration_0012_reorders_only_canonical_rows_and_reruns_without_writes() -> TestResult {
    let pool = PgPool::connect(&std::env::var("RHENIUM_A1_UPGRADE_PG_URL")?).await?;
    let migration = include_str!("../../../../db/migrations/0012_reorder_language_catalog.sql");
    let epoch = "SELECT version, xmin::text FROM cache_epoch WHERE scope='languages_global' AND entity_id=0";
    let before: (i64, String) = sqlx::query_as(epoch).fetch_one(&pool).await?;
    sqlx::query("INSERT INTO language(name, sort_order) VALUES ('A1 custom', 777)")
        .execute(&pool)
        .await?;
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(migration).execute(&mut *tx).await?;
    tx.commit().await?;

    let order: String = sqlx::query_scalar(
        "SELECT string_agg(name || ':' || sort_order, ',' ORDER BY sort_order,id)
        FROM language WHERE is_enabled AND name <> 'A1 custom'",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(order, ORDER);
    let custom: i32 = sqlx::query_scalar("SELECT sort_order FROM language WHERE name='A1 custom'")
        .fetch_one(&pool)
        .await?;
    assert_eq!(custom, 777);
    let after: (i64, String) = sqlx::query_as(epoch).fetch_one(&pool).await?;
    assert_eq!(after.0, before.0 + 1);
    let snapshot = "SELECT jsonb_agg(jsonb_build_array(id,sort_order,xmin::text,ctid::text) ORDER BY id) FROM language";
    let before_replay: Value = sqlx::query_scalar(snapshot).fetch_one(&pool).await?;
    sqlx::raw_sql(migration).execute(&pool).await?;
    let after_replay: Value = sqlx::query_scalar(snapshot).fetch_one(&pool).await?;
    let final_epoch: (i64, String) = sqlx::query_as(epoch).fetch_one(&pool).await?;
    assert_eq!((after_replay, final_epoch), (before_replay, after));
    println!("PASS 0012 canonical order, custom row, epoch advance and zero replay writes");
    Ok(())
}

#[derive(Clone, FromRef)]
struct State {
    pool: PgPool,
    cache: CacheClient,
    sessions: SessionStore,
    storage: StoragePaths,
    passwords: PasswordPolicyConfig,
    session_config: SessionConfig,
}

#[derive(Clone)]
struct Fixture {
    state: State,
    router: Router,
}

#[derive(Clone)]
struct Actor {
    id: UserId,
    token: String,
}

impl Fixture {
    async fn new(root: PathBuf) -> TestResult<Self> {
        let pool = PgPool::connect(&std::env::var("RHENIUM_A1_PROFILE_PG_URL")?).await?;
        let redis = redis::Client::open(std::env::var("RHENIUM_A1_REDIS_URL")?)?;
        let cache = CacheClient::new(redis::aio::ConnectionManager::new(redis).await?);
        let accounts: i64 = sqlx::query_scalar("SELECT count(*) FROM user_account")
            .fetch_one(&pool)
            .await?;
        let keys: i64 = redis::cmd("DBSIZE")
            .query_async(&mut cache.redis_conn())
            .await?;
        assert_eq!((accounts, keys), (0, 0), "fixtures must be empty");
        let sessions = SessionStore::new(cache.clone()).with_epoch_pool(pool.clone());
        let state = State {
            pool,
            cache,
            sessions,
            storage: StoragePaths::with_max_image_bytes(root, 1024)?,
            passwords: PasswordPolicyConfig::default(),
            session_config: SessionConfig::default(),
        };
        let router = Router::new()
            .nest("/api", rhenium_user::upload_authenticated_routes())
            .nest("/api/users", rhenium_user::user_authenticated_routes())
            .nest("/api/users", rhenium_user::user_public_routes())
            .nest("/api/admin", rhenium_user::rbac::routes())
            .route_layer(middleware::from_fn_with_state(
                state.sessions.clone(),
                require_auth_middleware,
            ))
            .with_state(state.clone());
        Ok(Self { state, router })
    }

    async fn actor(&self, name: &str, roles: &[&str]) -> TestResult<Actor> {
        let id = sqlx::query_scalar(
            "INSERT INTO user_account(username,password_hash,nickname,email,student_no,password_initialized)
             VALUES ($1,'private hash',$1,$1 || '@example.test',$1,TRUE) RETURNING id",
        ).bind(name).fetch_one(&self.state.pool).await?;
        sqlx::query(
            "INSERT INTO user_role (user_id,role_id) SELECT $1,id FROM role WHERE code=ANY($2)",
        )
        .bind(id)
        .bind(roles)
        .execute(&self.state.pool)
        .await?;
        let sessions = &self.state.sessions;
        let epoch = sessions.authoritative_user_epoch(id).await?;
        let session = AuthSession {
            user_id: id,
            username: name.to_owned(),
            roles: roles.iter().map(|role| (*role).into()).collect(),
            perms: Vec::new(),
            login_ip: None,
            login_at: None,
        };
        let token = sessions.issue_with_epoch(&session, epoch).await?.token;
        Ok(Actor { id, token })
    }

    async fn send(
        &self,
        token: &str,
        method: Method,
        path: &str,
        content: &str,
        body: Body,
    ) -> TestResult<(StatusCode, Value)> {
        let response = self
            .router
            .clone()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(path)
                    .header("authorization", format!("Bearer {token}"))
                    .header("content-type", content)
                    .body(body)?,
            )
            .await?;
        let status = response.status();
        let payload = serde_json::from_slice(&to_bytes(response.into_body(), 128 * 1024).await?)?;
        Ok((status, payload))
    }

    async fn put(
        &self,
        actor: &Actor,
        path: &str,
        value: Value,
    ) -> TestResult<(StatusCode, Value)> {
        self.send(
            &actor.token,
            Method::PUT,
            path,
            "application/json",
            Body::from(value.to_string()),
        )
        .await
    }

    async fn upload(&self, token: &str, path: &str) -> TestResult<(StatusCode, Value)> {
        let mut body = b"--a1\r\nContent-Disposition: form-data; name=\"file\"; filename=\"head.png\"\r\nContent-Type: image/png\r\n\r\n".to_vec();
        body.extend_from_slice(PNG);
        body.extend_from_slice(b"\r\n--a1--\r\n");
        self.send(
            token,
            Method::POST,
            path,
            "multipart/form-data; boundary=a1",
            Body::from(body),
        )
        .await
    }

    fn start_avatar(
        &self,
        actor: &Actor,
    ) -> tokio::task::JoinHandle<TestResult<(StatusCode, Value)>> {
        let fixture = self.clone();
        let token = actor.token.clone();
        tokio::spawn(async move { fixture.upload(&token, AVATAR).await })
    }

    async fn flags(&self, allow_profile_update: bool, allow_avatar_upload: bool) -> TestResult {
        sqlx::query("UPDATE system_config SET value=$1 WHERE key='site.features'")
            .bind(json!({ "allow_profile_update": allow_profile_update, "allow_avatar_upload": allow_avatar_upload,
                "allow_issue_feedback": false, "allow_submission": false }))
            .execute(&self.state.pool).await?;
        Ok(())
    }

    async fn avatar_row(&self, id: UserId) -> TestResult<(Option<String>, i64)> {
        Ok(sqlx::query_as(
            "SELECT a.avatar_url, COALESCE(e.version,0) FROM user_account a
            LEFT JOIN cache_epoch e ON e.entity_id=a.id AND e.scope='user_profile' WHERE a.id=$1",
        )
        .bind(id)
        .fetch_one(&self.state.pool)
        .await?)
    }

    async fn lock_account(&self, id: UserId) -> TestResult<Transaction<'static, Postgres>> {
        let mut tx = self.state.pool.begin().await?;
        sqlx::query("SELECT id FROM user_account WHERE id=$1 FOR UPDATE")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        Ok(tx)
    }

    async fn await_lock(&self, query_prefix: &str) -> TestResult {
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let waiting: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname=current_database()
                     AND pid <> pg_backend_pid() AND wait_event_type='Lock' AND starts_with(query,$1))",
                ).bind(query_prefix).fetch_one(&self.state.pool).await?;
                if waiting {
                    return Ok::<_, sqlx::Error>(());
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }).await.map_err(|_| format!("no PostgreSQL lock wait for {query_prefix}"))??;
        Ok(())
    }
}

const AVATAR: &str = "/api/users/me/avatar";
const ME: &str = "/api/users/me";
const AVATAR_LOCK: &str = "SELECT avatar_url FROM user_account";

fn expect(response: (StatusCode, Value), status: StatusCode, code: &str) -> Value {
    assert_eq!(response.0, status, "{}", response.1);
    if !status.is_success() {
        assert_eq!(response.1["code"], code);
    }
    response.1["data"].clone()
}

fn disabled(response: (StatusCode, Value), feature: &str) {
    assert_eq!(
        expect(response, StatusCode::FORBIDDEN, "FEATURE_DISABLED"),
        json!({"feature":feature})
    );
}

async fn files(dir: &Path) -> TestResult<BTreeMap<String, Vec<u8>>> {
    let mut result = BTreeMap::new();
    let mut entries = tokio::fs::read_dir(dir).await?;
    while let Some(entry) = entries.next_entry().await? {
        result.insert(
            entry
                .file_name()
                .into_string()
                .map_err(|_| "invalid file name")?,
            tokio::fs::read(entry.path()).await?,
        );
    }
    Ok(result)
}

async fn profile_roles(f: &Fixture) -> TestResult {
    let cases: &[(&str, &[&str], bool)] = &[
        ("sysadmin", &["sysadmin"], true),
        ("admin", &["admin"], true),
        ("editor", &["problem_editor"], true),
        ("teacher", &["teacher"], true),
        ("mixed", &["teacher", "user"], true),
        ("collaborator", &["collaborator"], false),
        ("user", &["user"], false),
    ];
    for (name, roles, exempt) in cases {
        let actor = f.actor(&format!("matrix_{name}"), roles).await?;
        f.flags(false, false).await?;
        let before = f.avatar_row(actor.id).await?;
        let request = f
            .put(&actor, ME, json!({"profile":{"signature":"closed"}}))
            .await?;
        let avatar = f.upload(&actor.token, AVATAR).await?;
        if *exempt {
            expect(request, StatusCode::OK, "");
            expect(avatar, StatusCode::OK, "");
        } else {
            disabled(request, "profile_update");
            disabled(avatar, "avatar_upload");
            assert_eq!(f.avatar_row(actor.id).await?, before);
        }
        if ["sysadmin", "teacher"].contains(name) {
            let attachment = f.upload(&actor.token, "/api/uploads/issue").await?;
            disabled(attachment, "issue_feedback");
        }
        for open in [false, true] {
            f.flags(open, true).await?;
            if *name == "teacher" {
                let rename = f.put(&actor, ME, json!({"nickname":"denied"})).await?;
                expect(rename, StatusCode::FORBIDDEN, "PERM_FORBIDDEN");
            }
        }
        let request = f
            .put(&actor, ME, json!({"profile":{"signature":"open"}}))
            .await?;
        expect(request, StatusCode::OK, "");
        if ["mixed", "user"].contains(name) {
            let rename = f.put(&actor, ME, json!({"nickname":"allowed"})).await?;
            expect(rename, StatusCode::OK, "");
        }
    }
    assert!(!f.state.storage.upload_dir(UploadCategory::Issue).exists());
    println!("PASS role matrix, reopen, nickname permission and issue closure");
    Ok(())
}

async fn demotion_and_public_cache(f: &Fixture, dir: &Path) -> TestResult {
    let actor = f.actor("demoted_teacher", &["teacher"]).await?;
    let sysadmin = f.actor("role_assigner", &["sysadmin"]).await?;
    f.flags(true, false).await?;
    expect(f.upload(&actor.token, AVATAR).await?, StatusCode::OK, "");
    let old_row = f.avatar_row(actor.id).await?;
    let original_files = files(dir).await?;
    let epochs = load_cache_epochs(&f.state.pool, &[("user_create", 0)]).await?;
    let create = epochs[0];
    let profile = old_row.1;
    let tag = |epoch| format!("user_profile_v2_{}_e{create}_{epoch}", actor.id);
    let key = |epoch| RedisKey::CacheV2Data(&tag(epoch)).as_key();
    let mut redis = f.state.cache.redis_conn();
    let legacy_key =
        RedisKey::CacheV2Data(&format!("user_profile_{}_e{create}_{profile}", actor.id)).as_key();
    let legacy = json!({"schema_ver":1,"epoch_tuple":format!("e{create}_{profile}"),"published_at_ms":0,
        "entry":{"kind":"found","value":{"id":actor.id,"username":"stale","nickname":"stale","avatar_url":null,
            "profile":{},"roles":[],"stats":{"solved_count":0,"submission_count":0,"ac_count":0,"last_solved_at":null,"rank":null},
            "created_at":"2026-01-01T00:00:00Z","student_no":"private"}}});
    redis
        .set_ex::<_, _, ()>(&legacy_key, legacy.to_string(), 60)
        .await?;
    let profile_path = format!("/api/users/{}", actor.id);
    let read_profile = || {
        f.send(
            &sysadmin.token,
            Method::GET,
            &profile_path,
            "application/json",
            Body::empty(),
        )
    };
    let current = expect(read_profile().await?, StatusCode::OK, "");
    assert_eq!(current["roles"][0]["code"], "teacher");
    let cached: String = redis.get(key(profile)).await?;
    let cached: Value = serde_json::from_str(&cached)?;
    assert_eq!(cached["entry"]["value"], current);

    let role: i64 = sqlx::query_scalar("SELECT id FROM role WHERE code='user'")
        .fetch_one(&f.state.pool)
        .await?;
    let lock = f.lock_account(actor.id).await?;
    let update = {
        let f = f.clone();
        let path = format!("/api/admin/users/{}/roles", actor.id);
        let admin = sysadmin.clone();
        tokio::spawn(async move { f.put(&admin, &path, json!({"role_ids":[role]})).await })
    };
    f.await_lock("SELECT EXISTS(SELECT 1 FROM user_account WHERE id=$1 FOR UPDATE)")
        .await?;
    let upload = f.start_avatar(&actor);
    f.await_lock(AVATAR_LOCK).await?;
    assert_eq!(files(dir).await?.len(), original_files.len() + 1);
    lock.commit().await?;
    expect(update.await??, StatusCode::OK, "");
    let revoked = upload.await??;
    expect(revoked, StatusCode::UNAUTHORIZED, "AUTH_TOKEN_EXPIRED");
    assert_eq!(files(dir).await?, original_files);
    assert_eq!(f.avatar_row(actor.id).await?, (old_row.0, old_row.1 + 1));
    let session_epoch =
        load_cache_epochs(&f.state.pool, &[("user_session", actor.id.get())]).await?;
    assert_eq!(session_epoch, [1]);
    assert!(!redis.exists::<_, bool>(key(profile)).await?);
    let legacy_after: String = redis.get(legacy_key).await?;
    assert_eq!(legacy_after, legacy.to_string());
    let fresh = expect(read_profile().await?, StatusCode::OK, "");
    let cached: String = redis.get(key(profile + 1)).await?;
    let cached: Value = serde_json::from_str(&cached)?;
    assert_eq!(cached["entry"]["value"], fresh);
    assert_eq!(fresh["roles"][0]["code"], "user");
    for view in [current, fresh] {
        assert_eq!(view["email"], "demoted_teacher@example.test");
        for field in [
            "student_no",
            "is_disabled",
            "expire_at",
            "password_hash",
            "password_initialized",
        ] {
            assert!(view.get(field).is_none(), "{field}");
        }
    }
    println!("PASS avatar Path A and public profile v2 cache eviction and privacy");
    Ok(())
}

async fn concurrent_policy(f: &Fixture, dir: &Path) -> TestResult {
    let actor = f.actor("avatar_user", &["user"]).await?;
    f.flags(true, true).await?;
    expect(f.upload(&actor.token, AVATAR).await?, StatusCode::OK, "");
    let old_row = f.avatar_row(actor.id).await?;
    let original_files = files(dir).await?;
    let lock = f.lock_account(actor.id).await?;
    let upload = f.start_avatar(&actor);
    f.await_lock(AVATAR_LOCK).await?;
    assert_eq!(files(dir).await?.len(), original_files.len() + 1);
    f.flags(true, false).await?;
    lock.commit().await?;
    disabled(upload.await??, "avatar_upload");
    assert_eq!(f.avatar_row(actor.id).await?, old_row);
    assert_eq!(files(dir).await?, original_files);

    f.flags(true, true).await?;
    // Pause the UPDATE, which is issued only after the policy read from Step B.
    sqlx::raw_sql(
        "CREATE FUNCTION a1_pause_avatar_update() RETURNS trigger AS $$
        BEGIN PERFORM pg_advisory_xact_lock(5712); RETURN NEW; END; $$ LANGUAGE plpgsql;
        CREATE TRIGGER a1_pause_avatar BEFORE UPDATE OF avatar_url ON user_account
        FOR EACH ROW EXECUTE FUNCTION a1_pause_avatar_update();",
    )
    .execute(&f.state.pool)
    .await?;
    let mut tx = f.state.pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(5712)")
        .execute(&mut *tx)
        .await?;
    let upload = f.start_avatar(&actor);
    f.await_lock("UPDATE user_account SET avatar_url").await?;
    f.flags(true, false).await?;
    tx.commit().await?;
    let admitted = expect(upload.await??, StatusCode::OK, "");
    let (url, epoch) = f.avatar_row(actor.id).await?;
    assert_eq!(url.as_deref(), admitted["url"].as_str());
    assert_ne!(url, old_row.0);
    assert_eq!(epoch, old_row.1 + 1);
    sqlx::raw_sql(
        "DROP TRIGGER a1_pause_avatar ON user_account; DROP FUNCTION a1_pause_avatar_update()",
    )
    .execute(&f.state.pool)
    .await?;
    let admitted_files = files(dir).await?;
    assert_eq!(admitted_files.len(), original_files.len());
    let directory_modified = dir.metadata()?.modified()?;
    disabled(f.upload(&actor.token, AVATAR).await?, "avatar_upload");
    assert_eq!(f.avatar_row(actor.id).await?, (url, epoch));
    assert_eq!(files(dir).await?, admitted_files);
    assert_eq!(dir.metadata()?.modified()?, directory_modified);
    println!("PASS avatar Paths B and C, temporary file rollback and closure after Step B");
    Ok(())
}

#[tokio::test]
#[ignore = "requires fresh migrated seed and Redis via RHENIUM_A1_PROFILE_PG_URL and RHENIUM_A1_REDIS_URL"]
async fn profile_cache_and_role_based_admission() -> TestResult {
    let root = std::env::var("RHENIUM_A1_UPLOAD_ROOT")?.into();
    let fixture = Fixture::new(root).await?;
    let dir = fixture.state.storage.upload_dir(UploadCategory::Avatar);
    tokio::time::timeout(Duration::from_secs(30), async {
        profile_roles(&fixture).await?;
        demotion_and_public_cache(&fixture, &dir).await?;
        concurrent_policy(&fixture, &dir).await
    })
    .await?
}
