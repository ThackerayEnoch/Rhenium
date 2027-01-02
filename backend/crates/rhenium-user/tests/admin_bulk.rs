use axum::{
    body::{to_bytes, Body},
    extract::{FromRef, State as AxumState},
    http::{HeaderMap, Request, StatusCode},
    response::{IntoResponse, Response},
    Extension, Json, Router, ServiceExt,
};
use rhenium_auth::{
    perm, verify_password, AuthSession, LoginGuard, LoginGuardConfig, PasswordPolicyConfig,
    SessionStore, VerifyOutcome,
};
use rhenium_core::{InternalErrorDiagnostic, RequestContext, UserId};
use rhenium_infra::cache::CacheClient;
use rhenium_user::admin::{self, dto::BatchImportUsersRequest, import::FixedInitialPassword};
use serde_json::{json, Value};
use sqlx::PgPool;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[test]
fn bulk_modes_decode_without_changing_legacy_payloads() {
    let legacy = serde_json::from_value::<BatchImportUsersRequest>(serde_json::json!({
        "items": [{"username": "fixture_one"}]
    }));
    assert!(legacy.is_ok());
    for mode in ["OWNER_DEFAULT", "CUSTOM_UNIFORM", "RANDOM_ALPHANUMERIC_10"] {
        let request = serde_json::from_value::<BatchImportUsersRequest>(serde_json::json!({
            "items": [{"username": "fixture_one"}], "initial_password_mode": mode
        }));
        assert!(request.is_ok(), "mode discriminator rejected: {mode}");
    }
}

#[derive(Clone)]
struct State {
    pool: PgPool,
    policy: PasswordPolicyConfig,
    sessions: SessionStore,
}

impl FromRef<State> for PgPool {
    fn from_ref(state: &State) -> Self {
        state.pool.clone()
    }
}
impl FromRef<State> for PasswordPolicyConfig {
    fn from_ref(state: &State) -> Self {
        state.policy
    }
}
impl FromRef<State> for SessionStore {
    fn from_ref(state: &State) -> Self {
        state.sessions.clone()
    }
}

impl FromRef<State> for CacheClient {
    #[allow(clippy::panic)]
    fn from_ref(_: &State) -> Self {
        panic!("bulk creation must not extract cache")
    }
}

async fn fixture(pool: PgPool, fixed: FixedInitialPassword) -> TestResult<(Router, AuthSession)> {
    sqlx::raw_sql(include_str!(
        "../../../../db/seed/001_init_rbac_languages.sql"
    ))
    .execute(&pool)
    .await?;
    let id: UserId = sqlx::query_scalar(
        "INSERT INTO user_account(username,nickname,password_hash)
        VALUES ('fixture_actor','fixture actor','unused fixture placeholder') RETURNING id",
    )
    .fetch_one(&pool)
    .await?;
    sqlx::query(
        "INSERT INTO user_role(user_id,role_id) SELECT $1,id FROM role WHERE code='teacher'",
    )
    .bind(id)
    .execute(&pool)
    .await?;
    let router = Router::new()
        .nest("/api/admin", admin::routes())
        .layer(Extension(fixed))
        .with_state(State {
            pool,
            policy: PasswordPolicyConfig::default(),
            sessions: SessionStore::in_memory(),
        });
    Ok((
        router,
        AuthSession {
            user_id: id,
            username: "fixture_actor".into(),
            roles: Vec::new(),
            perms: vec![perm::USER_CREATE.into()],
            login_ip: None,
            login_at: None,
        },
    ))
}

async fn submit(
    router: Router,
    actor: &AuthSession,
    data: Value,
) -> TestResult<(StatusCode, Value)> {
    let response = submit_response(router, actor, data).await?;
    let status = response.status();
    let body = serde_json::from_slice(&to_bytes(response.into_body(), 1024 * 1024).await?)?;
    Ok((status, body))
}

