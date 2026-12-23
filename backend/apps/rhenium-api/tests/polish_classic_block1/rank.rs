use redis::AsyncCommands;
use reqwest::Client;
use rhenium_core::{InternalJudgeResult, JudgeResultState, JudgeStatus, SubmissionId, UtcDateTime};
use rhenium_infra::{
    cache::{Block1CacheFamily, RedisKey},
    db::load_cache_epochs,
    mq::{topology, MqConfig},
};
use serde_json::{json, Value};
use std::time::Duration;
use tokio::task::JoinSet;

use super::{
    fixture::{assert_loaders, data, prewarm, Fixture, Node, TestResult, USER},
    projections::Seed,
};

pub(super) async fn check(
    fixture: &Fixture,
    client: &Client,
    nodes: [&Node; 2],
    seed: &Seed,
) -> TestResult {
    let epochs = load_cache_epochs(
        &fixture.db,
        &[("contest_rank", seed.contest), ("sysadmin_members", 0)],
    )
    .await?;
    let prefix = format!(
        "{}_{}_",
        Block1CacheFamily::ContestRank.tag_prefix(),
        seed.contest
    );
    let tuple = format!("e{}_{}", epochs[0], epochs[1]);
    let tag = format!("{prefix}{tuple}");
    let rank_path = format!("{}/rank", seed.contest_path());
    let rank = |node: &Node| data(client.get(format!("{}{rank_path}", node.base)));
    let mut redis = fixture.redis_conn().await?;
    let published_at_ms =
        i64::try_from(UtcDateTime::now().into_inner().unix_timestamp_nanos() / 1_000_000)?;
    prewarm(&mut redis, &tag, json!({
        "schema_ver":1, "epoch_tuple":tuple, "published_at_ms":published_at_ms,
        "valid_until_ms":published_at_ms + 5000,
        "entry":{"kind":"found","value":{"problems":[],"rows":[{
            "user_id":seed.user, "solved_count":0, "total_penalty_mins":0, "last_ac_at":null,"problems":[]
        }]}}
    })).await?;

    let mq = MqConfig {
        amqp_url: fixture.amqp_url.clone(),
        consumer_prefetch: 16,
    }
    .connect()
    .await?;
    let mut judging = Vec::new();
    for offset in 0..12 {
        judging.push(
            seed.contest_submission(fixture, seed.problems[1], JudgeStatus::Pending, 5 + offset)
                .await?,
        );
    }

    let first = rank(nodes[0]).await?;
    let row = &first["rows"][0];
    assert_eq!(row["user_id"], seed.user);
    assert_eq!(row["username"], USER);
    assert_eq!(row["nickname"], "Classic nickname");
    assert_eq!(row["solved_count"], 1);
    assert_eq!(row["total_penalty_mins"], 10);
    assert_eq!(row["problems"][0]["wrong_tries"], 0);
    assert_eq!(row["problems"][0]["solved_time_mins"], 10);
    assert_eq!(
        row["problems"][0]["solved_submission_id"],
        seed.original_ac.get()
    );
    assert_eq!(row["problems"][0]["is_first_blood"], true);
    let expires_at = timestamp(&first, "cache_expires_at")?;
    let cached_at = timestamp(&first, "cached_at")?;
    assert_eq!(expires_at - cached_at, time::Duration::seconds(5));
    let key = RedisKey::CacheV2Data(&tag).as_key();
    let cached: String = redis.get(&key).await?;
    let cache_envelope: Value = serde_json::from_str(&cached)?;
    assert_eq!(
        cache_envelope["valid_until_ms"],
        i64::try_from(expires_at.unix_timestamp_nanos() / 1_000_000)?
    );

    let mut requests = JoinSet::new();
    for index in 0..200 {
        let client = client.clone();
        let path = format!("{}{rank_path}", nodes[index % 2].base);
        requests.spawn(async move {
            tokio::time::sleep(Duration::from_millis((index as u64 % 8) * 35)).await;
            data(client.get(path))
                .await
                .map_err(|error| error.to_string())
        });
    }
    for (index, &submit_id) in judging.iter().enumerate() {
        tokio::time::sleep(Duration::from_millis(12)).await;
        mq.publish_json(topology::JUDGE_RESULT_QUEUE, &result(submit_id, index))
            .await?;
    }
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let completed: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM submission WHERE id=ANY($1) AND status NOT IN (5,6,7)",
            )
            .bind(&judging)
            .fetch_one(&fixture.db)
            .await?;
            if completed == i64::try_from(judging.len())? {
                return Ok::<(), Box<dyn std::error::Error>>(());
            }
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    })
    .await??;
    let mut served = 0;
    while let Some(response) = requests.join_next().await {
        let value = response??;
        assert_eq!(value["cached_at"], first["cached_at"]);
        assert_eq!(value["cache_expires_at"], first["cache_expires_at"]);
        assert_eq!(value["rows"], first["rows"]);
        served += 1;
    }
    assert_eq!(served, 200);
    assert!(UtcDateTime::now().into_inner() < expires_at);
    assert_loaders(&nodes, &prefix, 1).await?;
    eprintln!(
        "200 requests reused one snapshot while {} terminal results committed",
        judging.len()
    );

    sleep_until(expires_at).await?;
    let (fresh_a, fresh_b) = tokio::try_join!(rank(nodes[0]), rank(nodes[1]))?;
    assert_eq!(fresh_a["cached_at"], fresh_b["cached_at"]);
    assert_ne!(fresh_a["cached_at"], first["cached_at"]);
    assert_eq!(fresh_a["rows"][0]["solved_count"], 2);
    assert_eq!(fresh_a["rows"][0]["total_penalty_mins"], 35);
    assert_loaders(&nodes, &prefix, 2).await?;
    let rejudged = data(
        client
            .post(format!("{}/api/admin/rejudge", nodes[0].base))
            .json(&json!({
                "scope":"submission", "submit_id":judging[0]
            })),
    )
    .await?;
    assert_eq!(rejudged["total_count"], 1);
    assert_eq!(rejudged["failed_count"], 0);
    let reset = rank(nodes[1]).await?;
    assert_eq!(reset["rows"][0]["solved_count"], 1);
    assert_ne!(reset["cached_at"], fresh_a["cached_at"]);
    assert!(timestamp(&reset, "server_time")? < timestamp(&fresh_a, "cache_expires_at")?);
    assert_loaders(&nodes, &prefix, 3).await?;

    let bypass = fixture.start_node("bypass", false).await?;
    let unshared = rank(&bypass).await?;
    for name in ["cached_at", "cache_expires_at"] {
        assert_eq!(unshared[name], unshared["server_time"]);
    }
    let again = rank(&bypass).await?;
    assert_eq!(again["cache_expires_at"], again["server_time"]);
    assert_loaders(&[&bypass], &prefix, 2).await?;
    bypass.stop().await
}

