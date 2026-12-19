// Ignored black-box HTTP/MQ journeys against an isolated, real API process.
// Run only with dedicated E2E infrastructure; the offline gate uses --no-run.
use reqwest::{header, Client, StatusCode};
use rhenium_infra::mq::MqClient;
use serde_json::{json, Value};
use sqlx::{postgres::PgPoolOptions, AssertSqlSafe, PgPool};
use std::{
    env,
    net::{SocketAddr, TcpListener},
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::Duration,
};
use uuid::Uuid;
type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(8);
const STARTUP_TIMEOUT: Duration = Duration::from_secs(45);
const ADMIN_USERNAME: &str = "e2e_sysadmin";
const ADMIN_PASSWORD: &str = "E2e-bootstrap-Password-42!";
const STUDENT_USERNAME: &str = "e2e_student";
const STUDENT_PASSWORD: &str = "E2e-student-Password-42!";

#[path = "cache_block1/acceptance.rs"]
mod acceptance;
#[path = "cache_block1/api_fault_drills.rs"]
mod api_fault_drills;
#[path = "cache_block1/audit_regressions.rs"]
mod audit_regressions;
#[path = "cache_block1/common.rs"]
mod common;
#[path = "cache_block1/cutover_drills.rs"]
mod cutover_drills;
#[path = "cache_block1/fault_drills.rs"]
mod fault_drills;
#[path = "cache_block1/review_regressions.rs"]
mod review_regressions;
#[path = "cache_block1/support.rs"]
mod support;
use common::*;
use support::Fixture;

#[cfg(unix)]
fn write_probe(path: &std::path::Path, body: &str) -> TestResult {
    use std::{fs, os::unix::fs::PermissionsExt};
    fs::write(path, format!("#!/bin/sh\n{body}"))?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    Ok(())
}

fn strip_ansi_csi(mut text: &str) -> String {
    let mut plain = String::new();
    while let Some((prefix, tail)) = text.split_once("\x1b[") {
        plain.push_str(prefix);
        let Some(end) = tail.find(|ch: char| ('@'..='~').contains(&ch)) else {
            return plain;
        };
        text = &tail[end + 1..];
    }
    plain.push_str(text);
    plain
}

#[test]
#[ignore = "requires dedicated PostgreSQL, Redis, and RabbitMQ fixtures"]
fn two_api_processes_revoke_old_sessions_and_allow_fresh_login() -> TestResult {
    support::run_review(|fixture| Box::pin(run_two_process_session_epoch_journey(fixture)))
}

#[test]
#[ignore = "requires dedicated PostgreSQL, Redis, and RabbitMQ fixtures"]
fn two_processes_coalesce_200_same_key_cache_loads() -> TestResult {
    support::run_review(|fixture| Box::pin(run_two_process_cache_coalescing(fixture)))
}

#[test]
#[ignore = "requires dedicated PostgreSQL, Redis, and RabbitMQ fixtures"]
fn two_api_processes_coalesce_200_language_catalog_requests() -> TestResult {
    support::run_review(|fixture| Box::pin(run_two_api_process_cache_journey(fixture)))
}

async fn run_two_api_process_cache_journey(fixture: &mut Fixture) -> TestResult {
    let log_a = fixture.data_dir.join("cache-api-a.log");
    let log_b = fixture.data_dir.join("cache-api-b.log");
    fixture.start_api_with_log(false, &log_a)?;
    fixture.wait_until_healthy().await?;
    let second_base = spawn_node(fixture, &log_b, &[]).await?;

    let admin = authenticated_client(
        login(
            &fixture.client,
            &fixture.base_url,
            ADMIN_USERNAME,
            ADMIN_PASSWORD,
        )
        .await?,
    )
    .await?;
    audit_regressions::request_same_cache_on_two_nodes(
        &admin,
        &second_base,
        fixture,
        "/api/languages",
    )
    .await?;

    let loader_calls = business_loader_log_count(&log_a, &log_b, "languages_global_")?;
    assert_eq!(
        loader_calls, 1,
        "cache miss must execute one business loader"
    );
    fixture.stop_api_with_sigterm().await?;
    Ok(())
}

