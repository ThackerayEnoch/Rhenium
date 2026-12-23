use super::*;

#[test]
fn contest_rank_log_matches_exact_and_delimited_tags() -> TestResult {
    let log = env::temp_dir().join(format!("rhenium-rank-{}.log", Uuid::new_v4()));
    std::fs::write(&log, "\
rhenium_cache: cache_tag=\"contest_rank_7\" authoritative_epoch_queries=1\n\
rhenium_cache: cache_tag=\"contest_rank_7_e0_1\" authoritative_epoch_queries=1 business_loader_calls=1\n\
rhenium_cache: cache_tag=\"contest_rank_79\" authoritative_epoch_queries=1\n\
rhenium_cache: cache_tag=\"contest_rank_79_e0_1\" business_loader_calls=1\n")?;
    let counts = audit_regressions::cache_events(&log, "contest_rank_7");
    std::fs::remove_file(log)?;
    assert_eq!(counts?, [1, 2, 0, 0, 0, 0]);
    Ok(())
}

#[allow(dead_code)]
#[path = "../live_e2e/journeys.rs"]
mod journeys;

#[test]
#[ignore = "requires dedicated PostgreSQL, Redis, and RabbitMQ fixtures"]
fn revocation_outbox_sweep_recovers_committed_epoch_without_removing_new_login() -> TestResult {
    support::run_review(|fixture| Box::pin(run_revocation_sweep_recovery_journey(fixture)))
}

#[test]
#[ignore = "requires dedicated PostgreSQL, Redis, and RabbitMQ fixtures"]
fn cache_bypass_ignores_stale_v2_and_legacy_language_entries() -> TestResult {
    support::run_review(|fixture| Box::pin(run_cache_bypass_journey(fixture)))
}

#[test]
#[ignore = "requires dedicated PostgreSQL, Redis, and RabbitMQ fixtures"]
fn two_api_processes_coalesce_all_seven_block_one_cache_families() -> TestResult {
    support::run_review(|fixture| Box::pin(run_seven_cache_family_concurrency(fixture)))
}

async fn run_seven_cache_family_concurrency(fixture: &mut Fixture) -> TestResult {
    let log_a = fixture.data_dir.join("seven-cache-api-a.log");
    let log_b = fixture.data_dir.join("seven-cache-api-b.log");
    fixture.start_api_with_log(false, &log_a)?;
    fixture.wait_until_healthy().await?;
    let second_base = spawn_node(fixture, &log_b, &[]).await?;

    let (setup_admin, _student) = authentication_lifecycle(fixture).await?;
    let notice = envelope(
        setup_admin
            .post(format!("{}/api/admin/notices", fixture.base_url))
            .json(&json!({
                "title": "Cache Coalescing Notice",
                "content": "Shared cache fixture",
                "is_pinned": false,
                "is_visible": true
            })),
        StatusCode::CREATED,
    )
    .await?;
    let notice_id = required_id(&notice)?;
    let (problem_id, _, contest_language) =
        journeys::problem_journey(fixture, &setup_admin).await?;
    let contest_id =
        create_cache_test_contest(fixture, &setup_admin, problem_id, contest_language).await?;
    fixture.flush_redis().await?;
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
    let me = get(&admin, fixture, "/api/users/me").await?;
    let user_id = required_id(&me)?;

    let contest_cache_tag = format!("contest_rank_{contest_id}");
    let families = vec![
        ("config_public", "/api/system/config".to_owned()),
        (
            "notices_global",
            "/api/notices?page=1&page_size=20".to_owned(),
        ),
        ("notice_info_", format!("/api/notices/{notice_id}")),
        ("user_profile_v2_", format!("/api/users/{user_id}")),
        (
            "user_rank_page_1_v3_",
            "/api/users/rank?page=1&page_size=20".to_owned(),
        ),
        ("languages_global", "/api/languages".to_owned()),
        (
            contest_cache_tag.as_str(),
            format!("/api/contests/{contest_id}/rank"),
        ),
    ];
    use audit_regressions::{cache_events, request_same_cache_on_two_nodes, CACHE_EVENTS};
    for (cache_tag, path) in families {
        let before = [
            cache_events(&log_a, cache_tag)?,
            cache_events(&log_b, cache_tag)?,
        ];
        let [p50, p95, p99, max] =
            request_same_cache_on_two_nodes(&admin, &second_base, fixture, &path).await?;
        let a = cache_events(&log_a, cache_tag)?;
        let b = cache_events(&log_b, cache_tag)?;
        let a = std::array::from_fn::<_, 6, _>(|i| a[i] - before[0][i]);
        let b = std::array::from_fn::<_, 6, _>(|i| b[i] - before[1][i]);
        println!("{cache_tag} p50={p50:?} p95={p95:?} p99={p99:?} max={max:?}");
        println!("{cache_tag} {CACHE_EVENTS:?} api_a={a:?} api_b={b:?}");
        assert!(p95 <= Duration::from_millis(200), "{cache_tag} p95={p95:?}");
        assert!(p99 <= Duration::from_millis(500), "{cache_tag} p99={p99:?}");
        assert_eq!(a[0] + b[0], 1, "{cache_tag} business loaders");
        assert_eq!(a[3] + b[3], 0, "{cache_tag} lock_timeouts");
        assert_eq!(a[4] + b[4], 0, "{cache_tag} renew_failures");
        assert_eq!(a[5] + b[5], 0, "{cache_tag} stale_publish_rejections");
        let expected_epoch_queries = if cache_tag.starts_with("user_rank_page_") {
            0
        } else {
            201
        };
        assert_eq!(
            a[1] + b[1],
            expected_epoch_queries,
            "{cache_tag} authoritative epoch queries"
        );
    }
    fixture.stop_api_with_sigterm().await?;
    Ok(())
}

