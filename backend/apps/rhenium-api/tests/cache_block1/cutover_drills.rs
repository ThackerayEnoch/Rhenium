use super::*;
use review_regressions::{admin, create_user, database, wait_for_pg_waiters};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    sync::watch,
};

pub(super) struct ProxyGuard {
    pub(super) url: String,
    pub(super) pause_tx: watch::Sender<bool>,
    shutdown_tx: watch::Sender<bool>,
    accept_task: tokio::task::JoinHandle<()>,
}

impl Drop for ProxyGuard {
    fn drop(&mut self) {
        let _ = self.pause_tx.send(false);
        let _ = self.shutdown_tx.send(true);
        self.accept_task.abort();
    }
}

async fn forward_pausable(
    client: tokio::net::TcpStream,
    upstream: String,
    mut rx: watch::Receiver<bool>,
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
    let mut buf = [0u8; 4096];
    loop {
        let read = tokio::select! {
            _ = shutdown.wait_for(|done| *done) => break,
            res = cr.read(&mut buf) => res,
        };
        let Ok(n) = read else { break };
        if n == 0 || *shutdown.borrow() {
            break;
        }
        if *rx.borrow() {
            tokio::select! {
                _ = shutdown.wait_for(|done| *done) => break,
                res = rx.wait_for(|paused| !*paused) => if res.is_err() { break; }
            }
        }
        if sw.write_all(&buf[..n]).await.is_err() {
            break;
        }
    }
    s2c.abort();
}

