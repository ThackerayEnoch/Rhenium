use super::*;
use std::{future::Future, pin::Pin};
use tokio::io::AsyncWriteExt;

pub(crate) struct Fixture {
    admin_url: String,
    pub(crate) database_url: String,
    pub(crate) database_name: String,
    pub(crate) database_attempted: bool,
    pub(crate) redis_url: String,
    redis_process: Option<tokio::process::Child>,
    pub(crate) rabbit_base_url: String,
    pub(crate) rabbit_vhost: String,
    pub(crate) vhost_attempted: bool,
    pub(crate) management_client: Client,
    pub(crate) management_url: String,
    pub(crate) rabbit_user: String,
    pub(crate) rabbit_password: String,
    pub(crate) data_dir: PathBuf,
    pub(crate) bind_addr: SocketAddr,
    pub(crate) base_url: String,
    pub(crate) client: Client,
    pub(crate) child: Option<Child>,
    pub(crate) extra_children: Vec<Child>,
    pub(crate) cache_children: Vec<tokio::process::Child>,
    pub(crate) mq: Option<MqClient>,
}
impl Fixture {
    pub(crate) fn new() -> TestResult<Self> {
        let id = Uuid::new_v4().simple().to_string();
        let database_name = format!("rhenium_e2e_{id}");
        let rabbit_vhost = format!("rhenium_e2e_{id}");
        let admin_url = env::var("E2E_PG_ADMIN_URL")?;
        let database_url = replace_database(&admin_url, &database_name)?;
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let bind_addr = listener.local_addr()?;
        if bind_addr.port() == 8080 {
            return Err("E2E must not bind port 8080".into());
        }
        drop(listener);
        let amqp_base = env::var("E2E_AMQP_BASE_URL")?;
        let rabbit_base_url = format!(
            "{}/{}",
            amqp_base.trim_end_matches('/'),
            urlencoding_path(&rabbit_vhost)
        );
        let data_dir = env::temp_dir().join(format!("rhenium-api-e2e-{id}"));
        Ok(Self {
            admin_url,
            database_url,
            database_name,
            database_attempted: false,
            redis_url: String::new(),
            redis_process: None,
            rabbit_base_url,
            rabbit_vhost,
            vhost_attempted: false,
            management_client: Client::builder().timeout(REQUEST_TIMEOUT).build()?,
            management_url: env::var("E2E_RABBITMQ_MGMT_URL")?,
            rabbit_user: env_or_default("E2E_RABBITMQ_USER", "rhenium"),
            rabbit_password: env_or_default("E2E_RABBITMQ_PASS", "rhenium_mq_pass"),
            data_dir,
            bind_addr,
            base_url: format!("http://{bind_addr}"),
            client: Client::builder().timeout(REQUEST_TIMEOUT).build()?,
            child: None,
            extra_children: Vec::new(),
            cache_children: Vec::new(),
            mq: None,
        })
    }
    async fn database_ddl(&self, sql: &str) -> TestResult {
        tokio::time::timeout(REQUEST_TIMEOUT, async {
            let mut child = tokio::process::Command::new("psql")
                .args(["-X", "-v", "ON_ERROR_STOP=1", "-v"])
                .arg(format!("db={}", self.database_name))
                .arg("-d")
                .arg(&self.admin_url)
                .args(["-f", "-"])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .kill_on_drop(true)
                .spawn()?;
            let mut input = child.stdin.take().ok_or("psql stdin unavailable")?;
            input.write_all(sql.as_bytes()).await?;
            input.write_all(b"\n").await?;
            drop(input);
            if !child.wait().await?.success() {
                return Err("isolated database DDL failed".into());
            }
            Ok(())
        })
        .await?
    }

