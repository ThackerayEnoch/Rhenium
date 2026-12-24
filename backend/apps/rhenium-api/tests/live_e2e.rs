//! Ignored black-box HTTP/MQ journeys against an isolated, real API process.
//! Run only with dedicated E2E infrastructure; the offline gate uses --no-run.
#[path = "live_e2e/submission_policy_boundaries.rs"]
mod submission_policy_boundaries;
use reqwest::{header, Client, StatusCode};
use rhenium_infra::mq::MqClient;
use serde_json::{json, Value};
use sqlx::{postgres::PgPoolOptions, AssertSqlSafe, PgPool};
use std::{
    env,
    net::{SocketAddr, TcpListener},
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::Duration,
};
use uuid::Uuid;
#[path = "live_e2e/admin_batch.rs"]
mod admin_batch;
#[path = "live_e2e/batch_boundaries.rs"]
mod batch_boundaries;
#[path = "live_e2e/ip_strategy.rs"]
mod ip_strategy;
#[path = "live_e2e/issue_policy.rs"]
mod issue_policy;
#[path = "live_e2e/journeys.rs"]
mod journeys;
#[path = "live_e2e/run.rs"]
mod run;
#[path = "live_e2e/submissions.rs"]
mod submissions;
#[path = "live_e2e/support.rs"]
mod support;
#[path = "live_e2e/system_config.rs"]
mod system_config;
use journeys::*;
use support::*;
type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(8);
const STARTUP_TIMEOUT: Duration = Duration::from_secs(45);
const ADMIN_USERNAME: &str = "e2e_sysadmin";
const ADMIN_PASSWORD: &str = "E2e-bootstrap-Password-42!";
const STUDENT_USERNAME: &str = "e2e_student";
const STUDENT_PASSWORD: &str = "E2e-student-Password-42!";