async fn run_revocation_sweep_recovery_journey(fixture: &mut Fixture) -> TestResult {
    fixture.start_api(false)?;
    fixture.wait_until_healthy().await?;
    let second_bind = TcpListener::bind("127.0.0.1:0")?;
    let second_addr = second_bind.local_addr()?;
    drop(second_bind);
    let second_base = format!("http://{second_addr}");
    let second_process = Command::new(env!("CARGO_BIN_EXE_rhenium-api"))
        .env_remove("RHENIUM_CONFIG")
        .env("DATABASE_URL", &fixture.database_url)
        .env("REDIS_URL", &fixture.redis_url)
        .env("AMQP_URL", &fixture.rabbit_base_url)
        .env("DATA_DIR", &fixture.data_dir)
        .env("API_BIND_ADDR", second_addr.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    fixture.extra_children.push(second_process);
    tokio::time::timeout(STARTUP_TIMEOUT, async {
        loop {
            if is_healthy(&fixture.client, &second_base).await {
                break;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    })
    .await?;
    tokio::time::sleep(Duration::from_secs(6)).await;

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
                "username": "outbox_recovery_user",
                "password": "Outbox-recovery-User-42!",
                "nickname": "Outbox User"
            })),
        StatusCode::CREATED,
    )
    .await?;
    let user_id = required_id(&created)?;
    let old_login = login(
        &fixture.client,
        &fixture.base_url,
        "outbox_recovery_user",
        "Outbox-recovery-User-42!",
    )
    .await?;
    let old_cookie = old_login
        .headers()
        .get(header::SET_COOKIE)
        .ok_or("login omitted session cookie")?
        .to_str()?
        .split(';')
        .next()
        .ok_or("login session cookie was empty")?
        .to_owned();
    let old_client = client_with_cookie(&old_cookie)?;
    assert_eq!(
        old_client
            .get(format!("{second_base}/api/users/me"))
            .send()
            .await?
            .status(),
        StatusCode::OK
    );

    let redis_client = redis::Client::open(fixture.redis_url.as_str())?;
    let mut redis_connection = redis_client.get_multiplexed_async_connection().await?;
    // Model the post-commit cleanup worker exiting while it owns the sweep lease.
    let sweep_lock =
        rhenium_infra::cache::RedisKey::LockCronJob("session_revocation_sweep").as_key();
    let sweep_owner = Uuid::new_v4().to_string();
    let acquired: Option<String> = redis::cmd("SET")
        .arg(&sweep_lock)
        .arg(&sweep_owner)
        .arg("NX")
        .arg("PX")
        .arg(8_000)
        .query_async(&mut redis_connection)
        .await?;
    assert_eq!(acquired.as_deref(), Some("OK"));

    let database = PgPoolOptions::new()
        .max_connections(2)
        .acquire_timeout(REQUEST_TIMEOUT)
        .connect(&fixture.database_url)
        .await?;
    let mut tx = database.begin().await?;
    let epoch: i64 = sqlx::query_scalar(
        "INSERT INTO cache_epoch(scope, entity_id, version) VALUES('user_session', $1, 1)
         ON CONFLICT(scope, entity_id) DO UPDATE SET version=cache_epoch.version+1,
             updated_at=NOW() RETURNING version",
    )
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query("INSERT INTO session_revocation_outbox(user_id, min_session_epoch) VALUES($1, $2)")
        .bind(user_id)
        .bind(epoch)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    let stale_response = old_client
        .get(format!("{second_base}/api/users/me"))
        .send()
        .await?;
    assert_eq!(stale_response.status(), StatusCode::UNAUTHORIZED);
    let stale_body: Value = stale_response.json().await?;
    assert_eq!(stale_body["code"], "AUTH_TOKEN_EXPIRED");
    let fresh_client = authenticated_client(
        login(
            &fixture.client,
            &fixture.base_url,
            "outbox_recovery_user",
            "Outbox-recovery-User-42!",
        )
        .await?,
    )
    .await?;
    assert_eq!(
        fresh_client
            .get(format!("{second_base}/api/users/me"))
            .send()
            .await?
            .status(),
        StatusCode::OK
    );
    let pending_during_interrupted_cleanup: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM session_revocation_outbox WHERE user_id=$1")
            .bind(user_id)
            .fetch_one(&database)
            .await?;
    assert_eq!(pending_during_interrupted_cleanup, 1);
    tokio::time::sleep(Duration::from_secs(8)).await;
    tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            let pending: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM session_revocation_outbox WHERE user_id=$1",
            )
            .bind(user_id)
            .fetch_one(&database)
            .await?;
            if pending == 0 {
                break Ok::<_, sqlx::Error>(());
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await??;
    assert_eq!(
        fresh_client
            .get(format!("{second_base}/api/users/me"))
            .send()
            .await?
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        old_client
            .get(format!("{second_base}/api/users/me"))
            .send()
            .await?
            .status(),
        StatusCode::UNAUTHORIZED
    );
    database.close().await;
    fixture.stop_api_with_sigterm().await?;
    Ok(())
}

