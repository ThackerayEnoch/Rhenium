#![allow(clippy::unwrap_used)]

use axum::{
    body::{to_bytes, Body},
    extract::FromRef,
    http::{Request, StatusCode},
    response::Response,
    Router, ServiceExt,
};
use rhenium_auth::{AuthSession, SessionStore};
use rhenium_core::{RequestContext, UserId};
use serde_json::{json, Value};
use sqlx::PgPool;

#[derive(Clone)]
struct State(PgPool);
impl FromRef<State> for PgPool {
    fn from_ref(state: &State) -> Self {
        state.0.clone()
    }
}
impl FromRef<State> for SessionStore {
    fn from_ref(_: &State) -> Self {
        Self::in_memory()
    }
}

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn router(pool: PgPool) -> Router {
    Router::new()
        .nest("/api/admin", rhenium_user::security::routes())
        .with_state(State(pool))
}

fn request(method: &str, path: &str, caller: UserId, perms: &[&str], data: Value) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", "application/json")
        .extension(AuthSession {
            user_id: caller,
            username: "fixture_actor".into(),
            roles: vec![],
            perms: perms.iter().map(|p| (*p).to_owned()).collect(),
            login_ip: None,
            login_at: None,
        })
        .extension(RequestContext {
            trace_id: "fixture-strategy".into(),
            client_ip: None,
        })
        .body(Body::from(data.to_string()))
        .unwrap()
}

async fn call<S>(mut router: S, request: Request<Body>) -> Result<Response, S::Error>
where
    S: ServiceExt<Request<Body>, Response = Response>,
{
    std::future::poll_fn(|cx| router.poll_ready(cx)).await?;
    router.call(request).await
}

async fn read(router: Router, request: Request<Body>) -> TestResult<(StatusCode, Value)> {
    let response = call(router, request).await?;
    let status = response.status();
    let body = to_bytes(response.into_body(), 1024 * 1024).await?;
    Ok((status, serde_json::from_slice(&body).unwrap_or(Value::Null)))
}

#[tokio::test]
async fn list_rejects_writers_without_read_permission_before_database_io() -> TestResult {
    let pool = PgPool::connect_lazy("postgresql://fixture@127.0.0.1:1/postgres")?;
    pool.close().await;
    let response = call(
        router(pool),
        request(
            "GET",
            "/api/admin/ip-strategies",
            UserId::new(1).unwrap(),
            &["whitelist:manage"],
            Value::Null,
        ),
    )
    .await?;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    Ok(())
}

async fn seed(pool: &PgPool) -> TestResult<[UserId; 4]> {
    sqlx::raw_sql(include_str!(
        "../../../../db/seed/001_init_rbac_languages.sql"
    ))
    .execute(pool)
    .await?;
    let users: Vec<UserId> = sqlx::query_scalar(
        "INSERT INTO user_account(username,nickname,password_hash) VALUES
        ('fixture_operator','Fixture Operator','fixture unused'),
        ('fixture_first','Case_One','fixture unused'),
        ('fixture_second','CaseXTwo','fixture unused'),
        ('fixture_third','Third','fixture unused') RETURNING id",
    )
    .fetch_all(pool)
    .await?;
    sqlx::query("INSERT INTO user_role(user_id,role_id) SELECT $1,id FROM role WHERE code='admin'")
        .bind(users[0])
        .execute(pool)
        .await?;
    users.try_into().map_err(|_| "bad fixture inventory".into())
}

const BOTH: &[&str] = &["whitelist:view", "whitelist:manage"];

fn strategy(remark: &str, ip: &str) -> Value {
    json!({"ipv4_mode":"WHITELIST","ipv6_mode":"WHITELIST","ip_scope":"ALL",
        "is_enabled":true,"remark":remark,"whitelist":[ip, "2001:db8::1"]})
}

