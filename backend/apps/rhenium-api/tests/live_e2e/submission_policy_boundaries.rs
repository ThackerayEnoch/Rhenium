use super::*;
use crate::run::feature_policy::{rejected, update_policy};
use rhenium_core::{JudgeStatus, SubmissionId, UserId};
use rhenium_infra::cache::RedisKey;
use rhenium_infra::mq::{topology, MqConfig};

async fn redis_snapshot(
    conn: &mut redis::aio::MultiplexedConnection,
    key: &str,
) -> TestResult<Value> {
    Ok(json!({
        "type": redis::cmd("TYPE").arg(key).query_async::<String>(conn).await?,
        "value": redis::cmd("GET").arg(key).query_async::<Option<String>>(conn).await?,
        "ttl_ms": redis::cmd("PTTL").arg(key).query_async::<i64>(conn).await?,
        "expire_at_ms": redis::cmd("PEXPIRETIME").arg(key).query_async::<i64>(conn).await?,
    }))
}

async fn actor_keys(
    conn: &mut redis::aio::MultiplexedConnection,
    id: UserId,
) -> TestResult<(Value, Value)> {
    Ok((
        redis_snapshot(conn, &RedisKey::SubmissionMinuteWindow(id).as_key()).await?,
        redis_snapshot(conn, &RedisKey::SubmissionCooldown(id).as_key()).await?,
    ))
}

async fn submission_count(db: &PgPool) -> TestResult<i64> {
    Ok(sqlx::query_scalar("SELECT COUNT(*) FROM submission")
        .fetch_one(db)
        .await?)
}

#[derive(Clone, Copy)]
pub(super) struct SubmissionPolicyInputs {
    pub problem_id: i64,
    pub practice_language: i64,
    pub contest_language: i64,
    pub contest_id: i64,
}

