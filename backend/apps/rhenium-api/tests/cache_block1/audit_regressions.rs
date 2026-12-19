use super::*;

#[test]
fn drain_gate_requires_complete_pool_evidence() -> TestResult {
    let directory = env::temp_dir().join(format!("rhenium-pool-drain-{}", Uuid::new_v4()));
    std::fs::create_dir(&directory)?;
    let result = (|| {
        let legacy = directory.join("legacy");
        let new_pool = directory.join("new");
        let bypass = directory.join("bypass");
        let cleanup = directory.join("cleanup");
        let outbox = directory.join("outbox");
        let started = directory.join("bypass-started");
        write_probe(
            &bypass,
            "test \"$*\" = '--v2-read-enabled false' || exit 2\ntouch \"$BYPASS_STARTED\"\n",
        )?;
        write_probe(&cleanup, "exit 77\n")?;
        write_probe(&outbox, "printf '0\\n'\n")?;
        write_probe(&new_pool, "test \"$*\" = '--mode emergency-downgrade --target-pool post-0006' && test -f \"$BYPASS_STARTED\" || exit 2\nprintf 'new_pool_writes_active=0\\nnew_pool_in_flight_writes=1\\n'\n")?;
        let run = |mode: &str| -> TestResult<Option<i32>> {
            Ok(Command::new("bash")
                .arg(repo_path("scripts/cache-cutover-gate.sh"))
                .arg(mode)
                .env("CACHE_CUTOVER_DRAIN_PROBE", &legacy)
                .env("CACHE_CUTOVER_NEW_POOL_DRAIN_PROBE", &new_pool)
                .env("CACHE_CUTOVER_TIMEOUT_SECS", "1")
                .env("CACHE_CUTOVER_POLL_SECS", "1")
                .env("CACHE_CUTOVER_OUTBOX_PROBE", &outbox)
                .env("CACHE_CUTOVER_SET_BYPASS", &bypass)
                .env("CACHE_CUTOVER_CLEANUP_PROBE", &cleanup)
                .env("BYPASS_STARTED", &started)
                .output()?
                .status
                .code())
        };
        for (ingress, nodes, writes) in [(0, 2, 0), (0, 0, 1), (1, 0, 0)] {
            write_probe(&legacy, &format!("printf 'legacy_ingress_active={ingress}\\nlegacy_nodes={nodes}\\nlegacy_in_flight=0\\nlegacy_revoking_writes={writes}\\n'\n"))?;
            assert_eq!(run("cutover")?, Some(1));
        }
        write_probe(&legacy, "exit 0\n")?;
        assert_eq!(run("cutover")?, Some(2));
        for malformed in [
            "legacy_nodes=-1",
            "legacy_nodes=0\nlegacy_nodes=0",
            "unexpected=0",
        ] {
            write_probe(&legacy, &format!("printf '%s\\n' 'legacy_ingress_active=0\n{malformed}\nlegacy_in_flight=0\nlegacy_revoking_writes=0'\n"))?;
            assert_eq!(run("cutover")?, Some(2));
        }
        write_probe(&legacy, "test \"$*\" = '--mode cutover --target-pool legacy' || exit 2\nprintf 'legacy_ingress_active=0\\nlegacy_nodes=0\\nlegacy_in_flight=0\\nlegacy_revoking_writes=0\\n'\n")?;
        assert_eq!(run("cutover")?, Some(0));
        assert_eq!(run("emergency-downgrade")?, Some(1));
        assert!(started.exists());
        Ok(())
    })();
    result.and(std::fs::remove_dir_all(directory).map_err(Into::into))
}

use review_regressions::{admin, create_user, database, wait_for_pg_waiters, PASSWORD};
use rhenium_infra::db::load_cache_epochs;
use support::{legacy_api_binary, run_review};

