use super::{isolated, support::*, *};
use reqwest::Method;
use rhenium_core::{AppError, ErrorCode, UserId};
use rhenium_infra::cache::{AuthzCacheKey, AuthzEvaluation, CacheClient, RedisKey};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

#[test]
#[ignore = "requires disposable PostgreSQL and RabbitMQ plus an isolated Redis process"]
fn two_nodes_enforce_899_and_900_second_caps_and_future_contest_boundaries() -> TestResult {
    isolated::run_review(|fixture| Box::pin(ttl_and_phase(fixture)))
}

async fn ttl_and_phase(fixture: &mut isolated::Fixture) -> TestResult {
    let nodes = Nodes::start(fixture, 899).await?;
    let store = session_store(fixture).await?;
    let at_900 = nodes.user("ttl_900", &[]).await?;
    let at_899 = nodes.user("ttl_899", &[]).await?;
    for (id, base, cap) in [(at_900, &nodes.a, 900_000), (at_899, &nodes.b, 899_000)] {
        let member = client_for(&token(&store, id).await?)?;
        expect(request(&member, Method::GET, base, "/languages"), 200, "OK").await?;
        let envelope = decision(fixture, &format!("authz:auth:active:{id}:")).await?;
        let remaining = envelope.valid_until_ms - envelope.published_at_ms;
        assert!(
            (cap - 1_000..=cap).contains(&remaining),
            "cap {cap}, remaining {remaining}"
        );
        let other = if base == &nodes.a { &nodes.b } else { &nodes.a };
        expect(
            request(&member, Method::GET, other, "/languages"),
            200,
            "OK",
        )
        .await?;
        let hit = decision(fixture, &format!("authz:auth:active:{id}:")).await?;
        if cap == 900_000 {
            assert!((898_000..=899_000).contains(&(hit.valid_until_ms - hit.published_at_ms)));
        } else {
            assert_eq!(envelope.valid_until_ms, hit.valid_until_ms);
        }
    }
    let member = client_for(&token(&store, at_899).await?)?;
    let contest = nodes.contest("private", true, 3, 7).await?;
    nodes.enroll(contest, at_899).await?;
    let path = format!("/contests/{contest}/rank");
    expect(
        request(&member, Method::GET, &nodes.a, &path),
        403,
        "CONTEST_NOT_STARTED",
    )
    .await?;
    let end_ms: i64 = sqlx::query_scalar(
        "SELECT trunc(extract(epoch FROM end_time)*1000)::bigint FROM contest WHERE id=$1",
    )
    .bind(contest)
    .fetch_one(&nodes.db)
    .await?;
    tokio::time::sleep(Duration::from_millis(3250)).await;
    expect(request(&member, Method::GET, &nodes.b, &path), 200, "OK").await?;
    let during = decision(
        fixture,
        &format!("authz:contest:content_read:{at_899}:{contest}:"),
    )
    .await?;
    assert_eq!(during.valid_until_ms, end_ms);
    tokio::time::sleep(Duration::from_secs(4)).await;
    expect(request(&member, Method::GET, &nodes.a, &path), 200, "OK").await?;
    let after = decision(
        fixture,
        &format!("authz:contest:content_read:{at_899}:{contest}:"),
    )
    .await?;
    assert!(after.published_at_ms >= end_ms);
    assert!(after.valid_until_ms > end_ms);
    let clarification = format!("/contests/{contest}/clarifications");
    expect(
        request(&member, Method::POST, &nodes.a, &clarification)
            .json(&json!({"title":"Ended","content":"Question"})),
        403,
        "CONTEST_ENDED",
    )
    .await?;
    Ok(())
}

#[test]
#[ignore = "requires disposable PostgreSQL and RabbitMQ plus an isolated Redis process"]
fn two_nodes_apply_reschedule_join_remove_account_expiry_and_rbac_revocation() -> TestResult {
    isolated::run_review(|fixture| Box::pin(invalidation(fixture)))
}

