use axum::{
    body::{to_bytes, Body},
    extract::FromRef,
    http::{header, Method, Request, StatusCode},
    middleware, Extension, Router,
};
use rhenium_auth::{
    perm, require_auth_middleware, role, AuthSession, PasswordPolicyConfig, SessionStore,
};
use rhenium_core::{ErrorCode, RequestContext, UserId};
use rhenium_infra::cache::CacheClient;
use serde_json::{json, Value};
use sqlx::PgPool;
use tower::ServiceExt;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const SEED: &str = include_str!("../../../../db/seed/001_init_rbac_languages.sql");

#[derive(Clone, FromRef)]
struct State {
    pool: PgPool,
    cache: CacheClient,
    sessions: SessionStore,
    policy: PasswordPolicyConfig,
}

impl State {
    async fn new(pool: PgPool, redis_db: u8) -> TestResult<Self> {
        sqlx::raw_sql(SEED).execute(&pool).await?;
        let url = std::env::var("RHENIUM_ITEM58_REDIS_URL")?;
        let redis = redis::Client::open(format!("{}/{redis_db}", url.trim_end_matches('/')))?;
        let cache = CacheClient::new(redis::aio::ConnectionManager::new(redis).await?);
        Ok(Self {
            sessions: SessionStore::new(cache.clone()).with_epoch_pool(pool.clone()),
            pool,
            cache,
            policy: PasswordPolicyConfig::default(),
        })
    }

    fn router(&self) -> Router {
        Router::new()
            .nest("/api/admin", rhenium_user::admin_routes())
            .nest("/api", rhenium_submission::submission_optional_routes())
            .nest("/api/users", rhenium_user::user_public_routes())
            .route_layer(middleware::from_fn_with_state(
                self.sessions.clone(),
                require_auth_middleware,
            ))
            .layer(Extension(RequestContext {
                trace_id: "item58".to_owned(),
                client_ip: None,
            }))
            .with_state(self.clone())
    }

    async fn account(&self, username: &str, roles: &[&str]) -> TestResult<Account> {
        let id: UserId = sqlx::query_scalar(
            "INSERT INTO user_account (username, nickname, password_hash, password_initialized)
             VALUES ($1, $1, 'fixture', TRUE) RETURNING id",
        )
        .bind(username)
        .fetch_one(&self.pool)
        .await?;
        let count = sqlx::query(
            "INSERT INTO user_role (user_id, role_id) SELECT $1, id FROM role WHERE code = ANY($2)",
        )
        .bind(id)
        .bind(roles)
        .execute(&self.pool)
        .await?
        .rows_affected();
        assert_eq!(count as usize, roles.len());
        let session = AuthSession {
            user_id: id,
            username: username.to_owned(),
            roles: roles.iter().map(|code| (*code).to_owned()).collect(),
            perms: Vec::new(),
            login_ip: None,
            login_at: None,
        };
        let token = self.sessions.issue_with_epoch(&session, 0).await?.token;
        Ok(Account { id, token })
    }

    async fn grant(&self, roles: &[&str], permission: &str) -> sqlx::Result<()> {
        sqlx::query(
            "INSERT INTO role_permission (role_id, permission_id)
             SELECT r.id, p.id FROM role r CROSS JOIN permission p
             WHERE r.code = ANY($1) AND p.code = $2",
        )
        .bind(roles)
        .bind(permission)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn snapshot(&self) -> sqlx::Result<Value> {
        sqlx::query_scalar(
            "SELECT jsonb_build_array(
               (SELECT jsonb_agg(jsonb_build_array(xmin::text, u) ORDER BY id) FROM user_account u),
               (SELECT jsonb_agg(jsonb_build_array(xmin::text, r) ORDER BY user_id, role_id) FROM user_role r),
               (SELECT jsonb_agg(jsonb_build_array(xmin::text, e) ORDER BY scope, entity_id) FROM cache_epoch e),
               (SELECT jsonb_agg(to_jsonb(o) ORDER BY id) FROM session_revocation_outbox o),
               (SELECT jsonb_agg(to_jsonb(l) ORDER BY id) FROM operation_log l)
             )",
        )
        .fetch_one(&self.pool)
        .await
    }
}

struct Account {
    id: UserId,
    token: String,
}