async fn submit_response(router: Router, actor: &AuthSession, data: Value) -> TestResult<Response> {
    let request = Request::post("/api/admin/users/import")
        .header("content-type", "application/json")
        .extension(actor.clone())
        .extension(RequestContext {
            trace_id: "fixture-bulk".into(),
            client_ip: None,
        })
        .body(Body::from(data.to_string()))?;
    let response = call(router, request).await?;
    let status = response.status();
    if status == StatusCode::CREATED {
        assert!(response
            .headers()
            .get("cache-control")
            .is_some_and(|header| header == "no-store"));
    }
    Ok(response)
}

async fn call<S>(mut router: S, request: Request<Body>) -> Result<Response, S::Error>
where
    S: ServiceExt<Request<Body>, Response = Response>,
{
    std::future::poll_fn(|context| router.poll_ready(context)).await?;
    router.call(request).await
}

fn random_fixture() -> String {
    ["AbCdEfGh", "23"].concat()
}

async fn check(router: Router, actor: &AuthSession, items: Value) -> TestResult<Value> {
    let response = call(
        router,
        Request::post("/api/admin/users/import/check")
            .header("content-type", "application/json")
            .extension(actor.clone())
            .body(Body::from(json!({"items": items}).to_string()))?,
    )
    .await?;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["cache-control"], "no-store");
    let body: Value = serde_json::from_slice(&to_bytes(response.into_body(), 8192).await?)?;
    Ok(body["data"].clone())
}

async fn effects(pool: &PgPool) -> TestResult<(i64, i64, i64, i64, i64)> {
    Ok(sqlx::query_as(
        "SELECT (SELECT count(*) FROM user_account),
                (SELECT count(*) FROM user_statistics),
                (SELECT count(*) FROM user_role),
                (SELECT count(*) FROM operation_log),
                (SELECT version FROM cache_epoch WHERE scope='user_create' AND entity_id=0)",
    )
    .fetch_one(pool)
    .await?)
}

#[sqlx::test(migrations = "../../../db/migrations")]
#[ignore = "requires disposable PostgreSQL via DATABASE_URL"]
async fn conflict_check_returns_sorted_candidate_subsets_without_writes(
    pool: PgPool,
) -> TestResult {
    let (router, actor) = fixture(pool.clone(), FixedInitialPassword::default()).await?;
    sqlx::query(
        "INSERT INTO user_account (username, nickname, password_hash, email, student_no)
         VALUES ('stored_z', 'Hidden', 'unused', 'z@example.org', 'Z-10'),
                ('stored_a', 'Hidden', 'unused', 'a@example.org', 'A-10'),
                ('unrelated', 'Hidden', 'unused', 'hidden@example.org', 'C-10'),
                ('case_exact', 'Hidden', 'unused', 'case@example.org', 'CASE-10')",
    )
    .execute(&pool)
    .await?;
    let before = effects(&pool).await?;
    let mut items = vec![
        json!({"username":" STORED_Z ", "email":" Z@EXAMPLE.ORG ", "student_no":" Z-10 "}),
        json!({"username":"stored_a", "email":" A@EXAMPLE.ORG ", "student_no":" A-10 "}),
        json!({"username":" STORED_A ", "email":"z@example.org", "student_no":"Z-10"}),
        json!({"username":"new_user", "email":"", "student_no":"case-10"}),
        json!({"username":"new_user", "email":" \t ", "student_no":" \t "}),
        json!({"username":"new_user", "email":null, "student_no":null}),
    ];
    items.extend((items.len()..2000).map(|index| json!({"username":format!("candidate_{index}")})));
    assert_eq!(
        check(router.clone(), &actor, json!(items)).await?,
        json!({
            "existing_usernames": ["stored_a", "stored_z"],
            "existing_emails": ["a@example.org", "z@example.org"],
            "existing_student_nos": ["A-10", "Z-10"],
        })
    );
    assert_eq!(
        check(
            router,
            &actor,
            json!([{"username":"new_user", "student_no":"case-10"}])
        )
        .await?,
        json!({"existing_usernames": [], "existing_emails": [], "existing_student_nos": []})
    );
    assert_eq!(effects(&pool).await?, before);
    Ok(())
}