#[test]
fn routine_rollback_allows_backlog_and_emergency_cleanup_preserves_namespaces() -> TestResult {
    use std::fs;

    let directory = env::temp_dir().join(format!("rhenium-cutover-gates-{}", Uuid::new_v4()));
    fs::create_dir(&directory)?;
    let outbox = directory.join("outbox");
    let bypass = directory.join("bypass");
    let drain = directory.join("drain");
    let cleanup = directory.join("cleanup");
    let recorded = directory.join("recorded");
    write_probe(&outbox, "printf 1\n")?;
    write_probe(
        &bypass,
        &format!("printf called >> {}\n", recorded.display()),
    )?;
    let rollback = Command::new("bash")
        .arg(repo_path("scripts/cache-cutover-gate.sh"))
        .arg("rollback")
        .env("CACHE_CUTOVER_OUTBOX_PROBE", &outbox)
        .env("CACHE_CUTOVER_SET_BYPASS", &bypass)
        .output()?;
    assert!(rollback.status.success());
    assert_eq!(fs::read_to_string(&recorded)?, "called");

    write_probe(
        &drain,
        "printf \'new_pool_writes_active=0\\nnew_pool_in_flight_writes=0\\n\'\n",
    )?;
    let blocked = Command::new("bash")
        .arg(repo_path("scripts/cache-cutover-gate.sh"))
        .arg("emergency-downgrade")
        .env("CACHE_CUTOVER_NEW_POOL_DRAIN_PROBE", &drain)
        .env("CACHE_CUTOVER_OUTBOX_PROBE", &outbox)
        .env("CACHE_CUTOVER_SET_BYPASS", &bypass)
        .output()?;
    assert!(!blocked.status.success());
    assert!(String::from_utf8_lossy(&blocked.stderr).contains("outbox has 1 pending rows"));

    write_probe(&outbox, "printf 0\n")?;
    write_probe(&drain, "printf \'legacy_ingress_active=0\\nlegacy_nodes=0\\nlegacy_in_flight=0\\nlegacy_revoking_writes=0\\n\'\n")?;
    let cutover = Command::new("bash")
        .arg(repo_path("scripts/cache-cutover-gate.sh"))
        .arg("cutover")
        .env("CACHE_CUTOVER_DRAIN_PROBE", &drain)
        .output()?;
    assert!(cutover.status.success());
    assert!(String::from_utf8_lossy(&cutover.stdout).contains("Cutover gate passed"));
    write_probe(
        &cleanup,
        &format!("printf '%s\\n' \"$*\" >> {}\n", recorded.display()),
    )?;
    write_probe(
        &drain,
        "printf 'new_pool_writes_active=0\\nnew_pool_in_flight_writes=0\\n'\n",
    )?;
    let emergency = Command::new("bash")
        .arg(repo_path("scripts/cache-cutover-gate.sh"))
        .arg("emergency-downgrade")
        .env("CACHE_CUTOVER_NEW_POOL_DRAIN_PROBE", &drain)
        .env("CACHE_CUTOVER_OUTBOX_PROBE", &outbox)
        .env("CACHE_CUTOVER_SET_BYPASS", &bypass)
        .env("CACHE_CUTOVER_CLEANUP_PROBE", &cleanup)
        .output()?;
    assert!(emergency.status.success());
    let cleanup_args = fs::read_to_string(&recorded)?;
    for prefix in ["rhenium:auth:*", "rhenium:judge:*", "rhenium:submission:*"] {
        assert!(cleanup_args.contains(prefix));
    }
    assert!(cleanup_args.contains("--allow-pattern rhenium:cache:v2:*"));
    fs::remove_dir_all(&directory)?;
    Ok(())
}