async fn review_cutover(
    fixture: &mut Fixture,
    db: &PgPool,
    revoking_writes: i64,
) -> TestResult<std::process::Output> {
    let mut nodes = 0;
    for child in &mut fixture.extra_children {
        if child.try_wait()?.is_none() {
            nodes += 1;
        }
    }
    let in_flight: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_stat_activity WHERE datname=current_database()
         AND wait_event_type='Lock' AND query LIKE '%user_role ur JOIN role r%'",
    )
    .fetch_one(db)
    .await?;
    let probe = fixture.data_dir.join("drain-probe");
    write_probe(&probe, &format!(
        "test \"$*\" = '--mode cutover --target-pool legacy' || exit 2\nprintf 'legacy_ingress_active=0\\nlegacy_nodes={nodes}\\nlegacy_in_flight={in_flight}\\nlegacy_revoking_writes={revoking_writes}\\n'\n"
    ))?;
    Ok(tokio::time::timeout(
        Duration::from_secs(4),
        tokio::process::Command::new("bash")
            .arg(repo_path("scripts/cache-cutover-gate.sh"))
            .arg("cutover")
            .env("CACHE_CUTOVER_DRAIN_PROBE", probe)
            .env("CACHE_CUTOVER_TIMEOUT_SECS", "1")
            .env("CACHE_CUTOVER_POLL_SECS", "1")
            .kill_on_drop(true)
            .output(),
    )
    .await??)
}

#[test]
#[ignore = "requires E2E_LEGACY_API_BIN, disposable PostgreSQL and RabbitMQ, redis-server, and psql"]
fn cutover_aborts_with_two_paused_legacy_logins_then_allows_cross_node_relogin() -> TestResult {
    let legacy = legacy_api_binary()?;
    run_review(|fixture| Box::pin(check_legacy_drain(fixture, legacy)))
}

async fn check_legacy_drain(fixture: &mut Fixture, legacy: PathBuf) -> TestResult {
    fixture.start_api_with_cache_bypass()?;
    fixture.wait_until_healthy().await?;
    let admin = admin(fixture).await?;
    let first = create_user(fixture, &admin, "legacy_pending_one").await?;
    let second = create_user(fixture, &admin, "legacy_pending_two").await?;
    let legacy_a = fixture.start_review_node(&legacy, false).await?;
    let legacy_b = fixture.start_review_node(&legacy, false).await?;
    let db = database(fixture).await?;
    let mut barrier = db.begin().await?;
    sqlx::query("LOCK TABLE user_role IN ACCESS EXCLUSIVE MODE")
        .execute(&mut *barrier)
        .await?;
    let first_login = tokio::spawn({
        let client = fixture.client.clone();
        let base = legacy_a.clone();
        async move { login(&client, &base, "legacy_pending_one", PASSWORD).await }
    });
    let second_login = tokio::spawn({
        let client = fixture.client.clone();
        let base = legacy_b.clone();
        async move { login(&client, &base, "legacy_pending_two", PASSWORD).await }
    });
    wait_for_pg_waiters(&db, "%user_role ur JOIN role r%", 2).await?;
    let epochs = [
        ("user_session", first.get()),
        ("user_session", second.get()),
    ];
    assert_eq!(load_cache_epochs(&db, &epochs).await?, [0, 0]);
    let aborted = review_cutover(fixture, &db, 0).await?;
    assert_eq!(aborted.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&aborted.stderr).contains("drain deadline expired"));
    assert!(!first_login.is_finished() && !second_login.is_finished());
    assert_eq!(load_cache_epochs(&db, &epochs).await?, [0, 0]);

    barrier.commit().await?;
    let old_user = authenticated_client(first_login.await??).await?;
    let unaffected = authenticated_client(second_login.await??).await?;
    assert_eq!(
        review_cutover(fixture, &db, 0).await?.status.code(),
        Some(1)
    );
    assert_eq!(
        review_cutover(fixture, &db, 1).await?.status.code(),
        Some(1)
    );
    for child in &mut fixture.extra_children {
        child.kill()?;
        reap_child(child).await?;
    }
    assert!(review_cutover(fixture, &db, 0).await?.status.success());

    let roles = get(&admin, fixture, "/api/admin/roles").await?;
    let role = roles["data"]
        .as_array()
        .and_then(|roles| {
            roles
                .iter()
                .find(|role| role["code"] == "user")
                .and_then(|role| role["id"].as_i64())
        })
        .ok_or("seeded user role is missing")?;
    envelope(
        admin
            .put(format!(
                "{}/api/admin/users/{first}/roles",
                fixture.base_url
            ))
            .json(&json!({"role_ids": [role]})),
        StatusCode::OK,
    )
    .await?;
    assert_eq!(load_cache_epochs(&db, &epochs).await?, [1, 0]);
    fixture.stop_api_with_sigterm().await?;
    fixture.start_api(false)?;
    fixture.wait_until_healthy().await?;
    let next = fixture
        .start_review_node(
            std::path::Path::new(env!("CARGO_BIN_EXE_rhenium-api")),
            true,
        )
        .await?;
    let me = format!("{next}/api/users/me");
    assert_eq!(
        old_user.get(&me).send().await?.status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(unaffected.get(&me).send().await?.status(), StatusCode::OK);
    let renewed = authenticated_client(
        login(
            &fixture.client,
            &fixture.base_url,
            "legacy_pending_one",
            PASSWORD,
        )
        .await?,
    )
    .await?;
    assert_eq!(renewed.get(&me).send().await?.status(), StatusCode::OK);
    assert_eq!(load_cache_epochs(&db, &epochs).await?, [1, 0]);
    Ok(())
}