#[sqlx::test(migrations = "../../../db/migrations")]
#[ignore = "requires disposable PostgreSQL via DATABASE_URL"]
async fn parallel_import_hashes_have_distinct_salts_and_authenticate_each_row(
    pool: PgPool,
) -> TestResult {
    let fixed =
        FixedInitialPassword::configured(Some(random_fixture()), PasswordPolicyConfig::default());
    let (router, actor) = fixture(pool.clone(), fixed).await?;
    let mut logins = Vec::new();
    for mode in ["OWNER_DEFAULT", "CUSTOM_UNIFORM", "MANUAL_PER_ROW"] {
        let rows: Vec<_> = (0..4)
            .map(|index| {
                let username = format!("{}_{}", mode.to_ascii_lowercase(), index);
                let password = if mode == "MANUAL_PER_ROW" {
                    ["weak", "123456", " 密码 123 ", "123456"][index].to_owned()
                } else {
                    random_fixture()
                };
                logins.push((username.clone(), password.clone(), mode == "OWNER_DEFAULT"));
                if mode == "MANUAL_PER_ROW" {
                    json!({"username": username, "password": password})
                } else {
                    json!({"username": username})
                }
            })
            .collect();
        let mut data = json!({"initial_password_mode": mode, "items":rows});
        if mode == "CUSTOM_UNIFORM" {
            data["initial_password"] = json!(random_fixture());
        }
        let (status, result) = submit(router.clone(), &actor, data).await?;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(result["data"]["created_count"], 4);
        for (row, item) in rows.iter().zip(
            result["data"]["items"]
                .as_array()
                .ok_or("missing result rows")?,
        ) {
            assert_eq!(item["user"]["username"], row["username"]);
            assert!(item["generated_password"].is_null());
        }
    }
    let hashes: HashMap<String, String> = sqlx::query_as::<_, (String, String)>(
        "SELECT username, password_hash FROM user_account WHERE id <> $1",
    )
    .bind(actor.user_id)
    .fetch_all(&pool)
    .await?
    .into_iter()
    .collect();
    let mut salts = HashSet::new();
    assert_eq!(hashes.len(), logins.len());
    for hash in hashes.values() {
        assert!(hash.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"));
        assert!(salts.insert(hash.split('$').nth(4).ok_or("missing salt")?));
    }

    let sessions = SessionStore::in_memory().with_epoch_pool(pool.clone());
    let guard = LoginGuard::in_memory(LoginGuardConfig {
        ip_rate_limit: 100,
        ..Default::default()
    })?;
    for (username, password, restricted) in logins {
        let hash = hashes.get(&username).ok_or("missing password hash")?;
        assert!(matches!(
            verify_password(password.clone(), hash.clone()).await?,
            VerifyOutcome::Verified
        ));
        let response = rhenium_user::auth::login(
            AxumState(pool.clone()),
            AxumState(sessions.clone()),
            AxumState(guard.clone()),
            RequestContext {
                trace_id: "fixture-login".into(),
                client_ip: Some([192, 0, 2, 10].into()),
            },
            None,
            HeaderMap::new(),
            Json(rhenium_user::auth::dto::LoginRequest {
                username: username.clone(),
                password,
            }),
        )
        .await
        .into_response();
        assert_eq!(response.status(), StatusCode::OK, "{username}");
        let body: Value = serde_json::from_slice(&to_bytes(response.into_body(), 8192).await?)?;
        assert_eq!(body["data"]["username"], username);
        assert_eq!(
            body["data"]["first_password_required"]
                .as_bool()
                .unwrap_or(false),
            restricted
        );
    }
    Ok(())
}

#[sqlx::test(migrations = "../../../db/migrations")]
#[ignore = "requires disposable PostgreSQL via DATABASE_URL"]
async fn invalid_manual_password_rejects_all_rows_without_side_effects(pool: PgPool) -> TestResult {
    let (router, actor) = fixture(pool.clone(), FixedInitialPassword::default()).await?;
    let before = effects(&pool).await?;
    let oversized = "密".repeat(129);
    for (password, batch_password) in [
        (None, None),
        (Some("   "), None),
        (Some("invalid\nvalue"), None),
        (Some(oversized.as_str()), None),
        (Some("reset"), None),
        (Some(" reset "), None),
        (Some("weak"), Some("fixtureBatch23")),
    ] {
        let mut data = json!({
            "initial_password_mode": "MANUAL_PER_ROW",
            "items": [
                {"username": "manual_valid", "password": "密码123"},
                {"username": "manual_invalid", "password": password},
            ],
        });
        if let Some(batch_password) = batch_password {
            data["initial_password"] = json!(batch_password);
        }
        let (status, body) = submit(router.clone(), &actor, data).await?;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["code"], "VALIDATION_FAILED");
        let body = body.to_string();
        for secret in [
            "密码123",
            "weak",
            "fixtureBatch23",
            "invalid\nvalue",
            &oversized,
        ] {
            let encoded = json!(secret).to_string();
            assert!(!body.contains(&encoded[1..encoded.len() - 1]));
        }
        assert!(!body.contains("\"password_hash\""));
        assert_eq!(effects(&pool).await?, before);
    }
    Ok(())
}