async fn run_two_process_cache_coalescing(fixture: &mut Fixture) -> TestResult {
    let id = Uuid::new_v4().simple().to_string();
    let tag = format!("block1_coalesce_{id}_e1");
    let counter_key = format!("rhenium:cache:v2:test-loader-count:{id}");
    let metric_paths = [
        fixture.data_dir.join("cache-loader-a"),
        fixture.data_dir.join("cache-loader-b"),
    ];
    for metrics_path in &metric_paths {
        fixture.cache_children.push(
            tokio::process::Command::new(std::env::current_exe()?)
                .arg("--exact")
                .arg("common::cache_coalescing_child_process")
                .arg("--ignored")
                .arg("--nocapture")
                .env("RHENIUM_CACHE_BLOCK1_REDIS_URL", &fixture.redis_url)
                .env("RHENIUM_CACHE_BLOCK1_TAG", &tag)
                .env("RHENIUM_CACHE_BLOCK1_COUNTER_KEY", &counter_key)
                .env("RHENIUM_CACHE_BLOCK1_METRICS_PATH", metrics_path)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()?,
        );
    }
    for child in &mut fixture.cache_children {
        let status = match tokio::time::timeout(REQUEST_TIMEOUT, child.wait()).await {
            Ok(status) => status?,
            Err(error) => {
                let _ = child.kill().await;
                return Err(error.into());
            }
        };
        assert!(
            status.success(),
            "cache coalescing child failed with {status}"
        );
    }
    let loader_calls: u64 = metric_paths
        .iter()
        .map(std::fs::read_to_string)
        .collect::<Result<Vec<_>, _>>()?
        .iter()
        .map(|value| value.parse::<u64>())
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .sum();
    assert_eq!(loader_calls, 1, "two processes ran more than one loader");
    fixture.cache_children.clear();

    let client = redis::Client::open(fixture.redis_url.as_str())?;
    let mut connection = client.get_multiplexed_async_connection().await?;
    let actual_calls: i64 = redis::cmd("GET")
        .arg(&counter_key)
        .query_async(&mut connection)
        .await?;
    assert_eq!(actual_calls, 1);
    let _: i64 = redis::cmd("DEL")
        .arg(&counter_key)
        .arg(format!("rhenium:cache:v2:{{{tag}}}:d"))
        .arg(format!("rhenium:cache:v2:{{{tag}}}:l"))
        .query_async(&mut connection)
        .await?;
    Ok(())
}

