use super::*;
use audit_regressions::cache_events;
use review_regressions::{
    admin, assert_error, create_user, database, wait_for_pg_waiters, PASSWORD,
};
use rhenium_infra::cache::RedisKey;
use std::sync::{Arc, Mutex};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    sync::{oneshot, watch},
};

type MidBatchRedis = (Option<String>, Option<i64>, Option<String>, Option<i64>);
type AfterSweepRedis = (
    Option<String>,
    Option<String>,
    Option<f64>,
    Option<i64>,
    Option<String>,
);
type HitSender = Arc<Mutex<Option<oneshot::Sender<()>>>>;

struct ResumeOnDrop {
    pid: u32,
    paused: bool,
}

impl ResumeOnDrop {
    fn signal(&self, sig: &str) -> TestResult {
        let ok = Command::new("kill")
            .args([sig, &self.pid.to_string()])
            .status()?
            .success();
        if !ok {
            return Err(format!("kill {sig} failed for pid {}", self.pid).into());
        }
        Ok(())
    }

    fn pause(pid: u32) -> TestResult<Self> {
        let guard = Self { pid, paused: true };
        guard.signal("-STOP")?;
        Ok(guard)
    }

    fn resume(&mut self) -> TestResult {
        if self.paused {
            self.signal("-CONT")?;
            self.paused = false;
        }
        Ok(())
    }
}

impl Drop for ResumeOnDrop {
    fn drop(&mut self) {
        if self.paused {
            let _ = self.signal("-CONT");
            self.paused = false;
        }
    }
}

struct TriggerProxyGuard {
    url: String,
    shutdown_tx: watch::Sender<bool>,
    accept_task: tokio::task::JoinHandle<()>,
}

impl Drop for TriggerProxyGuard {
    fn drop(&mut self) {
        let _ = self.shutdown_tx.send(true);
        self.accept_task.abort();
    }
}

fn notify_hit(hit_tx: &HitSender) {
    if let Ok(mut guard) = hit_tx.lock() {
        if let Some(tx) = guard.take() {
            let _ = tx.send(());
        }
    }
}

fn contains_needle(recent: &[u8], chunk: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() {
        return false;
    }
    let mut window = Vec::with_capacity(recent.len() + chunk.len());
    window.extend_from_slice(recent);
    window.extend_from_slice(chunk);
    window.windows(needle.len()).any(|w| w == needle)
}

async fn forward_until_needle(
    client: tokio::net::TcpStream,
    upstream: String,
    needle: Arc<[u8]>,
    hit_tx: HitSender,
    mut shutdown: watch::Receiver<bool>,
) {
    let Ok(server) = tokio::net::TcpStream::connect(&upstream).await else {
        return;
    };
    let (mut cr, mut cw) = client.into_split();
    let (mut sr, mut sw) = server.into_split();
    let s2c = tokio::spawn(async move {
        let _ = tokio::io::copy(&mut sr, &mut cw).await;
    });
    let mut buf = [0u8; 16_384];
    let mut recent = Vec::new();
    loop {
        let read = tokio::select! {
            _ = shutdown.wait_for(|done| *done) => break,
            res = cr.read(&mut buf) => res,
        };
        let Ok(n) = read else { break };
        if n == 0 || *shutdown.borrow() {
            break;
        }
        if contains_needle(&recent, &buf[..n], &needle) {
            notify_hit(&hit_tx);
            let _ = shutdown.wait_for(|done| *done).await;
            break;
        }
        if sw.write_all(&buf[..n]).await.is_err() {
            break;
        }
        recent.extend_from_slice(&buf[..n]);
        if recent.len() > needle.len() {
            recent.drain(..recent.len() - needle.len());
        }
    }
    s2c.abort();
}

async fn start_trigger_redis_proxy(
    redis_url: &str,
    needle: Vec<u8>,
) -> TestResult<(TriggerProxyGuard, oneshot::Receiver<()>)> {
    let (prefix, rest) = redis_url
        .split_once("@127.0.0.1:")
        .ok_or("unexpected Redis URL")?;
    let (port_str, suffix) = rest.split_once('/').ok_or("missing Redis DB suffix")?;
    let upstream = format!("127.0.0.1:{port_str}");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let proxy_port = listener.local_addr()?.port();
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let (hit_tx, hit_rx) = oneshot::channel();
    let hit_tx = Arc::new(Mutex::new(Some(hit_tx)));
    let needle: Arc<[u8]> = needle.into();
    let accept_task = tokio::spawn(async move {
        while let Ok((client, _)) = listener.accept().await {
            if *shutdown_rx.borrow() {
                break;
            }
            tokio::spawn(forward_until_needle(
                client,
                upstream.clone(),
                Arc::clone(&needle),
                Arc::clone(&hit_tx),
                shutdown_rx.clone(),
            ));
        }
    });
    let guard = TriggerProxyGuard {
        url: format!("{prefix}@127.0.0.1:{proxy_port}/{suffix}"),
        shutdown_tx,
        accept_task,
    };
    Ok((guard, hit_rx))
}