#[test]
#[ignore = "requires disposable PostgreSQL and RabbitMQ, redis-server and psql"]
fn role_replacement_commits_target_epochs_and_preserves_rollback_and_unrelated_users() -> TestResult
{
    support::run_review(|fixture| Box::pin(check_role_epochs(fixture)))
}

async fn check_role_epochs(f: &mut Fixture) -> TestResult {
    use redis::AsyncCommands;
    use review_regressions::{admin, create_user, database};
    use rhenium_infra::{cache::RedisKey, db::load_cache_epochs};
    f.start_api(false)?;
    f.wait_until_healthy().await?;
    let admin = admin(f).await?;
    let target = create_user(f, &admin, "epochs_target").await?;
    let other = create_user(f, &admin, "epochs_unrelated").await?;
    let db = database(f).await?;
    let role: i64 = sqlx::query_scalar("SELECT id FROM role WHERE code='sysadmin'")
        .fetch_one(&db)
        .await?;
    let subjects = [target.get(), other.get()];
    sqlx::query("INSERT INTO cache_epoch(scope,entity_id,version)
        SELECT s.scope,i.id,s.version FROM UNNEST($1::bigint[]) AS i(id)
        CROSS JOIN (VALUES ('user_session', 7), ('user_authz', 3), ('user_profile', 5)) AS s(scope,version)
        ON CONFLICT(scope,entity_id) DO UPDATE SET version=excluded.version")
        .bind(subjects).execute(&db).await?;
    let requested: Vec<_> = subjects
        .into_iter()
        .flat_map(|id| {
            [
                ("user_session", id),
                ("user_authz", id),
                ("user_profile", id),
            ]
        })
        .collect();
    let before_create = load_cache_epochs(&db, &[("user_create", 0)]).await?[0];
    let profile_path = format!("/api/users/{target}");
    get(&admin, f, &profile_path).await?;
    let profile_tag = format!("user_profile_v2_{target}_e{before_create}_5");
    let profile_key = RedisKey::CacheV2Data(&profile_tag).as_key();
    let cid: i64 = sqlx::query_scalar(
        "INSERT INTO contest(creator_id,title,start_time,end_time)
        VALUES (1,'Rank to invalidate', NOW(), NOW()+INTERVAL '1 hour') RETURNING id",
    )
    .fetch_one(&db)
    .await?;
    let rank_tag = format!("contest_rank_{cid}_e0_1");
    let rank_key = RedisKey::CacheV2Data(&rank_tag).as_key();
    let mut redis = support::redis_conn(f).await?;
    // Retain the target outbox row by making only its cache cleanup fail.
    redis::pipe()
        .cmd("HSET")
        .arg(RedisKey::LoginUser(target).as_key())
        .arg("fixture")
        .arg("wrong-type")
        .ignore()
        .cmd("SET")
        .arg(&rank_key)
        .arg("old")
        .ignore()
        .query_async::<()>(&mut redis)
        .await?;
    let put = || {
        admin
            .put(format!("{}/api/admin/users/{target}/roles", f.base_url))
            .json(&json!({"role_ids":[role]}))
    };
    sqlx::raw_sql("ALTER TABLE session_revocation_outbox ADD CONSTRAINT fixture_reject_epoch CHECK (min_session_epoch <> 8)")
        .execute(&db).await?;
    assert!(!put().send().await?.status().is_success());
    assert_eq!(
        load_cache_epochs(&db, &requested).await?,
        [7, 3, 5, 7, 3, 5]
    );
    let rows = async || -> TestResult<Vec<(i64, i64)>> {
        Ok(
            sqlx::query_as("SELECT user_id,min_session_epoch FROM session_revocation_outbox")
                .fetch_all(&db)
                .await?,
        )
    };
    assert!(rows().await?.is_empty());
    let keys = [&profile_key, &rank_key];
    assert_eq!(redis.exists::<_, i64>(&keys).await?, 2);
    sqlx::raw_sql("ALTER TABLE session_revocation_outbox DROP CONSTRAINT fixture_reject_epoch")
        .execute(&db)
        .await?;
    envelope(put(), StatusCode::OK).await?;
    assert_eq!(
        load_cache_epochs(&db, &requested).await?,
        [8, 4, 6, 7, 3, 5]
    );
    assert_eq!(rows().await?, [(target.get(), 8)]);
    assert_eq!(redis.exists::<_, i64>(&keys).await?, 0);
    get(&admin, f, &profile_path).await?;
    let new_tag = format!("user_profile_v2_{target}_e{before_create}_6");
    assert!(
        redis
            .exists::<_, bool>(RedisKey::CacheV2Data(&new_tag).as_key())
            .await?
    );
    Ok(())
}