#[sqlx::test(migrations = "../../../db/migrations")]
#[ignore = "requires disposable PostgreSQL via DATABASE_URL"]
async fn saved_filters_pagination_and_preserving_updates(pool: PgPool) -> TestResult {
    let [actor, first, second, third] = seed(&pool).await?;
    let r = router(pool.clone());
    let get = |query: &str| {
        request(
            "GET",
            &format!("/api/admin/ip-strategies{query}"),
            actor,
            BOTH,
            Value::Null,
        )
    };
    let put = |id: UserId, body| {
        request(
            "PUT",
            &format!("/api/admin/users/{id}/ip-strategy"),
            actor,
            BOTH,
            body,
        )
    };
    let (status, body) = read(r.clone(), get("")).await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["data"]["total"], 0);
    assert_eq!(body["data"]["page_size"], 20);
    for query in [
        "?page=0",
        "?page_size=101",
        "?status=no",
        "?unknown=1",
        "?keyword=%00",
    ] {
        assert_eq!(
            read(r.clone(), get(query)).await?.0,
            StatusCode::BAD_REQUEST
        );
    }
    let too_long = format!("?keyword={}", "a".repeat(101));
    assert_eq!(
        read(r.clone(), get(&too_long)).await?.0,
        StatusCode::BAD_REQUEST
    );

    let mut config = strategy("保留备注", "192.0.2.4");
    config["whitelist"] = json!(["192.0.2.4", "192.0.2.4/32", "2001:db8::1"]);
    let (code, first_created) = read(r.clone(), put(first, config.clone())).await?;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(
        first_created["data"]["whitelist"],
        json!(["192.0.2.4/32", "2001:db8::1/128"])
    );
    let before: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM user_ip_whitelist WHERE user_id=$1 ORDER BY id")
            .bind(first)
            .fetch_all(&pool)
            .await?;
    config["expected_updated_at"] = first_created["data"]["updated_at"].clone();
    config["is_enabled"] = json!(false);
    config["expire_at"] = json!("2000-01-01T00:00:00Z");
    let (status, disabled) = read(r.clone(), put(first, config.clone())).await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        read(r.clone(), put(first, config.clone())).await?.0,
        StatusCode::CONFLICT
    );
    let mut expired = strategy("expired", "198.51.100.2");
    expired["expire_at"] = json!("2000-01-01T00:00:00Z");
    assert_eq!(
        read(r.clone(), put(second, expired)).await?.0,
        StatusCode::OK
    );
    let mut bad = strategy("invalid", "198.51.100.2/24");
    assert_eq!(
        read(r.clone(), put(third, bad)).await?.0,
        StatusCode::BAD_REQUEST
    );
    bad = strategy(&"x".repeat(256), "198.51.100.2");
    assert_eq!(
        read(r.clone(), put(third, bad)).await?.0,
        StatusCode::BAD_REQUEST
    );
    let (_, literal) = read(r.clone(), get("?keyword=%20cASE_%20")).await?;
    assert_eq!(literal["data"]["total"], 1);
    let row = &literal["data"]["items"][0];
    assert_eq!(row["user_id"], first.get());
    assert_eq!(row["status"], "disabled");
    assert_eq!(row["ipv4_cidr_count"], 1);
    assert_eq!(row["ipv6_cidr_count"], 1);
    for key in ["created_by", "whitelist", "email", "password_hash"] {
        assert!(row.get(key).is_none());
    }
    let (_, expired) = read(r.clone(), get("?status=expired")).await?;
    assert_eq!(expired["data"]["items"][0]["user_id"], second.get());
    let (_, next) = read(r.clone(), get("?page=2&page_size=1")).await?;
    assert_eq!(next["data"]["items"][0]["user_id"], second.get());
    let (_, empty) = read(r.clone(), get("?page=3&page_size=1")).await?;
    assert_eq!(empty["data"]["items"], json!([]));
    assert_eq!(empty["data"]["total"], 2);

    config["expected_updated_at"] = disabled["data"]["updated_at"].clone();
    config["ipv4_mode"] = json!("ALLOW_ALL");
    config["ipv6_mode"] = json!("ALLOW_ALL");
    config["expire_at"] = Value::Null;
    let (_, reset) = read(r.clone(), put(first, config)).await?;
    assert_eq!(reset["data"]["remark"], "保留备注");
    assert_eq!(reset["data"]["ipv4_mode"], "ALLOW_ALL");
    assert_eq!(reset["data"]["expire_at"], Value::Null);
    let after: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM user_ip_whitelist WHERE user_id=$1 ORDER BY id")
            .bind(first)
            .fetch_all(&pool)
            .await?;
    assert_eq!(before, after);
    let (_, absent) = read(
        r,
        request(
            "GET",
            &format!("/api/admin/users/{third}/ip-strategy"),
            actor,
            BOTH,
            Value::Null,
        ),
    )
    .await?;
    assert_eq!(absent["data"]["updated_at"], Value::Null);
    Ok(())
}

