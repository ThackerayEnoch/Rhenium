use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant},
};

use rhenium_core::SubmissionId;
use serde_json::json;

use super::fixture::{
    amqp::{Fault, Proxy},
    decode, Fixture, TestResult,
};

#[tokio::test]
#[ignore = "requires disposable BLOCK1A_{PG,REDIS,AMQP}_URL resources and BLOCK1A_API_BIN"]
async fn blocked_first_channel_and_init_do_not_block_other_channels_or_single_publish() -> TestResult
{
    tokio::time::timeout(Duration::from_secs(45), isolation()).await?
}

async fn isolation() -> TestResult {
    let proxy = Proxy::start(Fault::Hold {
        worker: Some(0),
        after: 0,
    })
    .await?;
    let fixture = Fixture::start(Some(&proxy.url)).await?;
    let contest = fixture.seed(321, 1024).await?;
    let request = fixture.request_rejudge(contest).await?;
    fixture
        .wait_until(async || {
            let streams = proxy.streams()?;
            Ok(streams.len() == 5
                && !streams[1].published.is_empty()
                && streams[1].confirmed == 0
                && streams[2..].iter().all(|stream| stream.confirmed > 0))
        })
        .await?;
    let (problem, language): (i64, i64) = sqlx::query_as(
        "SELECT problem_id,language_id FROM submission WHERE contest_id = $1 LIMIT 1",
    )
    .bind(contest)
    .fetch_one(&fixture.db)
    .await?;
    sqlx::query("INSERT INTO problem_language(problem_id,language_id) VALUES ($1,$2)")
        .bind(problem)
        .bind(language)
        .execute(&fixture.db)
        .await?;
    let (status, body) = decode(
        fixture
            .request(
                "/api/submissions",
                json!({
                    "problem_id": problem, "language_id": language, "code": "fixture single submit",
                }),
            )?
            .wait_with_output()
            .await?,
    )?;
    assert_eq!(status, 200, "{body}");
    let streams = proxy.streams()?;
    assert_eq!(streams[0].confirmed, 1);
    assert_eq!(streams[1].confirmed, 0);
    assert!(streams[1..]
        .iter()
        .all(|stream| !stream.published.is_empty()));
    proxy.release();
    let (status, response) = decode(request.wait_with_output().await?)?;
    assert_eq!(status, 200, "{response}");
    assert_eq!(response["data"]["failed_count"], 0);
    let expected: BTreeSet<_> = fixture
        .rows(contest)
        .await?
        .into_iter()
        .map(|row| row.0)
        .collect();
    let queued = drain(&fixture).await?;
    let submission: SubmissionId = serde_json::from_value(body["data"]["submit_id"].clone())?;
    assert!(queued.contains(&submission));
    assert_eq!(
        queued
            .into_iter()
            .filter(|id| *id != submission)
            .collect::<BTreeSet<_>>(),
        expected
    );
    eprintln!("first worker held without an Ack while three siblings and resident single publish confirmed; 321 rejudge IDs and one normal submission reconciled");
    drop(fixture);
    drop(proxy);

    let proxy = Proxy::start(Fault::HangInit { worker: 0 }).await?;
    let fixture = Fixture::start(Some(&proxy.url)).await?;
    let contest = fixture.seed(257, 1024).await?;
    let started = Instant::now();
    let request = fixture.request_rejudge(contest).await?;
    fixture
        .wait_until(async || {
            let streams = proxy.streams()?;
            Ok(streams.len() == 5 && streams[2..].iter().all(|stream| stream.confirmed > 0))
        })
        .await?;
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "siblings waited for init timeout"
    );
    assert!(!proxy.streams()?[1].closed);
    let (status, response) = decode(request.wait_with_output().await?)?;
    let elapsed = started.elapsed();
    assert_eq!(status, 200, "{response}");
    assert_eq!(response["data"]["failed_count"], 0);
    assert!(
        elapsed >= Duration::from_secs(5) && elapsed < Duration::from_secs(7),
        "{elapsed:?}"
    );
    assert!(proxy.streams()?[1].closed);
    assert_eq!(
        drain(&fixture).await?,
        fixture
            .rows(contest)
            .await?
            .into_iter()
            .map(|row| row.0)
            .collect()
    );
    eprintln!("healthy siblings published before the 5s confirm-select timeout; hung channel closed, 257 IDs reconciled in {elapsed:?}");
    Ok(())
}

#[tokio::test]
#[ignore = "requires disposable BLOCK1A_{PG,REDIS,AMQP}_URL resources and BLOCK1A_API_BIN"]
async fn channel_exhaustion_and_all_init_fail_with_per_id_accounting() -> TestResult {
    tokio::time::timeout(Duration::from_secs(60), async {
        exhaustion(129, 1).await?;
        exhaustion(321, 4).await?;
        exhaustion(129, 0).await?;
        Ok(())
    })
    .await?
}