#[test]
#[ignore = "requires disposable PostgreSQL and RabbitMQ, redis-server and psql"]
fn two_api_processes_reject_stale_lease_publish_on_real_business_cache() -> TestResult {
    support::run_review(|f| Box::pin(run_two_api_stale_lease_business_cache(f)))
}

async fn run_two_api_stale_lease_business_cache(f: &mut Fixture) -> TestResult {
    let log_b = f.data_dir.join("stale-biz-api-b.log");
    let log_a = f.data_dir.join("stale-biz-api-a.log");
    f.start_api_with_log(false, &log_b)?;
    f.wait_until_healthy().await?;
    let pid_b = f.child.as_ref().ok_or("primary API missing")?.id();
    let opts = [
        ("CACHE_LOCK_LEASE_MS", "5000"),
        ("CACHE_LOCK_RENEW_INTERVAL_MS", "2000"),
        ("CACHE_LOADER_DEADLINE_MS", "15000"),
    ];
    let node_a = spawn_node(f, &log_a, &opts).await?;
    let pid_a = f.extra_children.last().ok_or("node A child missing")?.id();
    assert_ne!(pid_a, pid_b);

    let admin_client = admin(f).await?;
    let db = database(f).await?;
    let mut redis = support::redis_conn(f).await?;
    let tag = "languages_global_e1";
    let lock_key = RedisKey::CacheV2Lock(tag).as_key();
    let data_key = RedisKey::CacheV2Data(tag).as_key();
    assert!(!redis_exists(&mut redis, &data_key).await?);

    let mut barrier = db.begin().await?;
    sqlx::query("LOCK TABLE language IN ACCESS EXCLUSIVE MODE")
        .execute(&mut *barrier)
        .await?;
    let req_a = tokio::spawn({
        let (client, url) = (admin_client.clone(), format!("{node_a}/api/languages"));
        async move { client.get(url).send().await }
    });
    wait_for_pg_waiters(&db, "%FROM language WHERE is_enabled%", 1).await?;
    let token_a: String = redis::cmd("GET")
        .arg(&lock_key)
        .query_async(&mut redis)
        .await?;
    assert!(!token_a.is_empty(), "node A must hold the live Redis lock");

    let mut frozen_a = ResumeOnDrop::pause(pid_a)?;
    sqlx::query("UPDATE language SET name = 'Rust2' WHERE name = 'Rust'")
        .execute(&mut *barrier)
        .await?;
    barrier.commit().await?;

    let expired: bool = redis::cmd("PEXPIRE")
        .arg(&lock_key)
        .arg(1)
        .query_async(&mut redis)
        .await?;
    assert!(expired, "node A lock lease must exist before expiry");
    support::wait_until(async || Ok(!redis_exists(&mut redis, &lock_key).await?)).await?;

    let resp_b = get(&admin_client, f, "/api/languages").await?;
    assert!(has_language(&resp_b, "Rust2"));
    let published_by_b: String = redis::cmd("GET")
        .arg(&data_key)
        .query_async(&mut redis)
        .await?;
    assert!(published_by_b.contains("Rust2"));

    let owner_b_token = format!("takeover-owner-{}", Uuid::new_v4().simple());
    let acquired: Option<String> = redis::cmd("SET")
        .arg(&lock_key)
        .arg(&owner_b_token)
        .arg("NX")
        .arg("PX")
        .arg(5_000)
        .query_async(&mut redis)
        .await?;
    assert_eq!(acquired.as_deref(), Some("OK"));

    frozen_a.resume()?;
    let resp_a = tokio::time::timeout(REQUEST_TIMEOUT, req_a).await???;
    assert_eq!(resp_a.status(), StatusCode::OK);
    assert!(has_language(&resp_a.json::<Value>().await?, "Rust2"));

    let (data_after, lock_after): (String, Option<String>) = redis::pipe()
        .cmd("GET")
        .arg(&data_key)
        .cmd("GET")
        .arg(&lock_key)
        .query_async(&mut redis)
        .await?;
    assert_eq!(data_after, published_by_b);
    assert_eq!(lock_after.as_deref(), Some(owner_b_token.as_str()));

    let events_a = cache_events(&log_a, "languages_global")?;
    let events_b = cache_events(&log_b, "languages_global")?;
    assert!(
        events_a[5] >= 1,
        "node A must log stale_publish_rejections >= 1: {events_a:?}"
    );
    assert_eq!(events_b[0], 1, "node B must execute 1 business loader");
    println!("stale_lease_business_cache pid_a={pid_a} pid_b={pid_b} events_a={events_a:?} events_b={events_b:?}");
    Ok(())
}