#[sqlx::test(migrations = "../../../db/migrations")]
#[ignore = "requires disposable PostgreSQL via DATABASE_URL"]
async fn concurrent_unique_conflicts_roll_back_the_entire_import(pool: PgPool) -> TestResult {
    let (router, actor) = fixture(pool.clone(), FixedInitialPassword::default()).await?;
    for (field, identifier) in [
        ("username", "race_username"),
        ("email", "race@example.org"),
        ("student_no", "RACE-1"),
    ] {
        let username = if field == "username" {
            identifier.to_owned()
        } else {
            format!("race_{field}")
        };
        let email = (field == "email").then_some(identifier);
        let student_no = (field == "student_no").then_some(identifier);
        let mut row = json!({"username":username, "email":email, "student_no":student_no});
        assert_eq!(
            check(router.clone(), &actor, json!([row])).await?,
            json!({"existing_usernames": [], "existing_emails": [], "existing_student_nos": []})
        );
        let before = effects(&pool).await?;
        let mut competitor = pool.begin().await?;
        let blocker: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
            .fetch_one(&mut *competitor)
            .await?;
        let existing_username = if field == "username" {
            username
        } else {
            format!("winner_{field}")
        };
        sqlx::query(
            "INSERT INTO user_account (username, nickname, password_hash, email, student_no)
             VALUES ($1, 'concurrent winner', 'winner hash', $2, $3)",
        )
        .bind(&existing_username)
        .bind(email)
        .bind(student_no)
        .execute(&mut *competitor)
        .await?;
        row["password"] = json!(random_fixture());
        let request =
            json!({"items":[{"username":"fixture_sibling", "password":random_fixture()}, row]});
        let router = router.clone();
        let actor = actor.clone();
        let import = tokio::spawn(async move {
            submit(router, &actor, request)
                .await
                .map_err(|error| error.to_string())
        });

        // The competitor is invisible to preflight. Wait until the import
        // reaches the unique index and blocks on the competing transaction.
        tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                let blocked: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM pg_stat_activity
                     WHERE $1 = ANY(pg_blocking_pids(pid))
                       AND query LIKE 'WITH input AS%INSERT INTO user_account%')",
                )
                .bind(blocker)
                .fetch_one(&pool)
                .await?;
                if blocked {
                    return Ok::<_, sqlx::Error>(());
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await??;
        competitor.commit().await?;

        let (status, body) = import.await??;
        assert_eq!(status, StatusCode::CONFLICT, "{field}");
        assert_eq!(body["code"], "USER_ALREADY_EXISTS", "{field}");
        assert_eq!(
            effects(&pool).await?,
            (before.0 + 1, before.1, before.2, before.3, before.4)
        );
        let stored: String =
            sqlx::query_scalar("SELECT password_hash FROM user_account WHERE username=$1")
                .bind(existing_username)
                .fetch_one(&pool)
                .await?;
        assert_eq!(stored, "winner hash");
    }
    Ok(())
}