async fn request(
    app: &Router,
    method: Method,
    uri: &str,
    actor: Option<&Account>,
    body: Value,
    expected: StatusCode,
) -> TestResult<Value> {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json");
    if let Some(actor) = actor {
        request = request.header(header::AUTHORIZATION, format!("Bearer {}", actor.token));
    }
    let response = app
        .clone()
        .oneshot(request.body(Body::from(body.to_string()))?)
        .await?;
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 128 * 1024).await?;
    assert_eq!(
        status,
        expected,
        "{uri}: {}",
        String::from_utf8_lossy(&bytes)
    );
    if status == StatusCode::FORBIDDEN {
        let value: Value = serde_json::from_slice(&bytes)?;
        assert_eq!(value["code"], json!(ErrorCode::PermForbidden));
        Ok(value)
    } else if status.is_success() {
        Ok(serde_json::from_slice::<Value>(&bytes)?["data"].clone())
    } else {
        Ok(Value::Null)
    }
}

async fn get(app: &Router, path: &str, actor: &Account) -> TestResult<Value> {
    request(
        app,
        Method::GET,
        path,
        Some(actor),
        Value::Null,
        StatusCode::OK,
    )
    .await
}

async fn update_user(app: &Router, actor: &Account, target: &Account) -> TestResult<Value> {
    let uri = format!("/api/admin/users/{}", target.id);
    request(
        app,
        Method::PUT,
        &uri,
        Some(actor),
        json!({"nickname": "Edited nickname"}),
        StatusCode::OK,
    )
    .await
}

async fn assert_no_mutation(
    state: &State,
    app: &Router,
    actor: &Account,
    target: &Account,
    path_suffix: &str,
    payload: Value,
    status: StatusCode,
) -> TestResult {
    let before = state.snapshot().await?;
    request(
        app,
        Method::PUT,
        &format!("/api/admin/users/{}{path_suffix}", target.id),
        Some(actor),
        payload,
        status,
    )
    .await?;
    assert_eq!(state.snapshot().await?, before);
    assert!(state.sessions.get_session(&target.token).await?.is_some());
    Ok(())
}

#[sqlx::test(migrations = "../../../db/migrations")]
#[ignore = "requires isolated PostgreSQL via DATABASE_URL and Redis via RHENIUM_ITEM58_REDIS_URL"]
async fn submissions_problem_filter_combines_with_visibility_and_other_filters(
    pool: PgPool,
) -> TestResult {
    let state = State::new(pool, 1).await?;
    let viewer = state.account("submission_viewer", &[role::TEACHER]).await?;
    let ordinary = state.account("submission_ordinary", &[role::USER]).await?;
    let app = state.router();
    sqlx::raw_sql(
        "INSERT INTO problem (id, title, visibility) VALUES (2521, 'Wanted', 1), (2522, 'Other', 1), (2523, 'Hidden', 2);
         INSERT INTO contest (id, creator_id, title, start_time, end_time)
         VALUES (901, 1, 'Ended contest', NOW() - INTERVAL '2 days', NOW() - INTERVAL '1 day');
         INSERT INTO contest_problem (contest_id, problem_id, display_seq)
         VALUES (901, 2521, 1), (901, 2522, 2), (901, 2523, 3);",
    )
    .execute(&state.pool)
    .await?;
    sqlx::query(
        "INSERT INTO submission (id, problem_id, user_id, contest_id, language_id, status, code, client_ip)
         SELECT id, CASE WHEN id % 2 = 1 THEN 2521 ELSE 2522 END,
                CASE WHEN id % 4 = 3 THEN $1 ELSE $2 END,
                CASE WHEN id > 12 THEN 901 END,
                (SELECT MIN(id) FROM language), CASE WHEN id % 3 = 0 THEN -1 ELSE 0 END,
                'fixture', '192.0.2.1'
         FROM generate_series(1, 24) AS id
         UNION ALL
         SELECT 25, 2523, $2, NULL, (SELECT MIN(id) FROM language), 0, 'fixture', '192.0.2.1'
         UNION ALL
         SELECT 26, 2523, $2, 901, (SELECT MIN(id) FROM language), 0, 'fixture', '192.0.2.1'",
    )
    .bind(viewer.id)
    .bind(ordinary.id)
    .execute(&state.pool)
    .await?;

    let page1 = get(&app, "/api/submissions?problem_id=2521&size=10", &viewer).await?;
    assert_submission_ids(&page1, 2521, &[23, 21, 19, 17, 15, 13, 11, 9, 7, 5])?;
    assert_eq!(page1["items"][0]["contest_id"], 901);
    assert!(page1["items"][9]["contest_id"].is_null());
    assert_eq!(page1["has_more"], true);
    let cursor = page1["next_cursor"].as_i64().unwrap();
    assert_eq!(cursor, 5);
    let next = format!("/api/submissions?problem_id=2521&size=10&cursor={cursor}");
    let page2 = get(&app, &next, &viewer).await?;
    assert_submission_ids(&page2, 2521, &[3, 1])?;
    assert_eq!(page2["has_more"], false);
    for (query, actor, problem, expected) in [
        (
            "problem_id=2521&cursor=21&mine=true&status=0",
            &viewer,
            2521,
            &[19, 11, 7][..],
        ),
        ("problem_id=2521", &ordinary, 2521, &[11, 9, 7, 5, 3, 1][..]),
        (
            "problem_id=2521&contest_id=901",
            &ordinary,
            2521,
            &[23, 21, 19, 17, 15, 13][..],
        ),
        ("problem_id=2523", &ordinary, 2523, &[][..]),
        ("problem_id=2523&mine=true", &ordinary, 2523, &[][..]),
        ("problem_id=2523", &viewer, 2523, &[26, 25][..]),
    ] {
        let uri = format!("/api/submissions?{query}");
        assert_submission_ids(&get(&app, &uri, actor).await?, problem, expected)?;
    }
    for (problem, actor, status) in [
        ("2521", None, StatusCode::UNAUTHORIZED),
        ("0", Some(&ordinary), StatusCode::BAD_REQUEST),
        ("-1", Some(&ordinary), StatusCode::BAD_REQUEST),
        ("bad", Some(&ordinary), StatusCode::BAD_REQUEST),
    ] {
        let uri = format!("/api/submissions?problem_id={problem}");
        request(&app, Method::GET, &uri, actor, Value::Null, status).await?;
    }
    Ok(())
}