pub(super) async fn start_pausable_redis_proxy(redis_url: &str) -> TestResult<ProxyGuard> {
    let (prefix, rest) = redis_url
        .split_once("@127.0.0.1:")
        .ok_or("unexpected Redis URL")?;
    let (port_str, suffix) = rest.split_once('/').ok_or("missing Redis DB suffix")?;
    let upstream = format!("127.0.0.1:{port_str}");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let proxy_port = listener.local_addr()?.port();
    let (pause_tx, pause_rx) = watch::channel(false);
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let accept_task = tokio::spawn(async move {
        while let Ok((client, _)) = listener.accept().await {
            if *shutdown_rx.borrow() {
                break;
            }
            tokio::spawn(forward_pausable(
                client,
                upstream.clone(),
                pause_rx.clone(),
                shutdown_rx.clone(),
            ));
        }
    });
    Ok(ProxyGuard {
        url: format!("{prefix}@127.0.0.1:{proxy_port}/{suffix}"),
        pause_tx,
        shutdown_tx,
        accept_task,
    })
}

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn drain_deadline_fences_all_transition_modes() -> TestResult {
    let dir = env::temp_dir().join(format!("rhenium-drain-deadline-{}", Uuid::new_v4()));
    std::fs::create_dir(&dir)?;
    let _guard = TempDirGuard(dir.clone());
    write_probe(
        &dir.join("date"),
        "case \"$DRAIN_CASE\" in
           before) if [ -e clock-started ]; then printf '2000\\n'; else touch clock-started; printf '1000\\n'; fi ;;
           late) if [ -e probed ]; then printf '2000\\n'; else printf '1000\\n'; fi ;;
           *) printf '1000\\n' ;;
         esac\n",
    )?;
    write_probe(&dir.join("outbox"), "touch checked-outbox\nprintf '0\\n'\n")?;
    write_probe(&dir.join("follow-up"), "touch followed-up\n")?;
    write_probe(&dir.join("bypass"), "touch bypassed\n")?;
    let path = env::join_paths(std::iter::once(dir.clone()).chain(env::split_paths(
        &env::var_os("PATH").ok_or("PATH missing")?,
    )))?;
    for (mode, pool, fields, follow_up) in [
        (
            "cutover",
            "legacy",
            "legacy_ingress_active=0\\nlegacy_nodes=0\\nlegacy_in_flight=0\\nlegacy_revoking_writes=0\\n",
            "Cutover gate passed",
        ),
        (
            "emergency-downgrade",
            "post-0006",
            "new_pool_writes_active=0\\nnew_pool_in_flight_writes=0\\n",
            "Emergency downgrade checks passed",
        ),
        (
            "reupgrade",
            "legacy",
            "legacy_ingress_active=0\\nlegacy_nodes=0\\nlegacy_in_flight=0\\nlegacy_revoking_writes=0\\n",
            "Re-upgrade checks passed",
        ),
    ] {
        let (_, partial_fields) = fields.split_once("\\n").ok_or("drain evidence missing a line")?;
        for (case, code) in [("before", 1), ("late", 1), ("timely", 0), ("stuck", 1), ("missing", 2)] {
            for marker in ["clock-started", "probed", "checked-outbox", "followed-up", "bypassed"] {
                let path = dir.join(marker);
                if path.exists() {
                    std::fs::remove_file(path)?;
                }
            }
            let output = match case {
                "stuck" => "exec sleep 10".to_owned(),
                "missing" => format!("printf '{partial_fields}'"),
                _ => format!("printf '{fields}'"),
            };
            write_probe(
                &dir.join("drain"),
                &format!("test \"$*\" = '--mode {mode} --target-pool {pool}' || exit 2\ntouch probed\n{output}\n"),
            )?;
            let result = Command::new("timeout")
                .args(["4s", "bash"])
                .arg(repo_path("scripts/cache-cutover-gate.sh"))
                .arg(mode)
                .current_dir(&dir)
                .env("PATH", &path)
                .env("DRAIN_CASE", case)
                .env("CACHE_CUTOVER_DRAIN_PROBE", dir.join("drain"))
                .env("CACHE_CUTOVER_NEW_POOL_DRAIN_PROBE", dir.join("drain"))
                .env("CACHE_CUTOVER_OUTBOX_PROBE", dir.join("outbox"))
                .env("CACHE_CUTOVER_CLEANUP_PROBE", dir.join("follow-up"))
                .env("CACHE_CUTOVER_REUPGRADE_PROBE", dir.join("follow-up"))
                .env("CACHE_CUTOVER_SET_BYPASS", dir.join("bypass"))
                .env("CACHE_CUTOVER_TIMEOUT_SECS", "1")
                .env("CACHE_CUTOVER_POLL_SECS", "1")
                .output()?;
            let stderr = String::from_utf8(result.stderr)?;
            assert_eq!(result.status.code(), Some(code), "{mode} {case}: {stderr}");
            if code == 1 {
                assert!(stderr.contains("drain deadline expired"), "{mode} {case}: {stderr}");
            }
            let continued = code == 0 && mode != "cutover";
            assert_eq!(dir.join("probed").exists(), case != "before", "{mode} {case}");
            assert_eq!(dir.join("bypassed").exists(), mode == "emergency-downgrade");
            assert_eq!(dir.join("checked-outbox").exists(), continued, "{mode} {case}");
            assert_eq!(dir.join("followed-up").exists(), continued, "{mode} {case}");
            assert_eq!(String::from_utf8(result.stdout)?.contains(follow_up), code == 0, "{mode} {case}");
        }
    }
    Ok(())
}

#[test]
fn reupgrade_gate_requires_legacy_drain_empty_outbox_and_runs_reupgrade_probe() -> TestResult {
    let dir = env::temp_dir().join(format!("rhenium-reupgrade-{}", Uuid::new_v4()));
    std::fs::create_dir(&dir)?;
    let _guard = TempDirGuard(dir.clone());
    let legacy = dir.join("legacy");
    let outbox = dir.join("outbox");
    let reupgrade = dir.join("reupgrade");
    let ran = dir.join("reupgrade-args");
    write_probe(&reupgrade, "printf '%s\\n' \"$*\" > \"$REUPGRADE_OUT\"\n")?;
    let run = || -> TestResult<Option<i32>> {
        Ok(Command::new("bash")
            .arg(repo_path("scripts/cache-cutover-gate.sh"))
            .arg("reupgrade")
            .env("CACHE_CUTOVER_DRAIN_PROBE", &legacy)
            .env("CACHE_CUTOVER_OUTBOX_PROBE", &outbox)
            .env("CACHE_CUTOVER_REUPGRADE_PROBE", &reupgrade)
            .env("CACHE_CUTOVER_TIMEOUT_SECS", "1")
            .env("CACHE_CUTOVER_POLL_SECS", "1")
            .env("REUPGRADE_OUT", &ran)
            .output()?
            .status
            .code())
    };
    let busy = "printf 'legacy_ingress_active=0\\nlegacy_nodes=1\\nlegacy_in_flight=0\\nlegacy_revoking_writes=0\\n'\n";
    let clear = "test \"$*\" = '--mode reupgrade --target-pool legacy' || exit 2\nprintf 'legacy_ingress_active=0\\nlegacy_nodes=0\\nlegacy_in_flight=0\\nlegacy_revoking_writes=0\\n'\n";
    write_probe(&legacy, busy)?;
    write_probe(&outbox, "printf '0\\n'\n")?;
    assert_eq!(run()?, Some(1));
    assert!(!ran.exists());
    write_probe(&legacy, clear)?;
    write_probe(&outbox, "printf '2\\n'\n")?;
    assert_eq!(run()?, Some(1));
    assert!(!ran.exists());
    write_probe(&outbox, "printf '0\\n'\n")?;
    assert_eq!(run()?, Some(0));
    assert_eq!(
        std::fs::read_to_string(&ran)?.trim(),
        "--purge-prefix rhenium:cache:v2:* --advance-singleton-epochs --evict-unversioned-session-when-user-session-epoch-at-least 1"
    );
    Ok(())
}