pub(super) const CACHE_EVENTS: [&str; 6] = [
    "business_loader_calls",
    "authoritative_epoch_queries",
    "lock_waits",
    "lock_timeouts",
    "renew_failures",
    "stale_publish_rejections",
];

pub(super) fn cache_events(log: &std::path::Path, tag_prefix: &str) -> TestResult<[usize; 6]> {
    let base_tag = tag_prefix.trim_end_matches('_');
    let mut counts = [0; 6];
    for line in std::fs::read_to_string(log)?.lines() {
        let plain = strip_ansi_csi(line);
        let fields = plain.split_ascii_whitespace();
        if !plain.contains("rhenium_cache:")
            || !fields.clone().any(|field| {
                field
                    .strip_prefix("cache_tag=")
                    .and_then(|tag| tag.trim_matches('"').strip_prefix(base_tag))
                    .is_some_and(|suffix| suffix.is_empty() || suffix.starts_with('_'))
            })
        {
            continue;
        }
        for field in fields {
            if let Some((name, "1")) = field.split_once('=') {
                if let Some(index) = CACHE_EVENTS.iter().position(|event| *event == name) {
                    counts[index] += 1;
                }
            }
        }
    }
    Ok(counts)
}

pub(super) async fn request_same_cache_on_two_nodes(
    client: &Client,
    second_base: &str,
    fixture: &Fixture,
    path: &str,
) -> TestResult<[Duration; 4]> {
    let mut requests = tokio::task::JoinSet::new();
    let barrier = std::sync::Arc::new(tokio::sync::Barrier::new(200));
    for index in 0..200 {
        let client = client.clone();
        let base = if index % 2 == 0 {
            &fixture.base_url
        } else {
            second_base
        };
        let url = format!("{base}{path}");
        let barrier = barrier.clone();
        requests.spawn(async move {
            barrier.wait().await;
            let started = tokio::time::Instant::now();
            let response = client.get(url).send().await?;
            let status = response.status();
            response.bytes().await?;
            Ok::<_, reqwest::Error>((status, started.elapsed()))
        });
    }
    let mut latencies = Vec::with_capacity(200);
    while let Some(result) = requests.join_next().await {
        let (status, latency) = result??;
        assert_eq!(status, StatusCode::OK, "{path} returned {status}");
        latencies.push(latency);
    }
    latencies.sort_unstable();
    Ok([
        latencies[99],
        latencies[189],
        latencies[197],
        latencies[199],
    ])
}

#[test]
#[ignore = "requires disposable PostgreSQL and RabbitMQ, redis-server and psql"]
fn epoch_changes_while_waiting_fence_notice_updates_hides_creates_and_rank() -> TestResult {
    run_review(|fixture| Box::pin(check_snapshot_drift(fixture)))
}