    pub(crate) async fn prepare(&mut self) -> TestResult {
        self.database_attempted = true;
        self.database_ddl(r#"CREATE DATABASE :"db";"#).await?;
        let database = PgPoolOptions::new()
            .max_connections(2)
            .acquire_timeout(REQUEST_TIMEOUT)
            .connect(&self.database_url)
            .await?;
        for path in [
            "db/migrations/0001_init.sql",
            "db/migrations/0002_submission_judge_version.sql",
            "db/migrations/0003_submission_intermediate_idx.sql",
            "db/migrations/0004_problem_judge_case_mode.sql",
            "db/migrations/0005_problem_id_start_1000.sql",
            "db/migrations/0006_cache_version_epochs.sql",
            "db/migrations/0007_submission_user_problem_idx.sql",
            "db/migrations/0008_user_fixed_initial_password.sql",
            "db/seed/001_init_rbac_languages.sql",
        ] {
            let sql = tokio::fs::read_to_string(repo_path(path)).await?;
            sqlx::raw_sql(AssertSqlSafe(sql)).execute(&database).await?;
        }
        database.close().await;
        tokio::fs::create_dir_all(&self.data_dir).await?;
        self.start_isolated_redis().await?;
        self.vhost_attempted = true;
        ensure_success(
            self.management_client
                .put(self.vhost_url())
                .basic_auth(&self.rabbit_user, Some(&self.rabbit_password))
                .send()
                .await?,
            "create isolated vhost",
        )
        .await?;
        ensure_success(
            self.management_client
                .put(format!(
                    "{}/api/permissions/{}/{}",
                    self.management_url.trim_end_matches('/'),
                    urlencoding_path(&self.rabbit_vhost),
                    urlencoding_path(&self.rabbit_user)
                ))
                .basic_auth(&self.rabbit_user, Some(&self.rabbit_password))
                .json(&json!({"configure":".*","write":".*","read":".*"}))
                .send()
                .await?,
            "grant isolated vhost",
        )
        .await?;
        Ok(())
    }

    async fn start_isolated_redis(&mut self) -> TestResult {
        let socket = TcpListener::bind("127.0.0.1:0")?;
        let port = socket.local_addr()?.port();
        let password = Uuid::new_v4().simple().to_string();
        drop(socket);
        let mut process = tokio::process::Command::new("redis-server")
            .args(["--bind", "127.0.0.1", "--port", &port.to_string()])
            .args([
                "--requirepass",
                &password,
                "--save",
                "",
                "--appendonly",
                "no",
            ])
            .current_dir(&self.data_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()?;
        let url = format!("redis://:{password}@127.0.0.1:{port}/0");
        let client = redis::Client::open(url.as_str())?;
        tokio::time::timeout(REQUEST_TIMEOUT, async {
            loop {
                if let Some(status) = process.try_wait()? {
                    return Err(format!("isolated Redis exited with {status}").into());
                }
                if client.get_multiplexed_async_connection().await.is_ok() {
                    return Ok::<_, Box<dyn std::error::Error>>(());
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        })
        .await??;
        self.redis_url = url;
        self.redis_process = Some(process);
        Ok(())
    }

    pub(crate) fn start_api(&mut self, restart: bool) -> TestResult {
        self.start_primary(restart, true, None)
    }

    pub(crate) fn start_api_with_log(
        &mut self,
        restart: bool,
        log_path: &std::path::Path,
    ) -> TestResult {
        self.start_primary(restart, true, Some(log_path))
    }

    pub(crate) fn start_api_with_cache_bypass(&mut self) -> TestResult {
        self.start_primary(false, false, None)
    }

    fn start_primary(
        &mut self,
        restart: bool,
        v2_reads: bool,
        log: Option<&std::path::Path>,
    ) -> TestResult {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_rhenium-api"));
        cmd.env_remove("RHENIUM_CONFIG")
            .env("DATABASE_URL", &self.database_url)
            .env("REDIS_URL", &self.redis_url)
            .env("AMQP_URL", &self.rabbit_base_url)
            .env("DATA_DIR", &self.data_dir)
            .env("API_BIND_ADDR", self.bind_addr.to_string())
            .env("SUBMISSION_COOLDOWN_SECS", "0")
            .env(
                "CACHE_V2_READ_ENABLED",
                if v2_reads { "true" } else { "false" },
            )
            .env("RHENIUM_BOOTSTRAP_ADMIN_USERNAME", ADMIN_USERNAME)
            .env(
                "RHENIUM_BOOTSTRAP_ADMIN_PASSWORD",
                if restart {
                    "E2e-bootstrap-Password-99!"
                } else {
                    ADMIN_PASSWORD
                },
            )
            .stdin(Stdio::null());
        if let Some(log) = log {
            let output = std::fs::File::create(log)?;
            cmd.env("RUST_LOG", "info")
                .stderr(output.try_clone()?)
                .stdout(output);
        } else {
            cmd.stderr(Stdio::null()).stdout(Stdio::null());
        }
        self.child = Some(cmd.spawn()?);
        Ok(())
    }

    pub(crate) async fn wait_until_healthy(&self) -> TestResult {
        tokio::time::timeout(STARTUP_TIMEOUT, async {
            loop {
                if is_healthy(&self.client, &self.base_url).await {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        })
        .await?;
        Ok(())
    }

    pub(crate) async fn start_review_node(
        &mut self,
        bin: &std::path::Path,
        v2_reads: bool,
    ) -> TestResult<String> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let address = listener.local_addr()?;
        drop(listener);
        self.extra_children.push(
            Command::new(bin)
                .env_remove("RHENIUM_CONFIG")
                .env("DATABASE_URL", &self.database_url)
                .env("REDIS_URL", &self.redis_url)
                .env("AMQP_URL", &self.rabbit_base_url)
                .env("DATA_DIR", &self.data_dir)
                .env("API_BIND_ADDR", address.to_string())
                .env(
                    "CACHE_V2_READ_ENABLED",
                    if v2_reads { "true" } else { "false" },
                )
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()?,
        );
        let base = format!("http://{address}");
        tokio::time::timeout(STARTUP_TIMEOUT, async {
            while !is_healthy(&self.client, &base).await {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await?;
        Ok(base)
    }
    pub(crate) async fn stop_api_with_sigterm(&mut self) -> TestResult {
        let Some(child) = self.child.as_mut() else {
            return Ok(());
        };
        let status = tokio::time::timeout(
            REQUEST_TIMEOUT,
            tokio::process::Command::new("kill")
                .arg("-TERM")
                .arg(child.id().to_string())
                .status(),
        )
        .await??;
        if !status.success() {
            return Err("SIGTERM failed".into());
        }
        let status = tokio::time::timeout(Duration::from_secs(12), async {
            loop {
                if let Some(status) = child.try_wait()? {
                    return Ok::<_, std::io::Error>(status);
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await??;
        self.child = None;
        assert!(
            status.success(),
            "API must shut down gracefully after SIGTERM"
        );
        Ok(())
    }
    pub(crate) fn vhost_url(&self) -> String {
        format!(
            "{}/api/vhosts/{}",
            self.management_url.trim_end_matches('/'),
            urlencoding_path(&self.rabbit_vhost)
        )
    }
    pub(crate) async fn flush_redis(&self) -> TestResult {
        let client = redis::Client::open(self.redis_url.as_str())?;
        let mut connection = client.get_multiplexed_async_connection().await?;
        redis::cmd("FLUSHDB")
            .query_async::<()>(&mut connection)
            .await?;
        Ok(())
    }
    pub(crate) async fn cleanup(&mut self) -> TestResult {
        let mut failures = Vec::new();
        for mut child in self.cache_children.drain(..) {
            if child.try_wait().ok().flatten().is_none() && child.start_kill().is_err() {
                failures.push("kill cache helper process");
            }
            if !matches!(
                tokio::time::timeout(REQUEST_TIMEOUT, child.wait()).await,
                Ok(Ok(_))
            ) {
                failures.push("reap cache helper process");
            }
        }
        for mut child in self.extra_children.drain(..) {
            if child.try_wait().ok().flatten().is_none() {
                if child.kill().is_err() {
                    failures.push("kill extra API process");
                }
                if !matches!(
                    tokio::time::timeout(REQUEST_TIMEOUT, reap_child(&mut child)).await,
                    Ok(Ok(()))
                ) {
                    failures.push("reap extra API process");
                }
            }
        }
        if let Some(mut child) = self.child.take() {
            match child.try_wait() {
                Ok(Some(_)) => {}
                Ok(None) => {
                    if child.kill().is_err() {
                        failures.push("kill API");
                    }
                    if !matches!(
                        tokio::time::timeout(REQUEST_TIMEOUT, reap_child(&mut child)).await,
                        Ok(Ok(()))
                    ) {
                        failures.push("reap API");
                    }
                }
                Err(_) => failures.push("inspect API process"),
            }
        }
        if let Some(mq) = self.mq.take() {
            if !matches!(
                tokio::time::timeout(
                    REQUEST_TIMEOUT,
                    mq.connection().close(200, "E2E cleanup".into()),
                )
                .await,
                Ok(Ok(()))
            ) {
                failures.push("close MQ");
            }
        }
        if let Some(mut child) = self.redis_process.take() {
            if !matches!(
                tokio::time::timeout(REQUEST_TIMEOUT, child.kill()).await,
                Ok(Ok(()))
            ) {
                failures.push("stop isolated Redis");
            }
        }
        if self.vhost_attempted {
            match self
                .management_client
                .delete(self.vhost_url())
                .basic_auth(&self.rabbit_user, Some(&self.rabbit_password))
                .send()
                .await
            {
                Ok(r) if r.status().is_success() || r.status() == StatusCode::NOT_FOUND => {}
                _ => failures.push("delete vhost"),
            }
        }
        if self.database_attempted
            && self
                .database_ddl(r#"DROP DATABASE IF EXISTS :"db" WITH (FORCE);"#)
                .await
                .is_err()
        {
            failures.push("drop database");
        }
        match tokio::time::timeout(REQUEST_TIMEOUT, tokio::fs::remove_dir_all(&self.data_dir)).await
        {
            Ok(Ok(())) => {}
            Ok(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => {}
            _ => failures.push("remove DATA_DIR"),
        }
        if failures.is_empty() {
            Ok(())
        } else {
            Err(format!("cleanup incomplete: {}", failures.join(", ")).into())
        }
    }
}

pub(super) fn legacy_api_binary() -> TestResult<PathBuf> {
    let path = PathBuf::from(env::var("E2E_LEGACY_API_BIN")?);
    Ok(path.canonicalize()?)
}

type Journey<'a> = Pin<Box<dyn Future<Output = TestResult> + 'a>>;
pub(super) fn run_review(
    journey: impl for<'a> FnOnce(&'a mut Fixture) -> Journey<'a>,
) -> TestResult {
    let runtime = tokio::runtime::Runtime::new()?;
    let _guard = runtime.enter();
    let mut fixture = Fixture::new()?;
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        runtime.block_on(async {
            tokio::time::timeout(Duration::from_secs(90), fixture.prepare()).await??;
            tokio::time::timeout(Duration::from_secs(90), journey(&mut fixture)).await?
        })
    }));
    let cleanup = runtime.block_on(fixture.cleanup());
    runtime.shutdown_timeout(Duration::from_secs(2));
    match outcome {
        Ok(result) => result.and(cleanup),
        Err(panic) => {
            if let Err(error) = cleanup {
                eprintln!("isolated Block 1 fixture cleanup failed: {error}");
            }
            std::panic::resume_unwind(panic)
        }
    }
}

pub(super) async fn redis_conn(fixture: &Fixture) -> TestResult<redis::aio::MultiplexedConnection> {
    let client = redis::Client::open(fixture.redis_url.as_str())?;
    Ok(client.get_multiplexed_async_connection().await?)
}

pub(super) async fn wait_until(mut ready: impl AsyncFnMut() -> TestResult<bool>) -> TestResult {
    tokio::time::timeout(REQUEST_TIMEOUT, async {
        while !ready().await? {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        Ok(())
    })
    .await?
}

pub(super) async fn seed_old_ranks(
    conn: &mut redis::aio::MultiplexedConnection,
    keys: &[String],
) -> TestResult {
    let mut commands = redis::pipe();
    for key in keys {
        commands.cmd("SET").arg(key).arg("old").ignore();
    }
    commands.query_async::<()>(conn).await?;
    Ok(())
}

pub(super) async fn count_old_ranks(
    conn: &mut redis::aio::MultiplexedConnection,
    keys: &[String],
) -> TestResult<usize> {
    Ok(redis::cmd("EXISTS").arg(keys).query_async(conn).await?)
}