async fn run_two_process_session_epoch_journey(fixture: &mut Fixture) -> TestResult {
    fixture.start_api(false)?;
    fixture.wait_until_healthy().await?;
    let log_b = fixture.data_dir.join("session-api-b.log");
    let second_base = spawn_node(fixture, &log_b, &[]).await?;

    let admin = authenticated_client(
        login(
            &fixture.client,
            &fixture.base_url,
            ADMIN_USERNAME,
            ADMIN_PASSWORD,
        )
        .await?,
    )
    .await?;
    let created = envelope(
        admin
            .post(format!("{}/api/admin/users", fixture.base_url))
            .json(&json!({
                "username": "cache_epoch_user",
                "password": "Cache-epoch-User-42!",
                "nickname": "Epoch User"
            })),
        StatusCode::CREATED,
    )
    .await?;
    let user_id = required_id(&created)?;
    let unrelated = envelope(
        admin
            .post(format!("{}/api/admin/users", fixture.base_url))
            .json(&json!({
                "username": "cache_epoch_other",
                "password": "Cache-epoch-Other-42!",
                "nickname": "Other User"
            })),
        StatusCode::CREATED,
    )
    .await?;
    let initial_user_login = login(
        &fixture.client,
        &fixture.base_url,
        "cache_epoch_user",
        "Cache-epoch-User-42!",
    )
    .await?;
    let stale_cookie = initial_user_login
        .headers()
        .get(header::SET_COOKIE)
        .ok_or("login omitted session cookie")?
        .to_str()?
        .split(';')
        .next()
        .ok_or("login session cookie was empty")?
        .to_owned();
    let user_client = authenticated_client(initial_user_login).await?;
    let unrelated_client = authenticated_client(
        login(
            &fixture.client,
            &fixture.base_url,
            "cache_epoch_other",
            "Cache-epoch-Other-42!",
        )
        .await?,
    )
    .await?;
    assert_eq!(
        user_client
            .get(format!("{second_base}/api/users/me"))
            .send()
            .await?
            .status(),
        StatusCode::OK
    );

    let roles = get(&admin, fixture, "/api/admin/roles").await?;
    let user_role_id = roles["data"]
        .as_array()
        .and_then(|roles| {
            roles
                .iter()
                .find(|role| role["code"] == "user")
                .and_then(|role| role["id"].as_i64())
        })
        .ok_or("seeded user role id was absent")?;
    envelope(
        admin
            .put(format!(
                "{}/api/admin/users/{user_id}/roles",
                fixture.base_url
            ))
            .json(&json!({"role_ids": [user_role_id]})),
        StatusCode::OK,
    )
    .await?;
    assert_eq!(
        user_client
            .get(format!("{second_base}/api/users/me"))
            .send()
            .await?
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        unrelated_client
            .get(format!("{second_base}/api/users/me"))
            .send()
            .await?
            .status(),
        StatusCode::OK
    );
    let relogged = authenticated_client(
        login(
            &fixture.client,
            &fixture.base_url,
            "cache_epoch_user",
            "Cache-epoch-User-42!",
        )
        .await?,
    )
    .await?;
    assert_eq!(
        relogged
            .get(format!("{second_base}/api/users/me"))
            .send()
            .await?
            .status(),
        StatusCode::OK
    );

    fixture.flush_redis().await?;
    let after_flush = authenticated_client(
        login(
            &fixture.client,
            &fixture.base_url,
            "cache_epoch_user",
            "Cache-epoch-User-42!",
        )
        .await?,
    )
    .await?;
    assert_eq!(
        after_flush
            .get(format!("{second_base}/api/users/me"))
            .send()
            .await?
            .status(),
        StatusCode::OK
    );
    let stale_client = client_with_cookie(&stale_cookie)?;
    assert_eq!(
        stale_client
            .get(format!("{second_base}/api/users/me"))
            .send()
            .await?
            .status(),
        StatusCode::UNAUTHORIZED
    );

    let database = PgPoolOptions::new()
        .max_connections(2)
        .acquire_timeout(REQUEST_TIMEOUT)
        .connect(&fixture.database_url)
        .await?;
    let epoch: i64 = sqlx::query_scalar(
        "SELECT version FROM cache_epoch WHERE scope='user_session' AND entity_id=$1",
    )
    .bind(user_id)
    .fetch_one(&database)
    .await?;
    let outbox_rows: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM session_revocation_outbox WHERE user_id=$1")
            .bind(user_id)
            .fetch_one(&database)
            .await?;
    assert_eq!(epoch, 1);
    assert_eq!(outbox_rows, 0);
    let unrelated_id = required_id(&unrelated)?;
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT COALESCE((SELECT version FROM cache_epoch WHERE scope='user_session' AND entity_id=$1), 0)",
        )
        .bind(unrelated_id)
        .fetch_one(&database)
        .await?,
        0
    );
    database.close().await;
    fixture.stop_api_with_sigterm().await?;
    Ok(())
}

#[test]
#[ignore = "requires disposable PostgreSQL and RabbitMQ, redis-server and psql"]
fn problem_title_and_sysadmin_changes_clean_old_rank_keys_with_constant_query_counts() -> TestResult
{
    support::run_review(|fixture| Box::pin(check_rank_invalidation_batches(fixture)))
}