async fn block_cache_load(
    redis: &mut redis::aio::MultiplexedConnection,
    log: &std::path::Path,
    tag: &str,
    request: reqwest::RequestBuilder,
) -> TestResult<tokio::task::JoinHandle<reqwest::Result<reqwest::Response>>> {
    use rhenium_infra::cache::RedisKey;
    redis::pipe()
        .atomic()
        .cmd("DEL")
        .arg(RedisKey::CacheV2Data(tag).as_key())
        .ignore()
        .cmd("SET")
        .arg(RedisKey::CacheV2Lock(tag).as_key())
        .arg("fixture-preload-barrier")
        .arg("PX")
        .arg(6_000)
        .ignore()
        .query_async::<()>(redis)
        .await?;
    let baseline = cache_events(log, tag)?[2];
    let task = tokio::spawn(request.send());
    support::wait_until(async || Ok(cache_events(log, tag)?[2] > baseline)).await?;
    Ok(task)
}

async fn resume_cache_load(
    redis: &mut redis::aio::MultiplexedConnection,
    tag: &str,
    request: tokio::task::JoinHandle<reqwest::Result<reqwest::Response>>,
    status: StatusCode,
) -> TestResult<Value> {
    use rhenium_infra::cache::RedisKey;
    redis::cmd("DEL")
        .arg(RedisKey::CacheV2Lock(tag).as_key())
        .query_async::<()>(redis)
        .await?;
    let response = request.await??;
    assert_eq!(response.status(), status);
    let old: Option<String> = redis::cmd("GET")
        .arg(RedisKey::CacheV2Data(tag).as_key())
        .query_async(redis)
        .await?;
    assert!(
        old.is_none(),
        "{tag} received data from a different generation"
    );
    Ok(response.json().await?)
}

