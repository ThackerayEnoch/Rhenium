// Run the ignored journeys against dedicated E2E PostgreSQL and RabbitMQ services.
// Each journey creates its own database, RabbitMQ vhost, Redis server and API directories.
use reqwest::{header, Client, StatusCode};
use rhenium_infra::mq::MqClient;
use serde_json::{json, Value};
use sqlx::{postgres::PgPoolOptions, AssertSqlSafe, PgPool};
use std::{
    env,
    net::TcpListener,
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::Duration,
};
use uuid::Uuid;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const STARTUP_TIMEOUT: Duration = Duration::from_secs(45);
const ADMIN_USERNAME: &str = "cache_block3_admin";
const ADMIN_PASSWORD: &str = "Block3-bootstrap-Password-42!";
const USER_PASSWORD: &str = "Block3-student-Password-42!";

#[path = "cache_block3/bypass.rs"]
mod bypass;
#[path = "cache_block3/catalog.rs"]
mod catalog;
#[path = "cache_block3/http.rs"]
mod http;
#[path = "cache_block3/judge.rs"]
mod judge;
#[path = "cache_block3/monitor.rs"]
mod monitor;
#[path = "cache_block3/support.rs"]
mod support;

use http::*;
use support::{assert_loaders, Fixture, Node};

#[test]
#[ignore = "requires dedicated PostgreSQL and RabbitMQ, psql and redis-server"]
fn catalog_caches_share_static_data_and_refresh_across_api_processes() -> TestResult {
    support::run_review(|fixture| Box::pin(catalog::run(fixture)))
}

#[test]
#[ignore = "requires dedicated PostgreSQL and RabbitMQ, psql and redis-server"]
fn judge_caches_follow_transactional_versions_and_contest_limits() -> TestResult {
    support::run_review(|fixture| Box::pin(judge::run(fixture)))
}

#[test]
#[ignore = "requires dedicated PostgreSQL and RabbitMQ, psql and redis-server"]
fn monitor_shares_one_day_aggregate_and_probes_judgers_per_process() -> TestResult {
    support::run_review(|fixture| Box::pin(monitor::run(fixture)))
}

#[test]
#[ignore = "requires dedicated PostgreSQL and RabbitMQ, psql and redis-server"]
fn bypass_reads_all_nine_families_from_authoritative_sources() -> TestResult {
    support::run_review(|fixture| Box::pin(bypass::run(fixture)))
}

async fn admin(fixture: &Fixture, node: &Node) -> TestResult<Client> {
    authenticated_client(login(&fixture.client, &node.base, ADMIN_USERNAME, ADMIN_PASSWORD).await?)
        .await
}

async fn student(fixture: &Fixture, node: &Node, username: &str) -> TestResult<(i64, Client)> {
    let created = send(
        &fixture.client,
        reqwest::Method::POST,
        &node.base,
        "/api/auth/register",
        json!({"username": username, "password": USER_PASSWORD, "nickname": username}),
        StatusCode::CREATED,
    )
    .await?;
    let client =
        authenticated_client(login(&fixture.client, &node.base, username, USER_PASSWORD).await?)
            .await?;
    Ok((required_id(&created)?, client))
}

async fn burst<F>(count: usize, mut requests: impl FnMut(usize) -> F) -> TestResult<Vec<Value>>
where
    F: std::future::Future<Output = TestResult<Value>> + 'static,
{
    tokio::task::LocalSet::new()
        .run_until(async {
            let start = std::rc::Rc::new(tokio::sync::Barrier::new(count));
            let mut pending = tokio::task::JoinSet::new();
            for n in 0..count {
                let start = start.clone();
                let request = requests(n);
                pending.spawn_local(async move {
                    start.wait().await;
                    let started = std::time::Instant::now();
                    (request.await, started.elapsed())
                });
            }
            let mut values = Vec::with_capacity(count);
            let mut latencies = Vec::with_capacity(count);
            while let Some(result) = pending.join_next().await {
                let (value, elapsed) = result?;
                values.push(value?);
                latencies.push(elapsed);
            }
            latencies.sort_unstable();
            eprintln!(
                "requests={count} p95={:?} p99={:?}",
                latencies[(count * 95).div_ceil(100) - 1],
                latencies[(count * 99).div_ceil(100) - 1],
            );
            Ok(values)
        })
        .await
}