async fn check_rank_invalidation_batches(f: &mut Fixture) -> TestResult {
    use review_regressions::{admin, create_user, database};
    use rhenium_infra::{cache::RedisKey, db::load_cache_epochs};
    f.start_api(false)?;
    f.wait_until_healthy().await?;
    let admin = admin(f).await?;
    let users = [
        create_user(f, &admin, "rank_batch_first").await?,
        create_user(f, &admin, "rank_batch_second").await?,
    ];
    let log = f.data_dir.join("rank-batch-sql.log");
    let node = spawn_node(f, &log, &[("RUST_LOG", "info,sqlx::query=debug")]).await?;
    let db = database(f).await?;
    let mut redis = support::redis_conn(f).await?;
    let problem: i64 = sqlx::query_scalar(
        "INSERT INTO problem(title,visibility) VALUES ('Rank seed',2) RETURNING id",
    )
    .fetch_one(&db)
    .await?;
    let lang: i64 = sqlx::query_scalar("SELECT min(id) FROM language WHERE is_enabled")
        .fetch_one(&db)
        .await?;
    let role: i64 = sqlx::query_scalar("SELECT id FROM role WHERE code='sysadmin'")
        .fetch_one(&db)
        .await?;
    let problem_url = format!("{node}/api/admin/problems/{problem}");
    let response = admin
        .put(format!("{node}/api/admin/users/999999/roles"))
        .json(&json!({"role_ids":[role]}))
        .send()
        .await?;
    review_regressions::assert_error(response, StatusCode::NOT_FOUND, "USER_NOT_FOUND").await?;
    let mut totals = Vec::new();
    for (index, (added, user)) in [1, 99].into_iter().zip(users).enumerate() {
        sqlx::query("WITH added AS (
            INSERT INTO contest(creator_id,title,start_time,end_time)
            SELECT 1,'Batch rank ' || x,NOW(),NOW()+INTERVAL '1 hour' FROM generate_series(1,$1) x RETURNING id
        ) INSERT INTO contest_problem(contest_id,problem_id,display_seq) SELECT id,$2,0 FROM added")
            .bind(added).bind(problem).execute(&db).await?;
        let contests: Vec<i64> = sqlx::query_scalar("SELECT id FROM contest ORDER BY id")
            .fetch_all(&db)
            .await?;
        assert_eq!(contests.len(), if index == 0 { 1 } else { 100 });
        let scopes: Vec<_> = contests.iter().map(|id| ("contest_rank", *id)).collect();
        let before = load_cache_epochs(&db, &scopes).await?;
        let sysadmin_epoch = 1 + index;
        let keys = |versions: &[i64]| {
            contests
                .iter()
                .zip(versions)
                .map(|(id, version)| {
                    RedisKey::CacheV2Data(&format!("contest_rank_{id}_e{version}_{sysadmin_epoch}"))
                        .as_key()
                })
                .collect::<Vec<_>>()
        };
        let mut body = json!({"title":format!("Renamed {index}"),"examples":[],"visibility":1,"judge_mode":"default",
            "time_limit_ms":1000,"memory_limit_mb":512,"stack_limit_mb":128,"remove_end_blank":true,
            "code_share":false,"open_case_result":false,"language_ids":[lang],"tag_ids":[]});
        let old = keys(&before);
        support::seed_old_ranks(&mut redis, &old).await?;
        review_regressions::assert_error(
            admin.put(&problem_url).json(&body).send().await?,
            StatusCode::FORBIDDEN,
            "PROBLEM_LOCKED_BY_ACTIVE_CONTEST",
        )
        .await?;
        assert_eq!(load_cache_epochs(&db, &scopes).await?, before);
        assert_eq!(support::count_old_ranks(&mut redis, &old).await?, old.len());

        body["visibility"] = json!(2);
        let rename_trace = Uuid::new_v4().to_string();
        envelope(
            admin
                .put(&problem_url)
                .header("x-request-id", &rename_trace)
                .json(&body),
            StatusCode::OK,
        )
        .await?;
        let after = load_cache_epochs(&db, &scopes).await?;
        assert_eq!(
            after,
            before.iter().map(|value| value + 1).collect::<Vec<_>>()
        );
        assert_eq!(support::count_old_ranks(&mut redis, &old).await?, 0);
        let old = keys(&after);
        support::seed_old_ranks(&mut redis, &old).await?;
        let role_trace = Uuid::new_v4().to_string();
        envelope(
            admin
                .put(format!("{node}/api/admin/users/{user}/roles"))
                .header("x-request-id", &role_trace)
                .json(&json!({"role_ids":[role]})),
            StatusCode::OK,
        )
        .await?;
        assert_eq!(support::count_old_ranks(&mut redis, &old).await?, 0);

        let logs = strip_ansi_csi(&std::fs::read_to_string(&log)?);
        let traces = [rename_trace, role_trace];
        let counts = traces.map(|trace| {
            logs.lines()
                .filter(|line| line.contains("sqlx::query:") && line.contains(&trace))
                .count()
        });
        assert!(
            counts.into_iter().all(|count| count > 0),
            "request SQL evidence is missing"
        );
        totals.push(counts);
    }
    assert_eq!(
        totals[0], totals[1],
        "PostgreSQL queries for one vs one hundred contests"
    );
    Ok(())
}