#[sqlx::test(migrations = "../../../db/migrations")]
#[ignore = "requires disposable PostgreSQL via DATABASE_URL"]
async fn creation_modes_and_committed_records(pool: PgPool) -> TestResult {
    let policy = PasswordPolicyConfig::default();
    let fixed = FixedInitialPassword::configured(Some(random_fixture()), policy);
    let (router, actor) = fixture(pool.clone(), fixed).await?;
    let initial_epoch: i64 = sqlx::query_scalar(
        "SELECT version FROM cache_epoch WHERE scope='user_create' AND entity_id=0",
    )
    .fetch_one(&pool)
    .await?;
    let (status, result) = submit(
        router.clone(),
        &actor,
        json!({
            "initial_password_mode": "OWNER_DEFAULT", "items": [{"username": " FIXTURE_FIXED "}]
        }),
    )
    .await?;
    assert_eq!(status, StatusCode::CREATED);
    assert!(result["data"]["items"][0]["generated_password"].is_null());
    assert_eq!(
        result["data"]["items"][0]["user"]["username"],
        "fixture_fixed"
    );
    let (status, result) = submit(router.clone(), &actor, json!({
        "initial_password_mode": "RANDOM_ALPHANUMERIC_10", "need_change_password": true,
        "items": [{"username": "fixture_random", "password": random_fixture(), "need_change_password": false}]
    })).await?;
    assert_eq!(status, StatusCode::CREATED);
    assert!(result["data"]["items"][0]["generated_password"].is_null());
    let (status, result) = submit(
        router.clone(),
        &actor,
        json!({
            "initial_password_mode": "CUSTOM_UNIFORM", "initial_password": random_fixture(),
            "items": [{"username": "fixture_custom"}]
        }),
    )
    .await?;
    assert_eq!(status, StatusCode::CREATED);
    assert!(result["data"]["items"][0]["generated_password"].is_null());
    let (status, result) = submit(
        router.clone(),
        &actor,
        json!({"items": [{"username": "fixture_legacy"}]}),
    )
    .await?;
    assert_eq!(status, StatusCode::CREATED);
    assert!(result["data"]["items"][0]["generated_password"].is_string());
    let states: Vec<(String, bool, bool)> = sqlx::query_as(
        "SELECT username,password_initialized,must_change_initial_password FROM user_account
         WHERE id <> $1 ORDER BY username",
    )
    .bind(actor.user_id)
    .fetch_all(&pool)
    .await?;
    assert_eq!(
        states,
        vec![
            ("fixture_custom".into(), false, false),
            ("fixture_fixed".into(), false, true),
            ("fixture_legacy".into(), false, false),
            ("fixture_random".into(), true, false),
        ]
    );
    let (stats, roles, logs, epoch): (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM user_statistics),
                (SELECT count(*) FROM user_role WHERE user_id <> $1),
                (SELECT count(*) FROM operation_log WHERE op_type='IMPORT'),
                (SELECT version FROM cache_epoch WHERE scope='user_create' AND entity_id=0)",
    )
    .bind(actor.user_id)
    .fetch_one(&pool)
    .await?;
    assert_eq!((stats, roles, logs, epoch), (4, 4, 4, initial_epoch + 4));
    let retry =
        json!({"items": [{"username": "fixture_fixed"}, {"username": "fixture_retry_extra"}]});
    assert_eq!(submit(router, &actor, retry).await?.0, StatusCode::CONFLICT);
    let retry_extra: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM user_account WHERE username='fixture_retry_extra')",
    )
    .fetch_one(&pool)
    .await?;
    assert!(!retry_extra);
    Ok(())
}