fn result(submit_id: SubmissionId, index: usize) -> InternalJudgeResult {
    InternalJudgeResult {
        submit_id,
        problem_judge_version: 1,
        submission_judge_version: 1,
        state: JudgeResultState::Finished,
        status: if index == 0 {
            JudgeStatus::Accepted
        } else {
            JudgeStatus::WrongAnswer
        },
        completed_cases: None,
        passed_cases: None,
        total_cases: None,
        time_ms: Some(5),
        memory_kb: Some(32),
        judger_node: None,
        error_message: None,
        compile_output: None,
        updated_at: UtcDateTime::now().unix_timestamp(),
        cases: Vec::new(),
    }
}

fn timestamp(value: &Value, key: &str) -> TestResult<time::OffsetDateTime> {
    Ok(time::OffsetDateTime::parse(
        value[key].as_str().ok_or("missing response timestamp")?,
        &time::format_description::well_known::Rfc3339,
    )?)
}

pub(super) async fn sleep_until(at: time::OffsetDateTime) -> TestResult {
    let wait = at - UtcDateTime::now().into_inner();
    if wait.is_positive() {
        tokio::time::sleep(Duration::try_from(wait)?).await;
    }
    while UtcDateTime::now().into_inner() < at {
        tokio::task::yield_now().await;
    }
    Ok(())
}