async fn exhaustion(count: i32, initialized: usize) -> TestResult {
    let proxy = Proxy::start(Fault::Lose { initialized }).await?;
    let fixture = Fixture::start(Some(&proxy.url)).await?;
    let contest = fixture.seed(count, 1024).await?;
    let original = fixture.rows(contest).await?;
    let stale = original.last().ok_or("no fixture submissions")?.0;
    fixture
        .redis(&[
            "SET",
            &fixture.status_key(stale),
            &json!({
                "submit_id": stale, "submission_judge_version": 3, "status": 6, "updated_at": 1,
            })
            .to_string(),
        ])
        .await?;

    let started = Instant::now();
    let response = fixture.rejudge(contest).await?;
    let elapsed = started.elapsed();
    assert!(elapsed < Duration::from_secs(15), "{elapsed:?}");
    assert_eq!(response["data"]["total_count"], count);
    let streams = proxy.streams()?;
    let sent: BTreeSet<_> = streams
        .iter()
        .skip(1)
        .flat_map(|stream| stream.published.iter().copied())
        .collect();
    let mut confirmed = BTreeSet::new();
    for stream in streams
        .iter()
        .skip(1)
        .filter(|stream| !stream.published.is_empty())
    {
        assert!(stream.closed);
        assert_eq!(stream.published.len(), 64);
        assert!(stream.confirmed > 0);
        confirmed.extend(
            stream
                .published
                .iter()
                .take(usize::try_from(stream.confirmed)?)
                .copied(),
        );
    }
    assert_eq!(sent.len(), initialized * 64);
    assert_eq!(sent, drain(&fixture).await?);
    assert_eq!(confirmed.len(), initialized);
    let failed = i64::from(count) - i64::try_from(confirmed.len())? - 1;
    assert_eq!(response["data"]["failed_count"], failed);
    let records: BTreeMap<_, _> = fixture
        .error_records(failed)
        .await?
        .into_iter()
        .map(|record| {
            Ok((
                serde_json::from_value::<SubmissionId>(record["submit_id"].clone())?,
                record,
            ))
        })
        .collect::<TestResult<_>>()?;
    assert_eq!(records.len(), usize::try_from(failed)?);
    for (id, version, status) in fixture.rows(contest).await? {
        assert_eq!(version, 2);
        if id == stale || confirmed.contains(&id) {
            assert_eq!(status, 5, "{id}");
            assert!(!records.contains_key(&id));
            continue;
        }
        assert_eq!(status, 10, "{id}");
        let record = records.get(&id).ok_or("missing per-ID failure")?;
        let uncertain = sent.contains(&id);
        assert_eq!(record["delivery_uncertain"], uncertain, "{id}");
        assert_eq!(
            record["error_kind"],
            if uncertain { "Unconfirmed" } else { "NotSent" },
            "{id}"
        );
        assert_eq!(record["judge_version"], 2, "{id}");
    }
    eprintln!("{count} targets, {initialized} initialized channels: {} Ack, {} attempted Unconfirmed, {} waiting NotSent, one stale skipped, {elapsed:?}",
        confirmed.len(), sent.len() - confirmed.len(), usize::try_from(count)? - sent.len() - 1);
    Ok(())
}

#[tokio::test]
#[ignore = "requires disposable BLOCK1A_{PG,REDIS,AMQP}_URL resources and BLOCK1A_API_BIN"]
async fn disconnect_in_first_chunk_and_mid_batch() -> TestResult {
    tokio::time::timeout(Duration::from_secs(60), async {
        disconnect(0).await?;
        disconnect(64).await?;
        Ok(())
    })
    .await?
}

async fn disconnect(after: u64) -> TestResult {
    let proxy = Proxy::start(Fault::Hold {
        worker: None,
        after,
    })
    .await?;
    let fixture = Fixture::start(Some(&proxy.url)).await?;
    let contest = fixture.seed(513, 1024).await?;
    let mut request = fixture.request_rejudge(contest).await?;
    fixture
        .wait_until(async || {
            for stream in proxy.streams()?.iter().skip(1) {
                if u64::try_from(stream.published.len())? > after && stream.confirmed == after {
                    return Ok(true);
                }
            }
            Ok(false)
        })
        .await?;
    request.kill().await?;
    proxy.release();
    fixture
        .wait_until(async || Ok(fixture.queue_count().await? == 513))
        .await?;
    let rows = fixture.rows(contest).await?;
    assert!(rows.iter().all(|row| (row.1, row.2) == (2, 5)));
    assert_eq!(
        drain(&fixture).await?,
        rows.into_iter().map(|row| row.0).collect()
    );
    fixture
        .wait_until(async || {
            let streams = proxy.streams()?;
            Ok(streams.len() == 5 && streams[1..].iter().all(|stream| stream.closed))
        })
        .await?;
    eprintln!("HTTP disconnected after {after} confirmations on an active channel; all 513 IDs published and all four channels closed");
    Ok(())
}

async fn drain(fixture: &Fixture) -> TestResult<BTreeSet<SubmissionId>> {
    let mut ids = BTreeSet::new();
    while let Some(task) = fixture.next_task().await? {
        assert!(ids.insert(task.submit_id), "duplicate {}", task.submit_id);
    }
    Ok(ids)
}
