use super::{isolated, support::*, *};
use std::{sync::Arc, time::Instant};

#[test]
#[ignore = "requires disposable infrastructure and two independent API processes"]
fn two_nodes_coalesce_200_requests_for_the_same_principal_and_contest() -> TestResult {
    isolated::run_review(|fixture| Box::pin(rank_concurrency(fixture, false)))
}

#[test]
#[ignore = "requires disposable infrastructure and two independent API processes"]
fn two_nodes_share_rank_build_across_200_distinct_enrolled_users() -> TestResult {
    isolated::run_review(|fixture| Box::pin(rank_concurrency(fixture, true)))
}

async fn rank_concurrency(fixture: &mut isolated::Fixture, distinct: bool) -> TestResult {
    let nodes = Nodes::start(fixture, 900).await?;
    let store = session_store(fixture).await?;
    let contest = nodes.contest("private", true, -60, 3600).await?;
    let principal_count = if distinct { 200 } else { 1 };
    let users: Vec<i64> = sqlx::query_scalar(
        "INSERT INTO user_account(username,password_hash,nickname,password_initialized)
         SELECT 'rank_'||n,'unused','Rank fixture '||n,true
         FROM generate_series(1,$1::int) AS n RETURNING id",
    )
    .bind(principal_count)
    .fetch_all(&nodes.db)
    .await?;
    sqlx::query("INSERT INTO contest_user(contest_id,user_id) SELECT $1,unnest($2::bigint[])")
        .bind(contest)
        .bind(&users)
        .execute(&nodes.db)
        .await?;
    let mut tokens = Vec::with_capacity(users.len());
    for id in users {
        tokens.push(token(&store, id).await?);
    }
    let start = Arc::new(tokio::sync::Barrier::new(201));
    let mut calls = tokio::task::JoinSet::new();
    for i in 0..200 {
        let base = if i % 2 == 0 { &nodes.a } else { &nodes.b };
        let url = format!("{base}/api/contests/{contest}/rank");
        let client = fixture.client.clone();
        let token = tokens[i % tokens.len()].clone();
        let start = Arc::clone(&start);
        calls.spawn(async move {
            start.wait().await;
            let began = Instant::now();
            let response = client.get(url).bearer_auth(token).send().await?;
            let status = response.status();
            let body = response.bytes().await?;
            Ok::<_, reqwest::Error>((began.elapsed(), status, body))
        });
    }
    start.wait().await;
    let mut latencies = Vec::with_capacity(200);
    let mut failures = 0;
    while let Some(result) = calls.join_next().await {
        let (elapsed, status, body) = result??;
        let body: Value = serde_json::from_slice(&body)?;
        if status != StatusCode::OK || body["code"] != "OK" {
            failures += 1;
        }
        latencies.push(elapsed);
    }
    let logs = nodes.logs()?;
    let count = |field: &str, tag: &str| {
        logs.lines()
            .filter(|line| line.contains(field) && line.contains(tag))
            .count()
    };
    let entry = count("entry_authz_loader_calls", "authz:auth:active:");
    let resource = count("resource_authz_loader_calls", "authz:contest:content_read:");
    let business = count("business_loader_calls", "contest_rank_");
    let timeouts = count("pool_acquire_timeouts", "");
    let epochs = count("authoritative_epoch_queries", "");
    let lock_waits = count("lock_waits", "");
    let lock_timeouts = count("lock_timeouts", "");
    let renew_failures = count("renew_failures", "");
    let stale_publish_rejections = count("stale_publish_rejections", "");
    latencies.sort_unstable();
    let (p95, p99) = (latencies[189], latencies[197]);
    eprintln!(
        "{}",
        json!({
            "entry_authz_loader_calls":entry, "resource_authz_loader_calls":resource,
            "business_loader_calls":business, "pool_acquire_timeouts":timeouts,
            "authoritative_epoch_queries":epochs, "lock_waits":lock_waits, "lock_timeouts":lock_timeouts,
            "renew_failures":renew_failures, "stale_publish_rejections":stale_publish_rejections,
            "p95_ms":p95.as_millis(), "p99_ms":p99.as_millis(), "errors":failures
        })
    );
    assert_eq!(latencies.len(), 200);
    assert_eq!(failures, 0);
    assert_eq!(timeouts, 0);
    assert_eq!(business, 1);
    if distinct {
        assert!((1..=200).contains(&entry));
        assert!((1..=200).contains(&resource));
        assert!(p95 <= Duration::from_millis(500));
        assert!(p99 <= Duration::from_millis(1500));
    } else {
        assert_eq!(entry, 1);
        assert_eq!(resource, 1);
        assert_eq!(lock_timeouts, 0);
        assert_eq!(renew_failures, 0);
        assert_eq!(stale_publish_rejections, 0);
        let actor = client_for(&tokens[0])?;
        assert_hot_rank(&nodes, &actor, contest).await?;
    }
    Ok(())
}

async fn assert_hot_rank(nodes: &Nodes, actor: &Client, contest: i64) -> TestResult {
    for (base, log) in [(&nodes.a, &nodes.log_a), (&nodes.b, &nodes.log_b)] {
        let before = std::fs::read_to_string(log)?;
        for _ in 0..10 {
            expect(
                actor.get(format!("{base}/api/contests/{contest}/rank")),
                200,
                "OK",
            )
            .await?;
        }
        let after = std::fs::read_to_string(log)?;
        let interval = after
            .strip_prefix(&before)
            .ok_or("API log changed before hot interval")?;
        let count = |field: &str, filter: &dyn Fn(&str) -> bool| {
            interval
                .lines()
                .filter(|line| line.contains(field))
                .filter_map(cache_tag)
                .filter(|tag| filter(tag))
                .count()
        };
        let rank = format!("contest_rank_{contest}");
        let entry_loads = count("entry_authz_loader_calls", &|tag| {
            tag.starts_with("authz:auth:active:")
        });
        let resource_loads = count("resource_authz_loader_calls", &|tag| {
            tag.starts_with("authz:contest:content_read:")
        });
        let rank_loads = count("business_loader_calls", &|tag| {
            tag.starts_with(&format!("{rank}_e"))
        });
        let pre_reads =
            |tag_to_match| count("authoritative_epoch_queries", &|tag| tag == tag_to_match);
        let entry_reads = pre_reads("auth:active");
        let resource_reads = pre_reads("contest:content_read");
        let rank_reads = pre_reads(&rank);
        eprintln!(
            "{}",
            json!({
                "interval": "hot", "node": base, "requests": 10,
                "entry_authz_loader_calls": entry_loads, "resource_authz_loader_calls": resource_loads,
                "contest_rank_loader_calls": rank_loads, "entry_epoch_pre_reads": entry_reads,
                "resource_epoch_pre_reads": resource_reads, "contest_rank_epoch_pre_reads": rank_reads
            })
        );
        assert_eq!([entry_loads, resource_loads, rank_loads], [0; 3]);
        assert_eq!([entry_reads, resource_reads, rank_reads], [10; 3]);
    }
    Ok(())
}

fn cache_tag(line: &str) -> Option<&str> {
    line.split_ascii_whitespace()
        .find_map(|value| value.strip_prefix("cache_tag="))
        .map(|tag| tag.trim_matches('"'))
}
