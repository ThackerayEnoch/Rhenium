use super::*;
use crate::run::feature_policy::update_policy;
use rhenium_core::UserId;
use rhenium_infra::{
    cache::{Block1CacheFamily, RedisKey},
    mq::{topology, MqConfig, QueueMetrics},
};
use std::collections::BTreeSet;

const ISSUE_PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0x60, 0x60, 0x60, 0x60,
    0x00, 0x00, 0x00, 0x05, 0x00, 0x01, 0xa5, 0xf6, 0x45, 0x40, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

fn issue_upload(client: &Client, base: &str, filename: &str) -> reqwest::RequestBuilder {
    let boundary = format!("rhenium-issue-{}", Uuid::new_v4().simple());
    let mut body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: image/png\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(ISSUE_PNG);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    client
        .post(format!("{base}/api/uploads/issue"))
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(body)
}

async fn issue_files(f: &Fixture) -> TestResult<Vec<(String, Vec<u8>)>> {
    let directory = f.data_dir.join("upload/issue");
    let mut files = Vec::new();
    let mut entries = tokio::fs::read_dir(directory).await?;
    while let Some(entry) = entries.next_entry().await? {
        let name = entry.file_name().to_string_lossy().into_owned();
        files.push((name, tokio::fs::read(entry.path()).await?));
    }
    files.sort_by(|left, right| left.0.cmp(&right.0));
    Ok(files)
}

async fn issue_snapshot(db: &PgPool) -> TestResult<Value> {
    Ok(sqlx::query_scalar(
        "SELECT jsonb_build_object(
            'issues', COALESCE((SELECT jsonb_agg(to_jsonb(i) ORDER BY i.id) FROM issue i), '[]'::jsonb),
            'comments', COALESCE((SELECT jsonb_agg(to_jsonb(c) ORDER BY c.id) FROM issue_comment c), '[]'::jsonb),
            'tags', COALESCE((SELECT jsonb_agg(to_jsonb(it) ORDER BY it.issue_id, it.tag_id) FROM issue_tag it), '[]'::jsonb),
            'epochs', (SELECT jsonb_agg(to_jsonb(e) ORDER BY e.scope, e.entity_id) FROM cache_epoch e
                       WHERE e.scope IN ('issue_create', 'issue_meta', 'user_profile', 'config_public')),
            'policy', (SELECT to_jsonb(s) FROM system_config s WHERE key='site.features'),
            'audit', (SELECT jsonb_agg(to_jsonb(l) ORDER BY l.id) FROM operation_log l
                      WHERE l.op_type LIKE 'issue%')
        )",
    )
    .fetch_one(db)
    .await?)
}

struct Observations<'a> {
    fixture: &'a Fixture,
    db: &'a PgPool,
    redis: redis::aio::MultiplexedConnection,
    keys: Vec<String>,
    mq: MqClient,
}

#[derive(PartialEq, Eq)]
struct Snapshot {
    rows: Value,
    files: Vec<(String, Vec<u8>)>,
    cache: Vec<(String, Option<Vec<u8>>)>,
    queues: Vec<QueueMetrics>,
}

impl Observations<'_> {
    async fn snapshot(&self) -> TestResult<Snapshot> {
        // Authentication may populate its own read-through cache. Compare the
        // business cache keys and DB epochs, independently of request telemetry.
        let mut redis = self.redis.clone();
        let mut keys: BTreeSet<_> = self.keys.iter().cloned().collect();
        for family in [
            Block1CacheFamily::UserProfile,
            Block1CacheFamily::SystemConfigPublic,
        ] {
            let pattern = RedisKey::CacheV2Data(&format!("{}*", family.tag_prefix())).as_key();
            let mut cursor = 0_u64;
            loop {
                let (next, page): (u64, Vec<String>) = redis::cmd("SCAN")
                    .arg(cursor)
                    .arg("MATCH")
                    .arg(&pattern)
                    .query_async(&mut redis)
                    .await?;
                keys.extend(page);
                cursor = next;
                if cursor == 0 {
                    break;
                }
            }
        }
        let mut cache = Vec::new();
        for key in keys {
            let value = redis::cmd("DUMP").arg(&key).query_async(&mut redis).await?;
            cache.push((key, value));
        }
        let queues = self
            .mq
            .inspect_queues(&[
                topology::JUDGE_TASK_QUEUE,
                topology::JUDGE_RESULT_QUEUE,
                topology::JUDGE_TASK_DLQ,
                topology::JUDGE_RESULT_DLQ,
            ])
            .await?;
        Ok(Snapshot {
            rows: issue_snapshot(self.db).await?,
            files: issue_files(self.fixture).await?,
            cache,
            queues,
        })
    }

    async fn deny(
        &self,
        request: reqwest::RequestBuilder,
        status: StatusCode,
        code: &str,
    ) -> TestResult<Value> {
        let before = self.snapshot().await?;
        let response = request.send().await?;
        assert_eq!(response.status(), status);
        let body: Value = response.json().await?;
        assert_eq!(body["code"], code);
        if code == "FEATURE_DISABLED" {
            assert_eq!(body["data"], json!({"feature": "issue_feedback"}));
        }
        let after = self.snapshot().await?;
        assert_eq!(
            after.rows, before.rows,
            "{code} changed business rows or epochs"
        );
        assert!(
            after.files == before.files,
            "{code} changed attachment files"
        );
        assert!(
            after.cache == before.cache,
            "{code} changed business Redis keys"
        );
        assert_eq!(after.queues, before.queues, "{code} changed MQ queues");
        Ok(body)
    }
}