#[sqlx::test(migrations = "../../../db/migrations")]
#[ignore = "requires disposable PostgreSQL via DATABASE_URL"]
async fn validation_concurrency_and_permission_loss_are_atomic(pool: PgPool) -> TestResult {
    let fixed = FixedInitialPassword::configured(
        Some("short1".to_owned()),
        PasswordPolicyConfig::default(),
    );
    let (router, actor) = fixture(pool.clone(), fixed).await?;
    for (data, code) in [
        (json!({"items":[]}), "VALIDATION_FAILED"),
        (
            json!({"items":vec![json!({"username":"fixture_one"}); 501]}),
            "VALIDATION_FAILED",
        ),
        (
            json!({"initial_password_mode":"OWNER_DEFAULT","items":[{"username":"fixture_one"}]}),
            "INITIAL_PASSWORD_MODE_UNAVAILABLE",
        ),
        (
            json!({"initial_password_mode":"OWNER_DEFAULT","need_change_password":false,"items":[{"username":"fixture_one"}]}),
            "VALIDATION_FAILED",
        ),
        (
            json!({"initial_password_mode":"RANDOM_ALPHANUMERIC_10","items":[{"username":"fixture_one","password":random_fixture().replacen('A', "0", 1)}]}),
            "VALIDATION_FAILED",
        ),
    ] {
        let (status, body) = submit(router.clone(), &actor, data).await?;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["code"], code);
    }
    let before = effects(&pool).await?;
    for data in [
        json!({"initial_password_mode":"CUSTOM_UNIFORM","initial_password":"weak","items":[{"username":"fixture_one"}]}),
        json!({"initial_password_mode":"RANDOM_ALPHANUMERIC_10","items":[{"username":"fixture_one","password":"AbCdEfGhJK"}]}),
        json!({"items":[{"username":"fixture_one","password":"weak"}]}),
    ] {
        let (status, body) = submit(router.clone(), &actor, data).await?;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["code"], "VALIDATION_FAILED");
        assert!(!body.to_string().contains("weak"));
        assert!(!body.to_string().contains("AbCdEfGhJK"));
    }
    assert_eq!(effects(&pool).await?, before);
    let five_hundred: Vec<_> = (0..500).map(|index| json!({
        "username": format!("fixture_{index:03}"),"email":"duplicate@example.invalid","password":random_fixture(),
    })).collect();
    assert_eq!(
        submit(router.clone(), &actor, json!({"items":five_hundred}))
            .await?
            .0,
        StatusCode::CONFLICT
    );
    let request = json!({"items":[{"username":"fixture_parallel","password":random_fixture()}]});
    let (one, two) = tokio::join!(
        submit(router.clone(), &actor, request.clone()),
        submit(router.clone(), &actor, request)
    );
    let mut statuses = [one?.0, two?.0];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::CREATED, StatusCode::CONFLICT]);
    sqlx::query("UPDATE role SET is_enabled=false WHERE code='user'")
        .execute(&pool)
        .await?;
    let new = json!({"items":[{"username":"fixture_atomic","password":random_fixture()}]});
    assert_eq!(
        submit(router.clone(), &actor, new.clone()).await?.0,
        StatusCode::INTERNAL_SERVER_ERROR
    );
    sqlx::query("DELETE FROM user_role WHERE user_id=$1")
        .bind(actor.user_id)
        .execute(&pool)
        .await?;
    assert_eq!(submit(router, &actor, new).await?.0, StatusCode::FORBIDDEN);
    let total: i64 = sqlx::query_scalar("SELECT count(*) FROM user_account WHERE id <> $1")
        .bind(actor.user_id)
        .fetch_one(&pool)
        .await?;
    assert_eq!(total, 1);
    Ok(())
}