pub(super) async fn run(
    f: &mut Fixture,
    admin: &Client,
    user: &Client,
    db: &PgPool,
    inputs: SubmissionPolicyInputs,
) -> TestResult {
    let SubmissionPolicyInputs {
        problem_id,
        practice_language,
        contest_language,
        contest_id,
    } = inputs;
    envelope(
        admin
            .post(format!("{}/api/admin/users", f.base_url))
            .json(&json!({"username":"e2e_policy_isolated","password":"E2e-policy-Isolated-42!","need_change_password":false})),
        StatusCode::CREATED,
    ).await?;
    let isolated = authenticated_client(
        login(
            &f.client,
            &f.base_url,
            "e2e_policy_isolated",
            "E2e-policy-Isolated-42!",
        )
        .await?,
    )
    .await?;
    envelope(
        isolated
            .post(format!("{}/api/contests/{contest_id}/join", f.base_url))
            .json(&json!({})),
        StatusCode::OK,
    )
    .await?;
    let current = envelope(
        isolated.get(format!("{}/api/users/me", f.base_url)),
        StatusCode::OK,
    )
    .await?;
    let user_id = UserId::try_from(current["data"]["id"].as_i64().ok_or("user ID missing")?)?;
    let admin_current = envelope(
        admin.get(format!("{}/api/users/me", f.base_url)),
        StatusCode::OK,
    )
    .await?;
    let admin_id = UserId::try_from(
        admin_current["data"]["id"]
            .as_i64()
            .ok_or("admin ID missing")?,
    )?;
    let mut redis = redis::Client::open(f.redis_url.as_str())?
        .get_multiplexed_async_connection()
        .await?;
    let minute_key = RedisKey::SubmissionMinuteWindow(user_id).as_key();
    let cooldown_key = RedisKey::SubmissionCooldown(user_id).as_key();
    let mq = MqClient::connect(&MqConfig {
        amqp_url: f.rabbit_base_url.clone(),
        consumer_prefetch: 8,
    })
    .await?;
    f.mq = Some(mq.clone());
    let mut consumer = mq
        .consume(topology::JUDGE_TASK_QUEUE, "policy-boundary")
        .await?;
    let admitted = submissions::submit(f, user, problem_id, practice_language, None).await?;
    let queue_key = RedisKey::JudgePendingQueue.as_key();
    let status_key =
        RedisKey::SubmissionStatus(SubmissionId::new(admitted).ok_or("invalid submission ID")?)
            .as_key();
    let (task, tag) = submissions::next_task(&mut consumer).await?;
    consumer.ack(tag).await?;
    update_policy(f, admin, "site.features", json!({"allow_avatar_upload":true,"allow_profile_update":true,"allow_submission":false,"allow_issue_feedback":true})).await?;
    let before_count = submission_count(db).await?;
    let before_minute: i64 = redis::cmd("EXISTS")
        .arg(&minute_key)
        .query_async(&mut redis)
        .await?;
    let before_cooldown: i64 = redis::cmd("EXISTS")
        .arg(&cooldown_key)
        .query_async(&mut redis)
        .await?;
    let before_queue: i64 = redis::cmd("ZCARD")
        .arg(&queue_key)
        .query_async(&mut redis)
        .await?;
    let before_status: Option<String> = redis::cmd("GET")
        .arg(&status_key)
        .query_async(&mut redis)
        .await?;
    for (actor, actor_id, contest, language) in [
        (&isolated, user_id, None, practice_language),
        (&isolated, user_id, Some(contest_id), contest_language),
        (admin, admin_id, None, practice_language),
    ] {
        let before_actor_count = submission_count(db).await?;
        let before_actor_keys = actor_keys(&mut redis, actor_id).await?;
        rejected(actor.post(format!("{}/api/submissions", f.base_url)).json(&json!({"problem_id":problem_id,"language_id":language,"code":"int main() { return 0; }\n","contest_id":contest})), StatusCode::FORBIDDEN, "FEATURE_DISABLED").await?;
        assert_eq!(submission_count(db).await?, before_actor_count);
        assert_eq!(actor_keys(&mut redis, actor_id).await?, before_actor_keys);
    }
    let after_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM submission")
        .fetch_one(db)
        .await?;
    assert_eq!(after_count, before_count);
    assert_eq!(
        redis::cmd("EXISTS")
            .arg(&minute_key)
            .query_async::<i64>(&mut redis)
            .await?,
        before_minute
    );
    assert_eq!(
        redis::cmd("EXISTS")
            .arg(&cooldown_key)
            .query_async::<i64>(&mut redis)
            .await?,
        before_cooldown
    );
    assert_eq!(
        redis::cmd("ZCARD")
            .arg(&queue_key)
            .query_async::<i64>(&mut redis)
            .await?,
        before_queue
    );
    let after_status: Option<String> = redis::cmd("GET")
        .arg(&status_key)
        .query_async(&mut redis)
        .await?;
    assert_eq!(after_status, before_status);
    assert!(
        tokio::time::timeout(Duration::from_millis(300), consumer.next_delivery())
            .await
            .is_err()
    );
    assert_eq!(
        get(user, f, "/api/submissions?mine=true").await?["code"],
        "OK"
    );
    mq.publish_json(
        topology::JUDGE_RESULT_QUEUE,
        &submissions::finished_result(&task, JudgeStatus::Accepted)?,
    )
    .await?;
    submissions::wait_for_accepted(f, user, admitted).await?;
    get(user, f, &format!("/api/submissions/{admitted}")).await?;
    let rejudge = envelope(
        admin
            .post(format!("{}/api/admin/rejudge", f.base_url))
            .json(&json!({"scope":"submission","submit_id":admitted})),
        StatusCode::OK,
    )
    .await?;
    assert_eq!(rejudge["data"]["total_count"], 1);
    let (rejudge_task, rejudge_tag) = submissions::next_task(&mut consumer).await?;
    consumer.ack(rejudge_tag).await?;
    mq.publish_json(
        topology::JUDGE_RESULT_QUEUE,
        &submissions::finished_result(&rejudge_task, JudgeStatus::Accepted)?,
    )
    .await?;
    submissions::wait_for_accepted(f, user, admitted).await?;
    sqlx::query("UPDATE system_config SET value = $1 WHERE key = 'site.features'")
        .bind(json!({"allow_submission":"false"}))
        .execute(db)
        .await?;
    let before_bad_queue: i64 = redis::cmd("ZCARD")
        .arg(&queue_key)
        .query_async(&mut redis)
        .await?;
    let before_bad_status: Option<String> = redis::cmd("GET")
        .arg(&status_key)
        .query_async(&mut redis)
        .await?;
    let before_bad_count = submission_count(db).await?;
    let before_bad_keys = actor_keys(&mut redis, user_id).await?;
    for (contest, language) in [
        (None, practice_language),
        (Some(contest_id), contest_language),
    ] {
        rejected(isolated.post(format!("{}/api/submissions", f.base_url)).json(&json!({"problem_id":problem_id,"language_id":language,"code":"int main() { return 0; }\n","contest_id":contest})), StatusCode::SERVICE_UNAVAILABLE, "SERVICE_UNAVAILABLE").await?;
    }
    assert_eq!(submission_count(db).await?, before_bad_count);
    assert_eq!(actor_keys(&mut redis, user_id).await?, before_bad_keys);
    assert_eq!(
        redis::cmd("ZCARD")
            .arg(&queue_key)
            .query_async::<i64>(&mut redis)
            .await?,
        before_bad_queue
    );
    assert_eq!(
        redis::cmd("GET")
            .arg(&status_key)
            .query_async::<Option<String>>(&mut redis)
            .await?,
        before_bad_status
    );
    assert!(
        tokio::time::timeout(Duration::from_millis(300), consumer.next_delivery())
            .await
            .is_err()
    );
    update_policy(f, admin, "site.features", json!({"allow_avatar_upload":true,"allow_profile_update":true,"allow_submission":true,"allow_issue_feedback":true})).await?;
    let reopened = envelope(user.post(format!("{}/api/submissions", f.base_url)).json(&json!({"problem_id":problem_id,"language_id":contest_language,"code":"int main() { return 0; }\n","contest_id":contest_id})), StatusCode::OK).await?;
    assert_eq!(reopened["data"]["status"], 5);
    let (reopened_task, reopened_tag) = submissions::next_task(&mut consumer).await?;
    let expected_code = "int main() { return 0; }\n";
    assert_eq!(
        reopened_task.contest_id.map(|id| id.get()),
        Some(contest_id)
    );
    assert_eq!(reopened_task.code.as_bytes(), expected_code.as_bytes());
    assert_eq!(reopened_task.code.len(), expected_code.len());
    consumer.ack(reopened_tag).await?;
    println!("PASS practice/contest closure, malformed policy, admitted terminal callback, authorized rejudge, and reopened contest submission");
    Ok(())
}
