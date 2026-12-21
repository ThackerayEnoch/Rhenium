use super::*;
use rhenium_infra::mq::MqConfig;
use std::{future::Future, pin::Pin};
use tokio::io::AsyncWriteExt;

pub(super) struct Fixture {
    admin_url: String,
    pub(super) database_url: String,
    pub(super) database_name: String,
    pub(super) database_attempted: bool,
    pub(super) redis_url: String,
    redis_process: Option<tokio::process::Child>,
    pub(super) rabbit_base_url: String,
    pub(super) rabbit_vhost: String,
    pub(super) vhost_attempted: bool,
    pub(super) management_client: Client,
    pub(super) management_url: String,
    pub(super) rabbit_user: String,
    pub(super) rabbit_password: String,
    pub(super) data_dir: PathBuf,
    pub(super) client: Client,
    pub(super) extra_children: Vec<Child>,
}
impl Fixture {
    pub(super) fn new() -> TestResult<Self> {
        let id = Uuid::new_v4().simple().to_string();
        let database_name = format!("rhenium_e2e_{id}");
        let rabbit_vhost = format!("rhenium_e2e_{id}");
        let admin_url = env::var("E2E_PG_ADMIN_URL")?;
        let database_url = replace_database(&admin_url, &database_name)?;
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
            client: Client::builder().timeout(REQUEST_TIMEOUT).build()?,
            extra_children: Vec::new(),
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

    pub(super) async fn prepare(&mut self) -> TestResult {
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

    pub(super) async fn start_node(
        &mut self,
        name: &str,
        v2: bool,
        judger: &str,
    ) -> TestResult<Node> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let address = listener.local_addr()?;
        drop(listener);
        let log = self.data_dir.join(format!("{name}.log"));
        let output = std::fs::File::create(&log)?;
        let data_dir = self.data_dir.join(name);
        tokio::fs::create_dir(&data_dir).await?;
        self.extra_children.push(
            Command::new(env!("CARGO_BIN_EXE_rhenium-api"))
                .env_clear()
                .current_dir(&data_dir)
                .env("DATABASE_URL", &self.database_url)
                .env("REDIS_URL", &self.redis_url)
                .env("AMQP_URL", &self.rabbit_base_url)
                .env("DATA_DIR", &data_dir)
                .env("API_BIND_ADDR", address.to_string())
                .env("JUDGER_INTERNAL_URL", judger)
                .env("CACHE_V2_READ_ENABLED", v2.to_string())
                .env("SUBMISSION_COOLDOWN_SECS", "0")
                .env("AUTH_LOGIN_GUARD_IP_RATE_LIMIT", "100")
                .env("RHENIUM_BOOTSTRAP_ADMIN_USERNAME", ADMIN_USERNAME)
                .env("RHENIUM_BOOTSTRAP_ADMIN_PASSWORD", ADMIN_PASSWORD)
                .env("RUST_LOG", "info")
                .env("NO_COLOR", "1")
                .stdin(Stdio::null())
                .stdout(output.try_clone()?)
                .stderr(output)
                .spawn()?,
        );
        let base = format!("http://{address}");
        tokio::time::timeout(STARTUP_TIMEOUT, async {
            while !is_healthy(&self.client, &base).await {
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        })
        .await?;
        Ok(Node { base, log })
    }

    pub(super) async fn mq(&self) -> TestResult<MqClient> {
        Ok(MqConfig {
            amqp_url: self.rabbit_base_url.clone(),
            consumer_prefetch: 64,
        }
        .connect()
        .await?)
    }

    pub(super) async fn db(&self) -> TestResult<PgPool> {
        Ok(PgPoolOptions::new()
            .max_connections(2)
            .acquire_timeout(REQUEST_TIMEOUT)
            .connect(&self.database_url)
            .await?)
    }

    pub(super) async fn redis(&self) -> TestResult<redis::aio::MultiplexedConnection> {
        Ok(redis::Client::open(self.redis_url.as_str())?
            .get_multiplexed_async_connection()
            .await?)
    }

    pub(super) fn vhost_url(&self) -> String {
        format!(
            "{}/api/vhosts/{}",
            self.management_url.trim_end_matches('/'),
            urlencoding_path(&self.rabbit_vhost)
        )
    }
    pub(super) async fn cleanup(&mut self) -> TestResult {
        let mut failures = Vec::new();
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
            tokio::time::timeout(Duration::from_secs(180), journey(&mut fixture)).await?
        })
    }));
    let cleanup = runtime.block_on(fixture.cleanup());
    runtime.shutdown_timeout(Duration::from_secs(2));
    match outcome {
        Ok(result) => result.and(cleanup),
        Err(panic) => {
            if let Err(error) = cleanup {
                eprintln!("isolated Block 3 fixture cleanup failed: {error}");
            }
            std::panic::resume_unwind(panic)
        }
    }
}

pub(super) struct Node {
    pub(super) base: String,
    log: PathBuf,
}

pub(super) async fn assert_loaders(nodes: &[&Node], prefix: &str, expected: usize) -> TestResult {
    let mut loaders = 0;
    let mut timeouts = 0;
    for node in nodes {
        let log = tokio::fs::read_to_string(&node.log).await?;
        for line in log.lines() {
            let line = strip_ansi(line);
            if line.contains("rhenium_cache")
                && line.split_whitespace().any(|field| {
                    field
                        .strip_prefix("cache_tag=\"")
                        .is_some_and(|tag| tag.starts_with(prefix))
                })
            {
                loaders += usize::from(
                    line.split_whitespace()
                        .any(|field| field == "business_loader_calls=1"),
                );
                timeouts += usize::from(
                    line.split_whitespace()
                        .any(|field| field == "lock_timeouts=1"),
                );
            }
        }
    }
    assert_eq!(loaders, expected, "{prefix} business loaders");
    assert_eq!(timeouts, 0, "{prefix} lock timeouts");
    Ok(())
}

fn strip_ansi(mut line: &str) -> String {
    let mut result = String::new();
    while let Some((before, after)) = line.split_once('\u{1b}') {
        result.push_str(before);
        let Some((_, rest)) = after.split_once('m') else {
            return result;
        };
        line = rest;
    }
    result.push_str(line);
    result
}