async fn invalidation(fixture: &mut isolated::Fixture) -> TestResult {
    let nodes = Nodes::start(fixture, 900).await?;
    let store = session_store(fixture).await?;
    let id = nodes.user("cache_invalidation", &["user:view:all"]).await?;
    let member = client_for(&token(&store, id).await?)?;
    let contest = nodes.contest("public", true, -3600, 3600).await?;
    let path = format!("/contests/{contest}");
    let rank = format!("{path}/rank");
    expect(
        request(&member, Method::GET, &nodes.b, &rank),
        403,
        "CONTEST_ACCESS_DENIED",
    )
    .await?;
    expect(
        request(&member, Method::POST, &nodes.a, &format!("{path}/join")).json(&json!({})),
        200,
        "OK",
    )
    .await?;
    expect(request(&member, Method::GET, &nodes.b, &rank), 200, "OK").await?;
    let lang: i64 =
        sqlx::query_scalar("SELECT id FROM language WHERE is_enabled ORDER BY id LIMIT 1")
            .fetch_one(&nodes.db)
            .await?;
    let problem: i64 = sqlx::query_scalar(
        "INSERT INTO problem(title,created_by) VALUES('Reschedule fixture',$1) RETURNING id",
    )
    .bind(nodes.admin_id)
    .fetch_one(&nodes.db)
    .await?;
    sqlx::query("INSERT INTO problem_language(problem_id,language_id) VALUES($1,$2)")
        .bind(problem)
        .bind(lang)
        .execute(&nodes.db)
        .await?;
    let now = OffsetDateTime::now_utc();
    let start = (now + time::Duration::hours(1)).format(&Rfc3339)?;
    let end = (now + time::Duration::hours(2)).format(&Rfc3339)?;
    expect(
        request(
            &nodes.admin,
            Method::PUT,
            &nodes.a,
            &format!("/admin{path}"),
        )
        .json(&json!({
            "title":"Rescheduled", "access_mode":"public", "start_time":start, "end_time":end,
            "language_ids":[lang], "problems":[{"problem_id":problem,"display_seq":0}]
        })),
        200,
        "OK",
    )
    .await?;
    expect(
        request(&member, Method::GET, &nodes.b, &rank),
        403,
        "CONTEST_NOT_STARTED",
    )
    .await?;
    expect(
        request(
            &nodes.admin,
            Method::DELETE,
            &nodes.a,
            &format!("/admin{path}/participants/{id}"),
        ),
        200,
        "OK",
    )
    .await?;
    expect(
        request(&member, Method::GET, &nodes.b, &rank),
        403,
        "CONTEST_ACCESS_DENIED",
    )
    .await?;

    expect(
        request(&member, Method::GET, &nodes.b, "/admin/users"),
        200,
        "OK",
    )
    .await?;
    let role: i64 = sqlx::query_scalar("SELECT id FROM role WHERE code='user'")
        .fetch_one(&nodes.db)
        .await?;
    expect(
        request(
            &nodes.admin,
            Method::PUT,
            &nodes.a,
            &format!("/admin/users/{id}/roles"),
        )
        .json(&json!({"role_ids":[role]})),
        200,
        "OK",
    )
    .await?;
    expect(
        request(&member, Method::GET, &nodes.b, "/admin/users"),
        401,
        "AUTH_TOKEN_EXPIRED",
    )
    .await?;

    let expiry_user = nodes.user("expiry_invalidation", &[]).await?;
    let expiring_token = token(&store, expiry_user).await?;
    let expiring = client_for(&expiring_token)?;
    expect(
        request(&expiring, Method::GET, &nodes.b, "/users/me"),
        200,
        "OK",
    )
    .await?;
    let expiry = OffsetDateTime::now_utc() + time::Duration::seconds(4);
    expect(
        request(
            &nodes.admin,
            Method::PUT,
            &nodes.a,
            &format!("/admin/users/{expiry_user}"),
        )
        .json(&json!({"expire_at":expiry.format(&Rfc3339)?})),
        200,
        "OK",
    )
    .await?;
    expect(
        request(&expiring, Method::GET, &nodes.b, "/users/me"),
        200,
        "OK",
    )
    .await?;
    let updated = decision(fixture, &format!("authz:auth:active:{expiry_user}:")).await?;
    assert_eq!(
        updated.valid_until_ms,
        (expiry.unix_timestamp_nanos() / 1_000_000) as i64
    );
    tokio::time::sleep(Duration::from_millis(4100)).await;
    expect(
        request(&expiring, Method::GET, &nodes.a, "/issues"),
        401,
        "AUTH_TOKEN_EXPIRED",
    )
    .await?;
    let user = UserId::try_from(expiry_user)?;
    let mut redis = isolated::redis_conn(fixture).await?;
    let remaining: i64 = redis::cmd("EXISTS")
        .arg(RedisKey::LoginToken(&expiring_token).as_key())
        .arg(RedisKey::LoginUser(user).as_key())
        .query_async(&mut redis)
        .await?;
    assert_eq!(remaining, 0);
    let min_epoch: Option<i64> = redis::cmd("GET")
        .arg(RedisKey::UserMinEpoch(user).as_key())
        .query_async(&mut redis)
        .await?;
    assert_eq!(min_epoch, Some(0));
    let online: Option<f64> = redis::cmd("ZSCORE")
        .arg(RedisKey::OnlineTokenIndex.as_key())
        .arg(&expiring_token)
        .query_async(&mut redis)
        .await?;
    assert!(online.is_none());
    expect(
        request(&expiring, Method::GET, &nodes.b, "/users/me"),
        401,
        "AUTH_TOKEN_EXPIRED",
    )
    .await?;
    Ok(())
}

#[test]
#[ignore = "requires disposable PostgreSQL and RabbitMQ plus an isolated Redis process"]
fn two_nodes_fail_closed_when_redis_rejects_reads() -> TestResult {
    isolated::run_review(|fixture| Box::pin(redis_fault(fixture)))
}