#[sqlx::test(migrations = "../../../db/migrations")]
#[ignore = "requires disposable PostgreSQL via DATABASE_URL"]
async fn five_hundred_rows_commit_as_one_batch(pool: PgPool) -> TestResult {
    let (router, actor) = fixture(pool.clone(), FixedInitialPassword::default()).await?;
    let items: Vec<_> = (0..500)
        .map(|index| json!({"username": format!("fixture_{index:03}")}))
        .collect();
    let (status, body) = submit(
        router,
        &actor,
        json!({"initial_password_mode":"CUSTOM_UNIFORM","initial_password":random_fixture(),"items":items}),
    ).await?;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(body["data"]["created_count"], 500);
    let rows = body["data"]["items"]
        .as_array()
        .ok_or("missing batch rows")?;
    assert_eq!(rows.len(), 500);
    assert_eq!(rows[0]["user"]["username"], "fixture_000");
    assert_eq!(rows[499]["user"]["username"], "fixture_499");
    assert!(rows.iter().all(|row| row["generated_password"].is_null()));
    let (users, hashes, logs): (i64, i64, i64) = sqlx::query_as(
        "SELECT count(*), count(DISTINCT password_hash),
                (SELECT count(*) FROM operation_log WHERE op_type='IMPORT')
         FROM user_account WHERE id <> $1",
    )
    .bind(actor.user_id)
    .fetch_one(&pool)
    .await?;
    assert_eq!((users, hashes, logs), (500, 500, 1));
    Ok(())
}

#[sqlx::test(migrations = "../../../db/migrations")]
#[ignore = "requires disposable PostgreSQL via DATABASE_URL"]
async fn duplicate_student_numbers_reject_both_batches_without_side_effects(
    pool: PgPool,
) -> TestResult {
    let (router, actor) = fixture(pool.clone(), FixedInitialPassword::default()).await?;
    let (created, _) = submit(
        router.clone(),
        &actor,
        json!({"items":[{"username":"fixture_existing", "student_no":"ST-002",
                         "password":random_fixture()}]}),
    )
    .await?;
    assert_eq!(created, StatusCode::CREATED);

    let effects = || {
        sqlx::query_as::<_, (i64, i64, i64, i64, i64)>(
            "SELECT (SELECT count(*) FROM user_account),
                    (SELECT count(*) FROM user_statistics),
                    (SELECT count(*) FROM user_role),
                    (SELECT count(*) FROM operation_log),
                    (SELECT version FROM cache_epoch WHERE scope='user_create' AND entity_id=0)",
        )
        .fetch_one(&pool)
    };
    let before = effects().await?;
    for (case, first_number, second_number) in [
        ("same batch", " ST-001 ", "ST-001"),
        ("stored record", "ST-003", " ST-002 "),
    ] {
        let (status, body) = submit(
            router.clone(),
            &actor,
            json!({"items":[
                {"username":"fixture_first", "student_no":first_number, "password":random_fixture()},
                {"username":"fixture_second", "student_no":second_number, "password":random_fixture()}
            ]}),
        )
        .await?;
        assert_eq!(status, StatusCode::CONFLICT, "{case}");
        assert_eq!(body["code"], "USER_ALREADY_EXISTS", "{case}");
        assert!(body["data"].is_null(), "{case}");
        assert_eq!(effects().await?, before, "{case}");
        let account: (String, Option<String>) = sqlx::query_as(
            "SELECT username, student_no FROM user_account WHERE student_no='ST-002'",
        )
        .fetch_one(&pool)
        .await?;
        assert_eq!(
            account,
            ("fixture_existing".into(), Some("ST-002".into())),
            "{case}"
        );
    }
    Ok(())
}

