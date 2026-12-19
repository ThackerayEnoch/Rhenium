use super::*;
use cutover_drills::start_pausable_redis_proxy;
use review_regressions::{
    admin, assert_error, create_user, database, wait_for_pg_waiters, PASSWORD,
};
use rhenium_infra::cache::RedisKey;
use tokio::sync::watch;

async fn wait_for_release(
    entered: PathBuf,
    release: PathBuf,
) -> rhenium_core::AppResult<Option<String>> {
    std::fs::write(&entered, "entered").map_err(rhenium_core::AppError::internal)?;
    tokio::time::timeout(Duration::from_secs(10), async {
        while !release.exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .map_err(rhenium_core::AppError::internal)?;
    Ok(Some("stale-a-value".to_owned()))
}

#[test]
#[ignore = "child process entry point for the two-process stale lease fixture"]
pub(crate) fn stale_lease_child_process() -> TestResult {
    let role = env::var("RHENIUM_STALE_ROLE")?;
    let redis_url = env::var("RHENIUM_STALE_REDIS_URL")?;
    let tag = env::var("RHENIUM_STALE_TAG")?;
    let entered = PathBuf::from(env::var("RHENIUM_STALE_ENTERED")?);
    let release = PathBuf::from(env::var("RHENIUM_STALE_RELEASE")?);
    let result_path = PathBuf::from(env::var("RHENIUM_STALE_RESULT")?);
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(async move {
        let client = redis::Client::open(redis_url)?;
        let manager = redis::aio::ConnectionManager::new(client).await?;
        let mut cfg = rhenium_infra::config::CacheConfig::default();
        if role == "stale_a" {
            cfg.lock_lease_ms = 5_000;
            cfg.lock_renew_interval_ms = 2_000;
            cfg.loader_deadline_ms = 15_000;
        }
        let cache = rhenium_infra::cache::CacheClient::new_with_config(manager, cfg);
        let spec = rhenium_infra::cache::CacheLoadSpec::new(
            &tag,
            "e1",
            15_000,
            (rhenium_core::ErrorCode::UserNotFound, "missing"),
            cfg,
        );
        if role == "stale_a" {
            let val = cache
                .get_or_load_locked(spec, move || wait_for_release(entered, release))
                .await?;
            let rej = cache.metrics().snapshot().stale_publish_rejections;
            std::fs::write(&result_path, format!("{val}|{rej}"))?;
        } else {
            let val = cache
                .get_or_load_locked(spec, || async { Ok(Some("owner-b-value".to_owned())) })
                .await?;
            let lease = cache
                .acquire_lock(RedisKey::CacheV2Lock(&tag), Duration::from_secs(5))
                .await?
                .ok_or("child B must acquire replacement lock")?;
            std::fs::write(&result_path, format!("{val}|{}", lease.token()))?;
        }
        Ok::<_, Box<dyn std::error::Error>>(())
    })
}

fn spawn_stale_child(
    f: &Fixture,
    role: &str,
    tag: &str,
    paths: &[&PathBuf; 3],
) -> TestResult<tokio::process::Child> {
    Ok(tokio::process::Command::new(env::current_exe()?)
        .args([
            "--exact",
            "fault_drills::stale_lease_child_process",
            "--ignored",
            "--nocapture",
        ])
        .env("RHENIUM_STALE_ROLE", role)
        .env("RHENIUM_STALE_REDIS_URL", &f.redis_url)
        .env("RHENIUM_STALE_TAG", tag)
        .env("RHENIUM_STALE_ENTERED", paths[0])
        .env("RHENIUM_STALE_RELEASE", paths[1])
        .env("RHENIUM_STALE_RESULT", paths[2])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()?)
}

#[test]
#[ignore = "requires dedicated PostgreSQL, Redis, and RabbitMQ fixtures"]
fn two_processes_reject_stale_lease_publish_and_preserve_takeover() -> TestResult {
    support::run_review(|f| Box::pin(run_two_process_stale_lease(f)))
}

async fn run_two_process_stale_lease(f: &mut Fixture) -> TestResult {
    let tag = format!("stale_two_proc_{}_e1", Uuid::new_v4().simple());
    let entered = f.data_dir.join("stale-a-entered");
    let release = f.data_dir.join("stale-a-release");
    let res_a = f.data_dir.join("stale-a-result");
    let res_b = f.data_dir.join("stale-b-result");
    let idx_a = f.cache_children.len();
    f.cache_children.push(spawn_stale_child(
        f,
        "stale_a",
        &tag,
        &[&entered, &release, &res_a],
    )?);
    support::wait_until(async || {
        if let Some(status) = f.cache_children[idx_a].try_wait()? {
            return Err(format!("child A exited prematurely with {status}").into());
        }
        Ok(entered.exists())
    })
    .await?;
    let mut redis = support::redis_conn(f).await?;
    let lock_key = RedisKey::CacheV2Lock(&tag).as_key();
    let expired: bool = redis::cmd("PEXPIRE")
        .arg(&lock_key)
        .arg(1)
        .query_async(&mut redis)
        .await?;
    assert!(expired, "child A must own a live lease before takeover");
    support::wait_until(async || {
        Ok(!redis::cmd("EXISTS")
            .arg(&lock_key)
            .query_async::<bool>(&mut redis)
            .await?)
    })
    .await?;
    let idx_b = f.cache_children.len();
    f.cache_children.push(spawn_stale_child(
        f,
        "owner_b",
        &tag,
        &[&entered, &release, &res_b],
    )?);
    assert!(
        tokio::time::timeout(REQUEST_TIMEOUT, f.cache_children[idx_b].wait())
            .await??
            .success()
    );
    let b_out = std::fs::read_to_string(&res_b)?;
    let (b_val, b_token) = b_out.trim().split_once('|').ok_or("bad child B output")?;
    assert_eq!(b_val, "owner-b-value");
    std::fs::write(&release, "go")?;
    assert!(
        tokio::time::timeout(REQUEST_TIMEOUT, f.cache_children[idx_a].wait())
            .await??
            .success()
    );
    let a_out = std::fs::read_to_string(&res_a)?;
    let (a_val, rejections) = a_out.trim().split_once('|').ok_or("bad child A output")?;
    assert_eq!(a_val, "owner-b-value");
    assert!(rejections.parse::<u64>()? >= 1);
    let (raw, owner): (String, Option<String>) = redis::pipe()
        .cmd("GET")
        .arg(RedisKey::CacheV2Data(&tag).as_key())
        .cmd("GET")
        .arg(&lock_key)
        .query_async(&mut redis)
        .await?;
    assert!(raw.contains("owner-b-value"));
    assert_eq!(owner.as_deref(), Some(b_token));
    Ok(())
}

struct LateLoginEnv<'a> {
    fixture: &'a Fixture,
    proxied_base: &'a str,
    pause_tx: &'a watch::Sender<bool>,
    admin: &'a Client,
    db: &'a PgPool,
}

async fn run_late_login_case(
    env: &LateLoginEnv<'_>,
    redis: &mut redis::aio::MultiplexedConnection,
    username: &str,
    with_newer_login: bool,
) -> TestResult {
    let uid = create_user(env.fixture, env.admin, username).await?;
    let mut barrier = env.db.begin().await?;
    sqlx::query("LOCK TABLE user_role IN ACCESS EXCLUSIVE MODE")
        .execute(&mut *barrier)
        .await?;
    let (client, target, user_owned) = (
        env.fixture.client.clone(),
        env.proxied_base.to_owned(),
        username.to_owned(),
    );
    let login_a = tokio::spawn(async move { login(&client, &target, &user_owned, PASSWORD).await });
    wait_for_pg_waiters(env.db, "%array_agg(r.code%user_role%", 1).await?;
    let _ = env.pause_tx.send(true);
    barrier.commit().await?;
    let mut tx = env.db.begin().await?;
    sqlx::query("SELECT id FROM user_account WHERE id=$1 FOR UPDATE")
        .bind(uid)
        .execute(&mut *tx)
        .await?;
    assert!(!login_a.is_finished());
    tx.commit().await?;
    envelope(
        env.admin
            .put(format!(
                "{}/api/admin/users/{uid}/roles",
                env.fixture.base_url
            ))
            .json(&json!({"role_ids": [6]})),
        StatusCode::OK,
    )
    .await?;
    let newer = if with_newer_login {
        let resp = login(
            &env.fixture.client,
            &env.fixture.base_url,
            username,
            PASSWORD,
        )
        .await?;
        assert_eq!(resp.status(), StatusCode::OK);
        let client_b = authenticated_client(resp).await?;
        let tok: String = redis::cmd("GET")
            .arg(RedisKey::LoginUser(uid).as_key())
            .query_async(redis)
            .await?;
        Some((client_b, tok))
    } else {
        None
    };
    let online_before: usize = redis::cmd("ZCARD")
        .arg(RedisKey::OnlineTokenIndex.as_key())
        .query_async(redis)
        .await?;
    let _ = env.pause_tx.send(false);
    let resp_a = login_a.await??;
    assert!(!resp_a.headers().contains_key(header::SET_COOKIE));
    assert_error(resp_a, StatusCode::UNAUTHORIZED, "AUTH_TOKEN_EXPIRED").await?;
    let cur: Option<String> = redis::cmd("GET")
        .arg(RedisKey::LoginUser(uid).as_key())
        .query_async(redis)
        .await?;
    if let Some((client_b, token_b)) = newer {
        assert_eq!(cur.as_deref(), Some(token_b.as_str()));
        let score: Option<f64> = redis::cmd("ZSCORE")
            .arg(RedisKey::OnlineTokenIndex.as_key())
            .arg(&token_b)
            .query_async(redis)
            .await?;
        assert!(score.is_some());
        for base in [env.fixture.base_url.as_str(), env.proxied_base] {
            assert_eq!(
                client_b
                    .get(format!("{base}/api/users/me"))
                    .send()
                    .await?
                    .status(),
                StatusCode::OK
            );
        }
    } else {
        assert!(cur.is_none());
        let (floor, online_after): (i64, usize) = redis::pipe()
            .cmd("GET")
            .arg(RedisKey::UserMinEpoch(uid).as_key())
            .cmd("ZCARD")
            .arg(RedisKey::OnlineTokenIndex.as_key())
            .query_async(redis)
            .await?;
        assert_eq!((floor, online_after), (1, online_before));
    }
    Ok(())
}

#[test]
#[ignore = "requires disposable PostgreSQL and RabbitMQ, redis-server and psql"]
fn two_api_processes_fence_late_login_with_and_without_newer_session() -> TestResult {
    support::run_review(|f| Box::pin(run_two_api_late_login(f)))
}

async fn run_two_api_late_login(f: &mut Fixture) -> TestResult {
    f.start_api(false)?;
    f.wait_until_healthy().await?;
    let proxy = start_pausable_redis_proxy(&f.redis_url).await?;
    let proxied = spawn_node(
        f,
        &f.data_dir.join("proxied-api.log"),
        &[("REDIS_URL", proxy.url.as_str())],
    )
    .await?;
    let admin_client = admin(f).await?;
    let db = database(f).await?;
    let mut redis = support::redis_conn(f).await?;
    let ctx = LateLoginEnv {
        fixture: f,
        proxied_base: &proxied,
        pause_tx: &proxy.pause_tx,
        admin: &admin_client,
        db: &db,
    };
    run_late_login_case(&ctx, &mut redis, "late_login_with_b", true).await?;
    run_late_login_case(&ctx, &mut redis, "late_login_no_b", false).await
}

#[test]
#[ignore = "requires disposable PostgreSQL and RabbitMQ, redis-server and psql"]
fn second_api_instance_completes_partial_role_permission_revocation_outbox() -> TestResult {
    support::run_review(|f| Box::pin(run_partial_role_perm_sweep(f)))
}

async fn run_partial_role_perm_sweep(f: &mut Fixture) -> TestResult {
    f.start_api(false)?;
    f.wait_until_healthy().await?;
    let node_b = spawn_node(f, &f.data_dir.join("sweep-node-b.log"), &[]).await?;
    let admin_client = admin(f).await?;
    let db = database(f).await?;
    let mut redis = support::redis_conn(f).await?;
    let mem_a = create_user(f, &admin_client, "perm_member_a").await?;
    let mem_b = create_user(f, &admin_client, "perm_member_b").await?;
    let other = create_user(f, &admin_client, "perm_unrelated").await?;
    for (uid, role_id) in [(mem_a, 4), (mem_b, 4), (other, 6)] {
        envelope(
            admin_client
                .put(format!("{}/api/admin/users/{uid}/roles", f.base_url))
                .json(&json!({"role_ids": [role_id]})),
            StatusCode::OK,
        )
        .await?;
    }
    let client_a =
        authenticated_client(login(&f.client, &f.base_url, "perm_member_a", PASSWORD).await?)
            .await?;
    let client_b =
        authenticated_client(login(&f.client, &f.base_url, "perm_member_b", PASSWORD).await?)
            .await?;
    let client_other =
        authenticated_client(login(&f.client, &f.base_url, "perm_unrelated", PASSWORD).await?)
            .await?;
    let key_a = RedisKey::LoginUser(mem_a).as_key();
    let token_a: String = redis::cmd("GET")
        .arg(&key_a)
        .query_async(&mut redis)
        .await?;
    redis::pipe()
        .atomic()
        .cmd("DEL")
        .arg(&key_a)
        .ignore()
        .cmd("HSET")
        .arg(&key_a)
        .arg("fault")
        .arg("1")
        .ignore()
        .query_async::<()>(&mut redis)
        .await?;
    let perms = get(&admin_client, f, "/api/admin/permissions").await?;
    let perm_id = perms["data"][0]["id"]
        .as_i64()
        .ok_or("seeded permission missing")?;
    envelope(
        admin_client
            .put(format!("{}/api/admin/roles/4/permissions", f.base_url))
            .json(&json!({"permission_ids": [perm_id]})),
        StatusCode::OK,
    )
    .await?;
    let remaining: Vec<i64> =
        sqlx::query_scalar("SELECT user_id FROM session_revocation_outbox ORDER BY user_id")
            .fetch_all(&db)
            .await?;
    assert_eq!(remaining, vec![mem_a.get()]);
    assert_eq!(
        client_b
            .get(format!("{node_b}/api/users/me"))
            .send()
            .await?
            .status(),
        StatusCode::UNAUTHORIZED
    );
    f.stop_api_with_sigterm().await?;
    redis::pipe()
        .atomic()
        .cmd("DEL")
        .arg(&key_a)
        .ignore()
        .cmd("SET")
        .arg(&key_a)
        .arg(&token_a)
        .ignore()
        .query_async::<()>(&mut redis)
        .await?;
    let fresh_b =
        authenticated_client(login(&f.client, &node_b, "perm_member_b", PASSWORD).await?).await?;
    sqlx::query("UPDATE session_revocation_outbox SET next_retry_at = NOW() - INTERVAL '1 second'")
        .execute(&db)
        .await?;
    tokio::time::timeout(Duration::from_secs(15), async {
        while sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM session_revocation_outbox")
            .fetch_one(&db)
            .await?
            != 0
        {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        Ok::<_, sqlx::Error>(())
    })
    .await??;
    let (user_a, tok_a, score_a): (Option<String>, Option<String>, Option<f64>) = redis::pipe()
        .cmd("GET")
        .arg(&key_a)
        .cmd("GET")
        .arg(RedisKey::LoginToken(&token_a).as_key())
        .cmd("ZSCORE")
        .arg(RedisKey::OnlineTokenIndex.as_key())
        .arg(&token_a)
        .query_async(&mut redis)
        .await?;
    assert_eq!((user_a, tok_a, score_a), (None, None, None));
    assert_error(
        client_a
            .get(format!("{node_b}/api/users/me"))
            .send()
            .await?,
        StatusCode::UNAUTHORIZED,
        "AUTH_TOKEN_EXPIRED",
    )
    .await?;
    assert_eq!(
        fresh_b
            .get(format!("{node_b}/api/users/me"))
            .send()
            .await?
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        client_other
            .get(format!("{node_b}/api/users/me"))
            .send()
            .await?
            .status(),
        StatusCode::OK
    );
    Ok(())
}