#[sqlx::test(migrations = "../../../db/migrations")]
#[ignore = "requires disposable PostgreSQL via DATABASE_URL"]
async fn only_one_create_and_details_never_show_a_mixed_snapshot(pool: PgPool) -> TestResult {
    let [actor, target, ..] = seed(&pool).await?;
    let r = router(pool.clone());
    let path = format!("/api/admin/users/{target}/ip-strategy");
    let mut left = strategy("left", "192.0.2.8");
    let mut right = strategy("right", "192.0.2.9");
    left["create_only"] = json!(true);
    right["create_only"] = json!(true);
    let lock = pool.begin().await?;
    let mut lock = lock;
    sqlx::query("SELECT id FROM user_account WHERE id=$1 FOR UPDATE")
        .bind(target)
        .execute(&mut *lock)
        .await?;
    let (left, right, release) = tokio::join!(
        read(r.clone(), request("PUT", &path, actor, BOTH, left)),
        read(r.clone(), request("PUT", &path, actor, BOTH, right)),
        async {
            tokio::time::sleep(std::time::Duration::from_millis(30)).await;
            lock.commit().await
        }
    );
    release?;
    let (left, right) = (left?, right?);
    let (winner, loser) = if left.0 == StatusCode::OK {
        (left, right)
    } else {
        (right, left)
    };
    assert_eq!(winner.0, StatusCode::OK);
    assert_eq!(loser.0, StatusCode::CONFLICT);
    assert_eq!(loser.1["code"], "IP_STRATEGY_VERSION_CONFLICT");
    let (_, saved) = read(r.clone(), request("GET", &path, actor, BOTH, Value::Null)).await?;
    assert_eq!(saved["data"], winner.1["data"]);
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM operation_log WHERE target_type='user_ip_strategy'",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(count, 1);
    let mut invalid = strategy("invalid", "192.0.2.1");
    invalid["create_only"] = json!(true);
    invalid["expected_updated_at"] = saved["data"]["updated_at"].clone();
    assert_eq!(
        read(r.clone(), request("PUT", &path, actor, BOTH, invalid))
            .await?
            .0,
        StatusCode::BAD_REQUEST
    );

    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE user_ip_strategy SET remark='next',ipv4_mode='DENY_ALL' WHERE user_id=$1")
        .bind(target)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM user_ip_whitelist WHERE user_id=$1")
        .bind(target)
        .execute(&mut *tx)
        .await?;
    let (_, during) = read(r.clone(), request("GET", &path, actor, BOTH, Value::Null)).await?;
    assert_eq!(during["data"], saved["data"]);
    tx.commit().await?;
    let (_, after) = read(r, request("GET", &path, actor, BOTH, Value::Null)).await?;
    assert_eq!(after["data"]["ipv4_mode"], "DENY_ALL");
    assert_eq!(after["data"]["whitelist"], json!([]));
    Ok(())
}

#[sqlx::test(migrations = "../../../db/migrations")]
#[ignore = "requires disposable PostgreSQL via DATABASE_URL"]
async fn batch_and_create_only_serialize_on_the_same_user(pool: PgPool) -> TestResult {
    let [actor, target, ..] = seed(&pool).await?;
    let r = router(pool.clone());
    let mut batch = strategy("batch", "192.0.2.20");
    batch["username"] = json!("fixture_first");
    let payload = json!({"items":[batch]});
    for path in [
        "/api/admin/ip-strategies/import/parse",
        "/api/admin/ip-strategies/import",
    ] {
        let rejected = call(
            r.clone(),
            request("POST", path, actor, &["whitelist:view"], payload.clone()),
        )
        .await?;
        assert_eq!(rejected.status(), StatusCode::FORBIDDEN);
    }
    let manage = &["whitelist:manage"];
    let (_, previewed) = read(
        r.clone(),
        request(
            "POST",
            "/api/admin/ip-strategies/import/parse",
            actor,
            manage,
            payload.clone(),
        ),
    )
    .await?;
    assert_eq!(
        previewed["data"]["items"][0]["whitelist"][0],
        "192.0.2.20/32"
    );

    let mut tx = pool.begin().await?;
    sqlx::query("SELECT id FROM user_account WHERE id=$1 FOR UPDATE")
        .bind(target)
        .execute(&mut *tx)
        .await?;
    let path = format!("/api/admin/users/{target}/ip-strategy");
    let mut only = strategy("create", "192.0.2.30");
    only["create_only"] = json!(true);
    let finished = tokio::join!(
        read(
            r.clone(),
            request(
                "POST",
                "/api/admin/ip-strategies/import",
                actor,
                manage,
                payload.clone()
            )
        ),
        read(r.clone(), request("PUT", &path, actor, manage, only)),
        async {
            tokio::time::sleep(std::time::Duration::from_millis(30)).await;
            tx.commit().await
        }
    );
    finished.2?;
    assert_eq!(finished.0?.0, StatusCode::OK);
    let created = finished.1?;
    assert!(created.0 == StatusCode::OK || created.0 == StatusCode::CONFLICT);
    let (_, final_state) = read(r.clone(), request("GET", &path, actor, BOTH, Value::Null)).await?;
    assert_eq!(final_state["data"]["remark"], "batch");
    assert_eq!(final_state["data"]["whitelist"][0], "192.0.2.20/32");
    let before: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM user_ip_whitelist WHERE user_id=$1 ORDER BY id")
            .bind(target)
            .fetch_all(&pool)
            .await?;
    assert_eq!(
        read(
            r,
            request(
                "POST",
                "/api/admin/ip-strategies/import",
                actor,
                manage,
                payload
            )
        )
        .await?
        .0,
        StatusCode::OK
    );
    let after: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM user_ip_whitelist WHERE user_id=$1 ORDER BY id")
            .bind(target)
            .fetch_all(&pool)
            .await?;
    assert_eq!(before, after);
    Ok(())
}