#[sqlx::test(migrations = "../../../db/migrations")]
#[ignore = "requires disposable PostgreSQL via DATABASE_URL"]
async fn commit_failure_has_no_result_and_lost_ack_cannot_reissue_it(pool: PgPool) -> TestResult {
    let (router, mut actor) = fixture(pool.clone(), FixedInitialPassword::default()).await?;
    let secret = random_fixture();
    let request = json!({
        "initial_password_mode": "RANDOM_ALPHANUMERIC_10",
        "items": [{"username":" FIXTURE_LOST_ACK ","password":secret}]
    });
    let initial_epoch: i64 = sqlx::query_scalar(
        "SELECT version FROM cache_epoch WHERE scope='user_create' AND entity_id=0",
    )
    .fetch_one(&pool)
    .await?;
    sqlx::raw_sql(
        "CREATE FUNCTION fixture_reject_commit() RETURNS trigger LANGUAGE plpgsql AS
          $$ BEGIN RAISE EXCEPTION 'fixture commit failure'; END; $$;
         CREATE CONSTRAINT TRIGGER fixture_reject_commit AFTER INSERT ON operation_log
          DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION fixture_reject_commit();",
    )
    .execute(&pool)
    .await?;

    let failed = submit_response(router.clone(), &actor, request.clone()).await?;
    assert_eq!(failed.status(), StatusCode::INTERNAL_SERVER_ERROR);
    let diagnostic = failed
        .extensions()
        .get::<InternalErrorDiagnostic>()
        .ok_or("missing failure diagnostic")?;
    assert!(diagnostic.detail.contains("fixture commit failure"));
    assert!(
        !diagnostic.detail.contains(&secret),
        "credential in error diagnostic"
    );
    let failed: Value = serde_json::from_slice(&to_bytes(failed.into_body(), 4096).await?)?;
    assert!(failed["data"].is_null());
    assert!(
        !failed.to_string().contains(&secret),
        "credential in failure response"
    );
    let effects: (i64, i64, i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM user_account WHERE id <> $1),
                (SELECT count(*) FROM user_statistics),
                (SELECT count(*) FROM user_role WHERE user_id <> $1),
                (SELECT count(*) FROM operation_log WHERE op_type='IMPORT'),
                (SELECT version FROM cache_epoch WHERE scope='user_create' AND entity_id=0)",
    )
    .bind(actor.user_id)
    .fetch_one(&pool)
    .await?;
    assert_eq!(effects, (0, 0, 0, 0, initial_epoch));
    sqlx::query("DROP TRIGGER fixture_reject_commit ON operation_log")
        .execute(&pool)
        .await?;

    // The client receives no outcome after the server has formed a committed response.
    let discarded = submit_response(router.clone(), &actor, request.clone()).await?;
    assert_eq!(discarded.status(), StatusCode::CREATED);
    drop(discarded);
    let (status, retry) = submit(router.clone(), &actor, request).await?;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(retry["data"].is_null());
    assert!(
        !retry.to_string().contains(&secret),
        "credential in duplicate response"
    );
    let (accounts, notes): (i64, Option<String>) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM user_account WHERE username='fixture_lost_ack'),
                (SELECT string_agg(detail::text, ',') FROM operation_log WHERE op_type='IMPORT')",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(accounts, 1);
    let notes = notes.ok_or("missing batch audit")?;
    assert!(!notes.contains(&secret), "credential in operation audit");

    actor.perms.push(perm::USER_VIEW_ALL.to_owned());
    let listed = call(
        router,
        Request::get("/api/admin/users?keyword=fixture_lost_ack")
            .extension(actor)
            .body(Body::empty())?,
    )
    .await?;
    assert_eq!(listed.status(), StatusCode::OK);
    let listed: Value = serde_json::from_slice(&to_bytes(listed.into_body(), 4096).await?)?;
    assert_eq!(listed["data"]["items"][0]["username"], "fixture_lost_ack");
    assert!(listed["data"]["items"][0]
        .get("generated_password")
        .is_none());
    assert!(
        !listed.to_string().contains(&secret),
        "credential read back from list"
    );
    Ok(())
}