async fn redis_fault(fixture: &mut isolated::Fixture) -> TestResult {
    let nodes = Nodes::start(fixture, 900).await?;
    let store = session_store(fixture).await?;
    let id = nodes.user("redis_fault", &[]).await?;
    let actor = client_for(&token(&store, id).await?)?;
    let mut redis = isolated::redis_conn(fixture).await?;
    expect(
        request(&actor, Method::GET, &nodes.a, "/users/me"),
        200,
        "OK",
    )
    .await?;
    let contest = nodes.contest("private", true, -60, 3600).await?;
    nodes.enroll(contest, id).await?;
    let rank = format!("/contests/{contest}/rank");
    set_redis_command(&mut redis, "-set").await?;
    let lease_failure = expect(
        request(&actor, Method::GET, &nodes.b, &rank),
        503,
        "SERVICE_UNAVAILABLE",
    )
    .await;
    set_redis_command(&mut redis, "+set").await?;
    lease_failure?;
    expect(request(&actor, Method::GET, &nodes.a, &rank), 200, "OK").await?;
    set_redis_command(&mut redis, "-get").await?;
    let result = expect(
        request(&actor, Method::GET, &nodes.b, "/issues"),
        503,
        "SERVICE_UNAVAILABLE",
    )
    .await;
    set_redis_command(&mut redis, "+get").await?;
    result?;
    expect(
        request(&actor, Method::GET, &nodes.b, "/users/me"),
        200,
        "OK",
    )
    .await?;
    Ok(())
}

async fn set_redis_command(
    redis: &mut redis::aio::MultiplexedConnection,
    rule: &str,
) -> TestResult {
    redis::cmd("ACL")
        .arg("SETUSER")
        .arg("default")
        .arg(rule)
        .query_async::<()>(redis)
        .await?;
    Ok(())
}

#[test]
#[ignore = "requires disposable PostgreSQL and RabbitMQ plus an isolated Redis process"]
fn protected_authorization_loader_retries_an_elapsed_publication_only_once() -> TestResult {
    isolated::run_review(|fixture| Box::pin(crossed_publication(fixture)))
}

async fn crossed_publication(fixture: &mut isolated::Fixture) -> TestResult {
    let nodes = Nodes::start(fixture, 900).await?;
    let cache = CacheClient::new(
        redis::Client::open(fixture.redis_url.as_str())?
            .get_connection_manager()
            .await?,
    );
    let id = UserId::try_from(nodes.user("boundary_retry", &[]).await?)?;
    for always_elapsed in [false, true] {
        let policy = if always_elapsed {
            "test:second_elapsed"
        } else {
            "test:one_elapsed"
        };
        let calls = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&calls);
        let result = cache
            .get_or_load_authz(
                &nodes.db,
                AuthzCacheKey {
                    policy,
                    user: id,
                    resource: None,
                },
                vec![0, 0, 0],
                move |_, now, _, _| {
                    let attempt = count.fetch_add(1, Ordering::Relaxed) + 1;
                    Box::pin(async move {
                        let boundary = if always_elapsed || attempt == 1 {
                            tokio::time::sleep(Duration::from_millis(40)).await;
                            Some(now + 10)
                        } else {
                            None
                        };
                        Ok(AuthzEvaluation {
                            decision: attempt,
                            boundaries_ms: [boundary, None, None],
                        })
                    })
                },
            )
            .await;
        assert_eq!(calls.load(Ordering::Relaxed), 2);
        if always_elapsed {
            assert!(matches!(
                result,
                Err(AppError::Business {
                    code: ErrorCode::ServiceUnavailable,
                    ..
                })
            ));
            assert!(decision(fixture, &format!("authz:{policy}:{id}:"))
                .await
                .is_err());
        } else {
            assert_eq!(result?.0, 2);
            let envelope = decision(fixture, &format!("authz:{policy}:{id}:")).await?;
            assert_eq!(envelope.entry["value"], 2);
        }
    }
    Ok(())
}

#[derive(serde::Deserialize)]
struct DecisionEnvelope {
    published_at_ms: i64,
    valid_until_ms: i64,
    entry: Value,
}

async fn decision(fixture: &isolated::Fixture, tag_start: &str) -> TestResult<DecisionEnvelope> {
    let mut redis = isolated::redis_conn(fixture).await?;
    let mut cursor = 0;
    let mut values = Vec::new();
    loop {
        let (next, keys): (u64, Vec<String>) = redis::cmd("SCAN")
            .arg(cursor)
            .arg("MATCH")
            .arg(format!("rhenium:cache:v2:{{{tag_start}*}}:d"))
            .query_async(&mut redis)
            .await?;
        for key in keys {
            if let Some(raw) = redis::cmd("GET")
                .arg(key)
                .query_async::<Option<String>>(&mut redis)
                .await?
            {
                values.push(serde_json::from_str::<DecisionEnvelope>(&raw)?);
            }
        }
        if next == 0 {
            break;
        }
        cursor = next;
    }
    values
        .into_iter()
        .max_by_key(|envelope| envelope.published_at_ms)
        .ok_or_else(|| format!("no published authorization decision for {tag_start}").into())
}