#[test]
#[ignore = "requires disposable PostgreSQL and RabbitMQ, redis-server and psql"]
fn mid_batch_writer_exit_leaves_cleaned_and_pending_outbox_for_second_api_recovery() -> TestResult {
    support::run_review(|f| Box::pin(run_mid_batch_writer_exit_recovery(f)))
}

async fn run_mid_batch_writer_exit_recovery(f: &mut Fixture) -> TestResult {
    f.start_api(false)?;
    f.wait_until_healthy().await?;
    let pid_survivor = f.child.as_ref().ok_or("survivor API missing")?.id();
    let admin_client = admin(f).await?;
    let db = database(f).await?;
    let mut redis = support::redis_conn(f).await?;

    let mem_a = create_user(f, &admin_client, "mid_batch_user_a").await?;
    let mem_b = create_user(f, &admin_client, "mid_batch_user_b").await?;
    let other = create_user(f, &admin_client, "mid_batch_other").await?;
    assert!(mem_a.get() < mem_b.get());
    for (uid, role_id) in [(mem_a, 4), (mem_b, 4), (other, 6)] {
        let url = format!("{}/api/admin/users/{uid}/roles", f.base_url);
        envelope(
            admin_client.put(url).json(&json!({"role_ids": [role_id]})),
            StatusCode::OK,
        )
        .await?;
    }
    let client_a = login_client(f, "mid_batch_user_a").await?;
    let client_b = login_client(f, "mid_batch_user_b").await?;
    let client_other = login_client(f, "mid_batch_other").await?;
    let key_a = RedisKey::LoginUser(mem_a).as_key();
    let key_b = RedisKey::LoginUser(mem_b).as_key();
    let (token_a, token_b): (String, String) = redis::pipe()
        .cmd("GET")
        .arg(&key_a)
        .cmd("GET")
        .arg(&key_b)
        .query_async(&mut redis)
        .await?;

    let (proxy, hit_rx) =
        start_trigger_redis_proxy(&f.redis_url, format!("{key_b}\r\n").into_bytes()).await?;
    let writer_base = spawn_node(
        f,
        &f.data_dir.join("mid-batch-writer.log"),
        &[("REDIS_URL", proxy.url.as_str())],
    )
    .await?;
    let writer_idx = f.extra_children.len() - 1;
    let pid_writer = f.extra_children[writer_idx].id();
    assert_ne!(pid_writer, pid_survivor);

    let cron_key = RedisKey::LockCronJob("session_revocation_sweep").as_key();
    let cron_token = format!("hold-sweep-{}", Uuid::new_v4().simple());
    acquire_cron_hold(&mut redis, &cron_key, &cron_token).await?;

    let perms = get(&admin_client, f, "/api/admin/permissions").await?;
    let perm_id = perms["data"][0]["id"]
        .as_i64()
        .ok_or("seeded permission missing")?;
    let put_task = tokio::spawn({
        let (client, url) = (
            admin_client.clone(),
            format!("{writer_base}/api/admin/roles/4/permissions"),
        );
        async move {
            client
                .put(url)
                .json(&json!({"permission_ids": [perm_id]}))
                .send()
                .await
        }
    });
    tokio::time::timeout(REQUEST_TIMEOUT, hit_rx).await??;

    let (ua, fa, ub, fb): MidBatchRedis = redis::pipe()
        .cmd("GET")
        .arg(&key_a)
        .cmd("GET")
        .arg(RedisKey::UserMinEpoch(mem_a).as_key())
        .cmd("GET")
        .arg(&key_b)
        .cmd("GET")
        .arg(RedisKey::UserMinEpoch(mem_b).as_key())
        .query_async(&mut redis)
        .await?;
    assert_eq!((ua, fa), (None, Some(2)));
    assert_eq!((ub.as_deref(), fb), (Some(token_b.as_str()), Some(1)));
    assert_eq!(
        pending_outbox_users(&db).await?,
        vec![mem_a.get(), mem_b.get()]
    );
    assert!(!put_task.is_finished());

    f.extra_children[writer_idx].kill()?;
    reap_child(&mut f.extra_children[writer_idx]).await?;
    drop(proxy);
    assert!(
        put_task.await?.is_err(),
        "killed writer must not return 200"
    );
    assert_eq!(
        pending_outbox_users(&db).await?,
        vec![mem_a.get(), mem_b.get()]
    );

    let fresh_a = login_client(f, "mid_batch_user_a").await?;
    let fresh_token_a: String = redis::cmd("GET")
        .arg(&key_a)
        .query_async(&mut redis)
        .await?;
    assert_ne!(fresh_token_a, token_a);

    sqlx::query("UPDATE session_revocation_outbox SET next_retry_at = NOW() - INTERVAL '1 second'")
        .execute(&db)
        .await?;
    release_cron_hold(&mut redis, &cron_key, &cron_token).await?;

    tokio::time::timeout(Duration::from_secs(15), async {
        while !pending_outbox_users(&db).await?.is_empty() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        Ok::<_, sqlx::Error>(())
    })
    .await??;

    let (ub2, tb2, sb2, fb2, ua2): AfterSweepRedis = redis::pipe()
        .cmd("GET")
        .arg(&key_b)
        .cmd("GET")
        .arg(RedisKey::LoginToken(&token_b).as_key())
        .cmd("ZSCORE")
        .arg(RedisKey::OnlineTokenIndex.as_key())
        .arg(&token_b)
        .cmd("GET")
        .arg(RedisKey::UserMinEpoch(mem_b).as_key())
        .cmd("GET")
        .arg(&key_a)
        .query_async(&mut redis)
        .await?;
    assert_eq!((ub2, tb2, sb2, fb2), (None, None, None, Some(2)));
    assert_eq!(ua2.as_deref(), Some(fresh_token_a.as_str()));

    let me = format!("{}/api/users/me", f.base_url);
    assert_error(
        client_a.get(&me).send().await?,
        StatusCode::UNAUTHORIZED,
        "AUTH_TOKEN_EXPIRED",
    )
    .await?;
    assert_error(
        client_b.get(&me).send().await?,
        StatusCode::UNAUTHORIZED,
        "AUTH_TOKEN_EXPIRED",
    )
    .await?;
    assert_eq!(fresh_a.get(&me).send().await?.status(), StatusCode::OK);
    assert_eq!(client_other.get(&me).send().await?.status(), StatusCode::OK);
    println!(
        "mid_batch_writer_exit pid_writer={pid_writer} pid_survivor={pid_survivor} outbox=2->0"
    );
    Ok(())
}