async fn historical_image(client: &Client, url: &str) -> TestResult {
    let response = client.get(url).send().await?;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "image/png");
    assert_eq!(response.bytes().await?.as_ref(), ISSUE_PNG);
    Ok(())
}

fn flags(issue_feedback: bool) -> Value {
    json!({"allow_avatar_upload":true,"allow_profile_update":true,"allow_submission":true,"allow_issue_feedback":issue_feedback})
}

pub(super) async fn run(
    f: &Fixture,
    admin: &Client,
    base: &str,
    user: &Client,
    db: &PgPool,
) -> TestResult {
    let issues = format!("{base}/api/issues");
    let tag: i64 =
        sqlx::query_scalar("INSERT INTO tag (name) VALUES ('issue fixture') RETURNING id")
            .fetch_one(db)
            .await?;
    let historical = envelope(
        issue_upload(user, base, "historical.png"),
        StatusCode::CREATED,
    )
    .await?;
    let historical_path = historical["data"]["url"]
        .as_str()
        .ok_or("historical URL missing")?;
    let history = format!("{base}{historical_path}");
    let description = format!("Initial feedback ![fixture]({historical_path})");
    let issue = envelope(
        user.post(&issues).json(&json!({
            "title":"Feedback policy fixture","description":description,"is_visible":true,
            "tag_ids":[tag]
        })),
        StatusCode::CREATED,
    )
    .await?;
    let issue_id = required_id(&issue)?;
    let detail = format!("{issues}/{issue_id}");
    let reply = format!("{detail}/comments");

    let hidden = envelope(
        admin
            .post(&issues)
            .json(&json!({"title":"Hidden fixture","is_visible":false})),
        StatusCode::CREATED,
    )
    .await?;
    let hidden = format!("{issues}/{}", required_id(&hidden)?);
    let missing = format!("{issues}/{}", i64::MAX);
    let edit = || {
        user.put(&detail)
            .json(&json!({"title":"edited","tag_ids":[]}))
    };
    let comment = |actor: &Client| actor.post(&reply).json(&json!({"content":"fixture reply"}));
    let create = |actor: &Client| actor.post(&issues).json(&json!({"title":"fixture draft"}));

    let mut keys = vec![
        RedisKey::SystemConfigPublic.as_key(),
        RedisKey::JudgePendingQueue.as_key(),
    ];
    for actor in [admin, user] {
        let me = envelope(actor.get(format!("{base}/api/users/me")), StatusCode::OK).await?;
        let id = UserId::try_from(required_id(&me)?)?;
        envelope(actor.get(format!("{base}/api/users/{id}")), StatusCode::OK).await?;
        keys.push(RedisKey::UserProfile(id).as_key());
    }
    let observation = Observations {
        fixture: f,
        db,
        redis: redis::Client::open(f.redis_url.as_str())?
            .get_multiplexed_async_connection()
            .await?,
        keys,
        mq: MqClient::connect(&MqConfig {
            amqp_url: f.rabbit_base_url.clone(),
            consumer_prefetch: 8,
        })
        .await?,
    };

    historical_image(user, &history).await?;
    update_policy(f, admin, "site.features", flags(false)).await?;
    let closed = StatusCode::FORBIDDEN;
    for request in [
        create(user),
        create(admin),
        edit(),
        user.put(&detail).json(&json!({"status":4})),
        comment(user),
        issue_upload(user, base, "blocked.png"),
        issue_upload(admin, base, "admin-blocked.png"),
    ] {
        observation
            .deny(request, closed, "FEATURE_DISABLED")
            .await?;
    }
    for method in [reqwest::Method::GET, reqwest::Method::POST] {
        let mut bodies = Vec::new();
        for url in [&hidden, &missing] {
            let request = match method {
                reqwest::Method::GET => user.get(url),
                _ => user
                    .post(format!("{url}/comments"))
                    .json(&json!({"content":"hidden"})),
            };
            bodies.push(
                observation
                    .deny(request, StatusCode::NOT_FOUND, "ISSUE_NOT_FOUND")
                    .await?,
            );
        }
        assert_eq!(bodies[0]["message"], bodies[1]["message"]);
        assert_eq!(bodies[0]["data"], bodies[1]["data"]);
    }
    envelope(admin.get(&hidden), StatusCode::OK).await?;
    for reader in [user, admin] {
        historical_image(reader, &history).await?;
    }
    observation
        .deny(
            f.client.get(&history),
            StatusCode::UNAUTHORIZED,
            "AUTH_UNAUTHORIZED",
        )
        .await?;
    envelope(admin.get(&detail), StatusCode::OK).await?;
    let moderated = envelope(
        admin
            .put(&detail)
            .json(&json!({"title":"moderated while closed","status":1})),
        StatusCode::OK,
    )
    .await?;
    assert_eq!(moderated["data"]["status"], 1);
    assert_eq!(moderated["data"]["description"], description);
    envelope(comment(admin), StatusCode::CREATED).await?;

    sqlx::query("UPDATE system_config SET value = $1 WHERE key = 'site.features'")
        .bind(json!({"allow_issue_feedback":"false"}))
        .execute(db)
        .await?;
    for request in [
        create(user),
        create(admin),
        edit(),
        comment(user),
        comment(admin),
        issue_upload(user, base, "unavailable.png"),
        issue_upload(admin, base, "admin-unavailable.png"),
    ] {
        let body = observation
            .deny(
                request,
                StatusCode::SERVICE_UNAVAILABLE,
                "SERVICE_UNAVAILABLE",
            )
            .await?;
        assert!(body.get("data").is_none_or(Value::is_null));
    }

    update_policy(f, admin, "site.features", flags(false)).await?;
    let delete_before = observation.snapshot().await?;
    let delete = format!("{base}/api/admin/issues/{issue_id}");
    observation
        .deny(
            user.delete(&delete),
            StatusCode::FORBIDDEN,
            "PERM_FORBIDDEN",
        )
        .await?;
    envelope(admin.delete(delete), StatusCode::OK).await?;
    let delete_after = observation.snapshot().await?;
    let before_issues = delete_before.rows["issues"]
        .as_array()
        .ok_or("issue rows missing")?;
    let expected: Vec<_> = before_issues
        .iter()
        .filter(|row| row["id"] != issue_id)
        .cloned()
        .collect();
    assert_eq!(delete_after.rows["issues"], json!(expected));
    for resource in ["comments", "tags"] {
        let before_rows = delete_before.rows[resource]
            .as_array()
            .ok_or("dependent rows missing")?;
        assert!(before_rows.iter().any(|row| row["issue_id"] == issue_id));
        let expected: Vec<_> = before_rows
            .iter()
            .filter(|row| row["issue_id"] != issue_id)
            .cloned()
            .collect();
        assert_eq!(delete_after.rows[resource], json!(expected));
    }
    assert!(delete_after.files == delete_before.files);
    historical_image(user, &history).await?;
    observation
        .deny(admin.get(&detail), StatusCode::NOT_FOUND, "ISSUE_NOT_FOUND")
        .await?;

    update_policy(f, admin, "site.features", flags(true)).await?;
    let reopened = envelope(create(user), StatusCode::CREATED).await?;
    let reopened_id = required_id(&reopened)?;
    envelope(
        user.post(format!("{issues}/{reopened_id}/comments"))
            .json(&json!({"content":"reopened reply"})),
        StatusCode::CREATED,
    )
    .await?;
    envelope(
        issue_upload(user, base, "reopened.png"),
        StatusCode::CREATED,
    )
    .await?;
    observation
        .mq
        .connection()
        .close(200, "issue policy checks complete".into())
        .await?;
    println!("PASS issue feedback close/reopen, hidden/missing parity, historical bytes, malformed policy, text moderation and closed-policy deletion, per-denial DB/files/Redis/MQ snapshots");
    Ok(())
}