async fn check_snapshot_drift(f: &mut Fixture) -> TestResult {
    use rhenium_infra::{cache::RedisKey, db::bump_cache_epoch};
    let log = f.data_dir.join("snapshot.log");
    f.start_api_with_log(false, &log)?;
    f.wait_until_healthy().await?;
    let admin = admin(f).await?;
    let db = database(f).await?;
    let mut redis = support::redis_conn(f).await?;
    let notices = format!("{}/api/admin/notices", f.base_url);
    let write = |title, visible| json!({"title":title,"content":"Test content","is_visible":visible,"is_pinned":false});
    let notice = envelope(
        admin.post(&notices).json(&write("Epoch initial", true)),
        StatusCode::CREATED,
    )
    .await?;
    let initial = required_id(&notice)?;
    for (index, (title, visible)) in [
        ("Epoch edited", true),
        ("Epoch edited", false),
        ("Epoch created", true),
    ]
    .into_iter()
    .enumerate()
    {
        let target = if index == 2 { initial + 1 } else { initial };
        let requested = [("notices_global", 0), ("notice_item", target)];
        let epochs = load_cache_epochs(&db, &requested).await?;
        let old_list = format!("notices_global_e{}", epochs[0]);
        let old_detail = format!("notice_info_{target}_e{}_{}", epochs[0], epochs[1]);
        let list_url = format!("{}/api/notices", f.base_url);
        let detail_url = format!("{list_url}/{target}");
        let list = block_cache_load(&mut redis, &log, &old_list, admin.get(&list_url)).await?;
        let detail =
            block_cache_load(&mut redis, &log, &old_detail, admin.get(&detail_url)).await?;
        if index == 2 {
            let created = envelope(
                admin.post(&notices).json(&write(title, visible)),
                StatusCode::CREATED,
            )
            .await?;
            assert_eq!(required_id(&created)?, target);
        } else {
            envelope(
                admin
                    .put(format!("{notices}/{target}"))
                    .json(&write(title, visible)),
                StatusCode::OK,
            )
            .await?;
        }
        let status = if visible {
            StatusCode::OK
        } else {
            StatusCode::NOT_FOUND
        };
        let body = resume_cache_load(&mut redis, &old_detail, detail, status).await?;
        if visible {
            assert_eq!(body["data"]["title"], title);
        } else {
            assert_eq!(body["code"], "NOTICE_NOT_FOUND");
        }
        let body = resume_cache_load(&mut redis, &old_list, list, StatusCode::OK).await?;
        let items = body["data"]["items"]
            .as_array()
            .ok_or("notice list items missing")?;
        assert_eq!(
            items
                .iter()
                .any(|item| item["id"] == target && item["title"] == title),
            visible
        );
        let current = load_cache_epochs(&db, &requested).await?;
        let current_detail = format!("notice_info_{target}_e{}_{}", current[0], current[1]);
        let cached: String = redis::cmd("GET")
            .arg(RedisKey::CacheV2Data(&current_detail).as_key())
            .query_async(&mut redis)
            .await?;
        let cached: Value = serde_json::from_str(&cached)?;
        assert_eq!(
            cached["entry"]["kind"],
            if visible { "found" } else { "not_found" }
        );
        let current_list = format!("notices_global_e{}", current[0]);
        assert_eq!(cache_events(&log, &current_detail)?[0], 1);
        assert_eq!(cache_events(&log, &current_list)?[0], 1);
    }

    let user = create_user(f, &admin, "rank_snapshot_member").await?;
    let problem: i64 =
        sqlx::query_scalar("INSERT INTO problem(title) VALUES ('Original title') RETURNING id")
            .fetch_one(&db)
            .await?;
    let contest: i64 = sqlx::query_scalar(
        "INSERT INTO contest(creator_id,title,start_time,end_time)
         VALUES (1,'Rank snapshot',NOW()-INTERVAL '1 hour', NOW()+INTERVAL '1 hour') RETURNING id",
    )
    .fetch_one(&db)
    .await?;
    sqlx::query("INSERT INTO contest_problem(contest_id,problem_id,display_seq) VALUES ($1,$2,0)")
        .bind(contest)
        .bind(problem)
        .execute(&db)
        .await?;
    sqlx::query("INSERT INTO contest_user(contest_id,user_id) VALUES ($1,$2)")
        .bind(contest)
        .bind(user)
        .execute(&db)
        .await?;
    let old_rank = format!("contest_rank_{contest}_e0_1");
    let url = format!("{}/api/contests/{contest}/rank", f.base_url);
    let rank = block_cache_load(&mut redis, &log, &old_rank, admin.get(&url)).await?;
    let mut writer = db.begin().await?;
    sqlx::query("UPDATE problem SET title='Updated title' WHERE id=$1")
        .bind(problem)
        .execute(&mut *writer)
        .await?;
    sqlx::query(
        "INSERT INTO user_role(user_id,role_id) SELECT $1,id FROM role WHERE code='sysadmin'",
    )
    .bind(user)
    .execute(&mut *writer)
    .await?;
    bump_cache_epoch(&mut writer, "contest_rank", contest).await?;
    bump_cache_epoch(&mut writer, "sysadmin_members", 0).await?;
    writer.commit().await?;
    let rank = resume_cache_load(&mut redis, &old_rank, rank, StatusCode::OK).await?;
    assert_eq!(rank["data"]["problems"][0]["title"], "Updated title");
    assert_eq!(rank["data"]["rows"], json!([]));
    let new_rank = format!("contest_rank_{contest}_e1_2");
    let cached: bool = redis::cmd("EXISTS")
        .arg(RedisKey::CacheV2Data(&new_rank).as_key())
        .query_async(&mut redis)
        .await?;
    assert!(cached);
    let old_calls = cache_events(&log, &old_rank)?[0];
    assert_eq!(old_calls, 0);
    assert_eq!(old_calls + cache_events(&log, &new_rank)?[0], 1);
    Ok(())
}
#[test]
fn cutover_probe_aborts_after_drain_timeout_without_service_connections() -> TestResult {
    let directory = env::temp_dir().join(format!("rhenium-cutover-probe-{}", Uuid::new_v4()));
    std::fs::create_dir(&directory)?;
    let probe = directory.join("drain");
    write_probe(&probe, "printf \'legacy_ingress_active=0\\nlegacy_nodes=0\\nlegacy_in_flight=0\\nlegacy_revoking_writes=0\\n\'\nexit 1\n")?;
    let output = Command::new("timeout")
        .args(["4s", "bash"])
        .arg(repo_path("scripts/cache-cutover-gate.sh"))
        .arg("cutover")
        .env("CACHE_CUTOVER_DRAIN_PROBE", &probe)
        .env("CACHE_CUTOVER_TIMEOUT_SECS", "1")
        .env("CACHE_CUTOVER_POLL_SECS", "1")
        .output()?;
    std::fs::remove_dir_all(&directory)?;
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("Cutover aborted"));
    Ok(())
}