fn has_language(body: &Value, expected: &str) -> bool {
    body["data"]
        .as_array()
        .is_some_and(|items| items.iter().any(|item| item["name"] == expected))
}

async fn login_client(f: &Fixture, username: &str) -> TestResult<Client> {
    authenticated_client(login(&f.client, &f.base_url, username, PASSWORD).await?).await
}

async fn redis_exists(
    redis: &mut redis::aio::MultiplexedConnection,
    key: &str,
) -> redis::RedisResult<bool> {
    redis::cmd("EXISTS").arg(key).query_async(redis).await
}

async fn acquire_cron_hold(
    redis: &mut redis::aio::MultiplexedConnection,
    key: &str,
    token: &str,
) -> TestResult {
    support::wait_until(async || {
        let got: Option<String> = redis::cmd("SET")
            .arg(key)
            .arg(token)
            .arg("NX")
            .arg("PX")
            .arg(15_000)
            .query_async(redis)
            .await?;
        Ok(got.as_deref() == Some("OK"))
    })
    .await
}

async fn release_cron_hold(
    redis: &mut redis::aio::MultiplexedConnection,
    key: &str,
    token: &str,
) -> redis::RedisResult<i32> {
    redis::Script::new(
        "if redis.call('GET', KEYS[1]) == ARGV[1] then return redis.call('DEL', KEYS[1]) end; return 0",
    )
    .key(key)
    .arg(token)
    .invoke_async(redis)
    .await
}

async fn pending_outbox_users(db: &PgPool) -> Result<Vec<i64>, sqlx::Error> {
    sqlx::query_scalar("SELECT user_id FROM session_revocation_outbox ORDER BY user_id")
        .fetch_all(db)
        .await
}