fn assert_submission_ids(page: &Value, problem: i64, expected: &[i64]) -> TestResult {
    let items = page["items"].as_array().ok_or("missing submission list")?;
    assert_eq!(items.len(), expected.len());
    for (item, id) in items.iter().zip(expected) {
        assert_eq!(item["problem_id"], problem);
        assert_eq!(item["submit_id"], *id);
    }
    Ok(())
}

#[sqlx::test(migrations = "../../../db/migrations")]
#[ignore = "requires isolated PostgreSQL via DATABASE_URL and Redis via RHENIUM_ITEM58_REDIS_URL"]
async fn user_edits_enforce_the_entire_role_hierarchy(pool: PgPool) -> TestResult {
    let state = State::new(pool, 2).await?;
    let app = state.router();
    sqlx::query(
        "INSERT INTO role (name, code) VALUES ('Custom', 'custom'), ('Observer', 'observer')",
    )
    .execute(&state.pool)
    .await?;
    state
        .grant(
            &[
                role::PROBLEM_EDITOR,
                role::COLLABORATOR,
                role::USER,
                "custom",
            ],
            perm::USER_UPDATE,
        )
        .await?;
    let mut accounts = Vec::new();
    for (rank, code) in [
        role::USER,
        role::COLLABORATOR,
        role::TEACHER,
        role::PROBLEM_EDITOR,
        role::ADMIN,
        role::SYSADMIN,
    ]
    .into_iter()
    .enumerate()
    {
        let username = format!("matrix_{rank}");
        accounts.push(state.account(&username, &[code]).await?);
    }
    let teacher = &accounts[2];
    let owner = &accounts[5];
    let reject_edit = |actor, target, status| {
        assert_no_mutation(
            &state,
            &app,
            actor,
            target,
            "",
            json!({"is_disabled": true}),
            status,
        )
    };
    for (actor_rank, actor) in accounts.iter().enumerate() {
        for (target_rank, target) in accounts.iter().enumerate() {
            if actor_rank >= target_rank {
                let edited = update_user(&app, actor, target).await?;
                assert_eq!(edited["max_role_rank"], target_rank);
            } else {
                reject_edit(actor, target, StatusCode::FORBIDDEN).await?;
            }
        }
    }
    let custom = state.account("rank_zero", &["custom"]).await?;
    let observer = state.account("rank_no_edit", &["observer"]).await?;
    let edited = update_user(&app, &custom, &accounts[0]).await?;
    assert_eq!(edited["max_role_rank"], 0);
    let multi = state
        .account("rank_multi", &[role::USER, role::PROBLEM_EDITOR])
        .await?;
    let limited_actor = state
        .account("rank_limited", &[role::TEACHER, role::PROBLEM_EDITOR])
        .await?;
    for (actor, target) in [
        (&custom, &accounts[1]),
        (&observer, &custom),
        (teacher, &multi),
    ] {
        reject_edit(actor, target, StatusCode::FORBIDDEN).await?;
    }
    sqlx::query("UPDATE role SET is_enabled = FALSE WHERE code = 'problem_editor'")
        .execute(&state.pool)
        .await?;
    reject_edit(&limited_actor, &multi, StatusCode::FORBIDDEN).await?;
    let list = get(&app, "/api/admin/users?keyword=rank_", teacher).await?;
    let rows = list["items"].as_array().unwrap();
    for (username, rank) in [
        ("rank_multi", 3),
        ("rank_limited", 3),
        ("rank_zero", 0),
        ("rank_no_edit", 0),
    ] {
        let row = rows
            .iter()
            .find(|item| item["username"] == username)
            .unwrap();
        assert_eq!(row["max_role_rank"], rank);
        if username == "rank_multi" {
            assert_eq!(row["roles"][0]["code"], role::USER);
            assert_eq!(row["roles"].as_array().unwrap().len(), 1);
        }
    }
    let updated = update_user(&app, owner, &multi).await?;
    assert_eq!(updated["max_role_rank"], 3);
    assert_eq!(updated["roles"][0]["code"], role::USER);
    let public = get(&app, &format!("/api/users/{}", multi.id), teacher).await?;
    assert!(public.get("max_role_rank").is_none());
    assert_eq!(public["roles"], updated["roles"]);
    reject_edit(owner, owner, StatusCode::BAD_REQUEST).await?;
    Ok(())
}