async fn run_live_legacy_write_gate(
    f: &mut Fixture,
    db: &PgPool,
) -> TestResult<(Option<i32>, i64, usize)> {
    let mut nodes = 0;
    for child in &mut f.extra_children {
        if child.try_wait()?.is_none() {
            nodes += 1;
        }
    }
    let writes: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_stat_activity WHERE datname=current_database()
         AND pid<>pg_backend_pid() AND wait_event_type='Lock' AND query LIKE '%FROM user_account WHERE id=$1 FOR UPDATE%'",
    )
    .fetch_one(db)
    .await?;
    let probe = f.data_dir.join("live-legacy-write-probe");
    write_probe(
        &probe,
        &format!(
            "test \"$*\" = '--mode cutover --target-pool legacy' || exit 2\nprintf 'legacy_ingress_active=0\\nlegacy_nodes={nodes}\\nlegacy_in_flight=0\\nlegacy_revoking_writes={writes}\\n'\n"
        ),
    )?;
    let out = tokio::time::timeout(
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
    .await??;
    Ok((out.status.code(), writes, nodes))
}

#[test]
#[ignore = "requires E2E_LEGACY_API_BIN, disposable PostgreSQL and RabbitMQ, redis-server, and psql"]
fn legacy_cutover_aborts_on_real_paused_legacy_revoking_write_then_succeeds() -> TestResult {
    let legacy = support::legacy_api_binary()?;
    support::run_review(|f| Box::pin(run_paused_legacy_write(f, legacy)))
}

async fn run_paused_legacy_write(f: &mut Fixture, legacy: PathBuf) -> TestResult {
    f.start_api_with_cache_bypass()?;
    f.wait_until_healthy().await?;
    let admin_client = admin(f).await?;
    let target = create_user(f, &admin_client, "legacy_write_target").await?;
    let legacy_a = f.start_review_node(&legacy, false).await?;
    let legacy_admin =
        authenticated_client(login(&f.client, &legacy_a, ADMIN_USERNAME, ADMIN_PASSWORD).await?)
            .await?;
    let db = database(f).await?;
    let mut lock_tx = db.begin().await?;
    sqlx::query("SELECT id FROM user_account WHERE id=$1 FOR UPDATE")
        .bind(target)
        .execute(&mut *lock_tx)
        .await?;
    let write_task = tokio::spawn({
        let url = format!("{legacy_a}/api/admin/users/{target}/roles");
        async move {
            legacy_admin
                .put(url)
                .json(&json!({"role_ids": [6]}))
                .send()
                .await
        }
    });
    wait_for_pg_waiters(&db, "%FROM user_account WHERE id=$1 FOR UPDATE%", 1).await?;
    assert_eq!(run_live_legacy_write_gate(f, &db).await?, (Some(1), 1, 1));
    lock_tx.commit().await?;
    assert_eq!(write_task.await??.status(), StatusCode::OK);
    for child in &mut f.extra_children {
        child.kill()?;
        reap_child(child).await?;
    }
    assert_eq!(run_live_legacy_write_gate(f, &db).await?, (Some(0), 0, 0));
    Ok(())
}