struct Fixture {
    admin_db: PgPool,
    database_url: String,
    database_name: String,
    database_attempted: bool,
    redis_url: String,
    redis_attempted: bool,
    rabbit_base_url: String,
    rabbit_vhost: String,
    vhost_attempted: bool,
    management_client: Client,
    management_url: String,
    rabbit_user: String,
    rabbit_password: String,
    data_dir: PathBuf,
    bind_addr: SocketAddr,
    base_url: String,
    client: Client,
    child: Option<Child>,
    mq: Option<MqClient>,
}
impl Fixture {
    fn new() -> TestResult<Self> {
        let id = Uuid::new_v4().simple().to_string();
        let database_name = format!("rhenium_e2e_{id}");
        let rabbit_vhost = format!("rhenium_e2e_{id}");
        let admin_url = env_or_default(
            "E2E_PG_ADMIN_URL",
            "postgres://rhenium:rhenium_dev_pass@127.0.0.1:5432/postgres",
        );
        let database_url = replace_database(&admin_url, &database_name)?;
        let admin_db = PgPoolOptions::new()
            .max_connections(2)
            .acquire_timeout(REQUEST_TIMEOUT)
            .connect_lazy(&admin_url)?;
        let bind_addr = match env::var("E2E_API_BIND_ADDR") {
            Ok(value) => value.parse()?,
            Err(_) => TcpListener::bind("127.0.0.1:0")?.local_addr()?,
        };
        if bind_addr.port() == 8080 {
            return Err("E2E must not bind port 8080".into());
        }
        let amqp_base = env_or_default(
            "E2E_AMQP_BASE_URL",
            "amqp://rhenium:rhenium_mq_pass@127.0.0.1:5672",
        );
        let rabbit_base_url = format!(
            "{}/{}",
            amqp_base.trim_end_matches('/'),
            urlencoding_path(&rabbit_vhost)
        );
        Ok(Self {
            admin_db,
            database_url,
            database_name,
            database_attempted: false,
            redis_url: force_redis_db_15(&env_or_default(
                "E2E_REDIS_URL",
                "redis://127.0.0.1:6379/15",
            ))?,
            redis_attempted: false,
            rabbit_base_url,
            rabbit_vhost,
            vhost_attempted: false,
            management_client: Client::builder().timeout(REQUEST_TIMEOUT).build()?,
            management_url: env_or_default("E2E_RABBITMQ_MGMT_URL", "http://127.0.0.1:15672"),
            rabbit_user: env_or_default("E2E_RABBITMQ_USER", "rhenium"),
            rabbit_password: env_or_default("E2E_RABBITMQ_PASS", "rhenium_mq_pass"),
            data_dir: env::temp_dir().join(format!("rhenium-api-e2e-{id}")),
            bind_addr,
            base_url: format!("http://{bind_addr}"),
            client: Client::builder().timeout(REQUEST_TIMEOUT).build()?,
            child: None,
            mq: None,
        })
    }
    async fn prepare(&mut self) -> TestResult {
        self.database_attempted = true;
        // UUID-only identifiers cannot be bound as SQL values.
        sqlx::raw_sql(AssertSqlSafe(format!(
            "CREATE DATABASE \"{}\"",
            self.database_name
        )))
        .execute(&self.admin_db)
        .await?;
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
            "db/migrations/0010_expand_language_catalog.sql",
            "db/migrations/0011_normalize_problem_visibility.sql",
            "db/migrations/0012_reorder_language_catalog.sql",
        ] {
            let sql = tokio::fs::read_to_string(repo_path(path)).await?;
            sqlx::raw_sql(AssertSqlSafe(sql)).execute(&database).await?;
        }
        batch_boundaries::upgrade_from_0007(&database).await?;
        let settings =
            tokio::fs::read_to_string(repo_path("db/migrations/0009_system_config_revisions.sql"))
                .await?;
        sqlx::raw_sql(AssertSqlSafe(settings))
            .execute(&database)
            .await?;
        let legacy_policy =
            include_str!("../../../../db/migrations/0013_add_allow_legacy_login_policy.sql");
        sqlx::raw_sql(AssertSqlSafe(legacy_policy))
            .execute(&database)
            .await?;
        let seed =
            tokio::fs::read_to_string(repo_path("db/seed/001_init_rbac_languages.sql")).await?;
        sqlx::raw_sql(AssertSqlSafe(seed))
            .execute(&database)
            .await?;
        database.close().await;
        self.redis_attempted = true;
        self.flush_redis().await?;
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
        tokio::fs::create_dir_all(&self.data_dir).await?;
        Ok(())
    }
    async fn run(&mut self) -> TestResult {
        self.verify_bootstrap_conflict_refused().await?;
        self.start_api(false)?;
        self.wait_until_healthy().await?;
        batch_boundaries::verify_disabled_configurations(self).await?;
        let (admin, student) = authentication_lifecycle(self).await?;
        health_and_openapi(self, &admin).await?;
        batch_boundaries::verify_migrated_login(self).await?;
        admin_batch::run(self, &admin).await?;
        ip_strategy::run(self, &admin).await?;
        admin_and_issues(self, &admin, &student).await?;
        let (problem_id, practice_language, contest_language) =
            problem_journey(self, &admin).await?;
        let contest_id =
            contest_journey(self, &admin, &student, problem_id, contest_language).await?;
        submissions::run(
            self,
            &admin,
            &student,
            problem_id,
            practice_language,
            contest_language,
            contest_id,
        )
        .await?;
        let before = get(&admin, self, "/api/users/me").await?;
        self.stop_api_with_sigterm().await?;
        // Different bootstrap credentials prove an existing admin is skipped.
        self.start_api(true)?;
        self.wait_until_healthy().await?;
        let restarted = authenticated_client(
            login(&self.client, &self.base_url, ADMIN_USERNAME, ADMIN_PASSWORD).await?,
        )
        .await?;
        let after = get(&restarted, self, "/api/users/me").await?;
        assert_eq!(before["data"]["id"], after["data"]["id"]);
        assert_eq!(
            login(
                &self.client,
                &self.base_url,
                ADMIN_USERNAME,
                "E2e-bootstrap-Password-99!"
            )
            .await?
            .status(),
            StatusCode::UNAUTHORIZED
        );
        self.stop_api_with_sigterm().await
    }
    async fn verify_bootstrap_conflict_refused(&self) -> TestResult {
        let database = PgPoolOptions::new()
            .max_connections(2)
            .acquire_timeout(REQUEST_TIMEOUT)
            .connect(&self.database_url)
            .await?;
        let conflict_username = "e2e_conflict";
        sqlx::query(
            "INSERT INTO user_account (username, password_hash, nickname, password_initialized, is_disabled) VALUES ($1, '$argon2id$v=19$m=19456,t=2,p=1$placeholder$placeholder', 'Existing User', TRUE, FALSE)",
        )
        .bind(conflict_username)
        .execute(&database)
        .await?;
        let status = tokio::time::timeout(
            STARTUP_TIMEOUT,
            tokio::process::Command::new(env!("CARGO_BIN_EXE_rhenium-api"))
                .current_dir(&self.data_dir)
                .env_remove("RHENIUM_CONFIG")
                .env("DATABASE_URL", &self.database_url)
                .env("REDIS_URL", &self.redis_url)
                .env("AMQP_URL", &self.rabbit_base_url)
                .env("DATA_DIR", &self.data_dir)
                .env("API_BIND_ADDR", self.bind_addr.to_string())
                .env("RHENIUM_BOOTSTRAP_ADMIN_USERNAME", conflict_username)
                .env("RHENIUM_BOOTSTRAP_ADMIN_PASSWORD", ADMIN_PASSWORD)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status(),
        )
        .await??;
        assert!(
            !status.success(),
            "bootstrap must fail fast when username already belongs to a non-sysadmin account"
        );
        let sysadmin_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM user_role ur JOIN role r ON r.id = ur.role_id WHERE r.code = 'sysadmin'",
        )
        .fetch_one(&database)
        .await?;
        assert_eq!(sysadmin_count, 0);
        sqlx::query("DELETE FROM user_account WHERE username = $1")
            .bind(conflict_username)
            .execute(&database)
            .await?;
        database.close().await;
        Ok(())
    }
    fn start_api(&mut self, restart: bool) -> TestResult {
        self.child = Some(self.launch_api(self.bind_addr, restart)?);
        Ok(())
    }
    fn launch_api(&self, bind_addr: SocketAddr, restart: bool) -> TestResult<Child> {
        self.launch_api_with_fixed(bind_addr, restart, Some(&admin_batch::fixture_initial()))
    }
    fn launch_api_with_fixed(
        &self,
        bind_addr: SocketAddr,
        restart: bool,
        fixed: Option<&str>,
    ) -> TestResult<Child> {
        Ok(self.api_command(bind_addr, restart, fixed).spawn()?)
    }
    fn api_command(&self, bind_addr: SocketAddr, restart: bool, fixed: Option<&str>) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rhenium-api"));
        command.current_dir(&self.data_dir).env_clear();
        if let Some(fixed) = fixed {
            command.env("ADMIN_BATCH_FIXED_INITIAL_PASSWORD", fixed);
        }
        command
            .env("DATABASE_URL", &self.database_url)
            .env("REDIS_URL", &self.redis_url)
            .env("AMQP_URL", &self.rabbit_base_url)
            .env("DATA_DIR", &self.data_dir)
            .env("API_BIND_ADDR", bind_addr.to_string())
            .env("SUBMISSION_COOLDOWN_SECS", "0")
            .env("AUTH_SESSION_TOKEN_TTL_SECS", "900")
            .env("AUTH_SESSION_RENEW_THRESHOLD_SECS", "30")
            .env("RHENIUM_BOOTSTRAP_ADMIN_USERNAME", ADMIN_USERNAME)
            .env(
                "RHENIUM_BOOTSTRAP_ADMIN_PASSWORD",
                if restart {
                    "E2e-bootstrap-Password-99!"
                } else {
                    ADMIN_PASSWORD
                },
            )
            .stdin(Stdio::null())
            .stdout(if env::var_os("E2E_API_INHERIT_LOG").is_some() {
                Stdio::inherit()
            } else {
                Stdio::null()
            })
            .stderr(if env::var_os("E2E_API_INHERIT_LOG").is_some() {
                Stdio::inherit()
            } else {
                Stdio::null()
            });
        command
    }
    async fn wait_until_healthy(&self) -> TestResult {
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
    async fn stop_api_with_sigterm(&mut self) -> TestResult {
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
    fn vhost_url(&self) -> String {
        format!(
            "{}/api/vhosts/{}",
            self.management_url.trim_end_matches('/'),
            urlencoding_path(&self.rabbit_vhost)
        )
    }
    async fn flush_redis(&self) -> TestResult {
        let client = redis::Client::open(self.redis_url.as_str())?;
        let mut connection = client.get_multiplexed_async_connection().await?;
        redis::cmd("FLUSHDB")
            .query_async::<()>(&mut connection)
            .await?;
        Ok(())
    }
    async fn cleanup(&mut self) -> TestResult {
        let mut failures = Vec::new();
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
        if self.redis_attempted
            && !matches!(
                tokio::time::timeout(REQUEST_TIMEOUT, self.flush_redis()).await,
                Ok(Ok(()))
            )
        {
            failures.push("flush Redis DB15");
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
        if self.database_attempted {
            let sql = AssertSqlSafe(format!(
                "DROP DATABASE IF EXISTS \"{}\" WITH (FORCE)",
                self.database_name
            ));
            if !matches!(
                tokio::time::timeout(REQUEST_TIMEOUT, sqlx::raw_sql(sql).execute(&self.admin_db))
                    .await,
                Ok(Ok(_))
            ) {
                failures.push("drop database");
            }
        }
        if !matches!(
            tokio::time::timeout(REQUEST_TIMEOUT, self.admin_db.close()).await,
            Ok(())
        ) {
            failures.push("close PG pool");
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