#[sqlx::test(migrations = "../../../db/migrations")]
#[ignore = "requires isolated PostgreSQL via DATABASE_URL and Redis via RHENIUM_ITEM58_REDIS_URL"]
async fn role_assignment_requires_permission_and_an_enabled_management_role(
    pool: PgPool,
) -> TestResult {
    let state = State::new(pool, 3).await?;
    let app = state.router();
    state.grant(&[role::TEACHER], perm::ROLE_ASSIGN).await?;
    let owner = state.account("assign_owner", &[role::SYSADMIN]).await?;
    let admin = state.account("assign_admin", &[role::ADMIN]).await?;
    let teacher = state.account("assign_teacher", &[role::TEACHER]).await?;
    let user = state.account("assign_user", &[role::USER]).await?;
    let multi = state
        .account("assign_multi", &[role::USER, role::ADMIN])
        .await?;
    let protected = state
        .account(
            "assign_protected",
            &[role::USER, role::SYSADMIN, role::TEACHER],
        )
        .await?;
    let role_ids = |code: &'static str| {
        sqlx::query_scalar::<_, i64>("SELECT id FROM role WHERE code = $1")
            .bind(code)
            .fetch_one(&state.pool)
    };
    let user_role = json!({"role_ids": [role_ids(role::USER).await?]});
    let admin_role = json!({"role_ids": [role_ids(role::ADMIN).await?]});
    let sysadmin_role = json!({"role_ids": [role_ids(role::SYSADMIN).await?]});
    let reject_assignment = |actor, target, payload, status| {
        assert_no_mutation(&state, &app, actor, target, "/roles", payload, status)
    };
    for (actor, target, roles) in [
        (&teacher, &user, &user_role),
        (&admin, &admin, &user_role),
        (&admin, &multi, &user_role),
        (&admin, &owner, &user_role),
        (&admin, &user, &admin_role),
        (&admin, &user, &sysadmin_role),
    ] {
        reject_assignment(actor, target, roles.clone(), StatusCode::FORBIDDEN).await?;
    }
    // Account protection follows the binding even when its role is disabled.
    sqlx::query("UPDATE role SET is_enabled = FALSE WHERE code = 'sysadmin'")
        .execute(&state.pool)
        .await?;
    for (suffix, payload) in [
        ("/roles", user_role.clone()),
        ("", json!({"is_disabled": true})),
    ] {
        assert_no_mutation(
            &state,
            &app,
            &admin,
            &protected,
            suffix,
            payload,
            StatusCode::FORBIDDEN,
        )
        .await?;
    }
    reject_assignment(
        &protected,
        &teacher,
        user_role.clone(),
        StatusCode::FORBIDDEN,
    )
    .await?;
    sqlx::query("UPDATE role SET is_enabled = TRUE WHERE code = 'sysadmin'")
        .execute(&state.pool)
        .await?;
    let collaborator_role = json!({"role_ids": [role_ids(role::COLLABORATOR).await?]});
    for (actor, target, roles, expected) in [
        (&owner, &protected, user_role.clone(), role::USER),
        (&admin, &user, collaborator_role, role::COLLABORATOR),
    ] {
        let uri = format!("/api/admin/users/{}/roles", target.id);
        let updated = request(&app, Method::PUT, &uri, Some(actor), roles, StatusCode::OK).await?;
        assert_eq!(updated[0]["code"], expected);
        assert!(state.sessions.get_session(&target.token).await?.is_none());
    }
    reject_assignment(&owner, &owner, user_role.clone(), StatusCode::BAD_REQUEST).await?;
    sqlx::query("UPDATE permission SET is_enabled = FALSE WHERE code = 'role:assign'")
        .execute(&state.pool)
        .await?;
    // Use a previously untouched target with a live session.
    reject_assignment(&admin, &teacher, user_role, StatusCode::FORBIDDEN).await?;
    Ok(())
}
