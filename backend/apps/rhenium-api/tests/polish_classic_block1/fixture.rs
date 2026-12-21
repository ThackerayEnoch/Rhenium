use redis::{aio::MultiplexedConnection, AsyncCommands};
use reqwest::{header, Client, RequestBuilder, Url};
use serde_json::{json, Value};
use sqlx::{postgres::PgPoolOptions, PgPool};
use std::{env, fs, net::TcpListener, path::PathBuf, process::Stdio, time::Duration};
use tokio::process::{Child, Command};
use uuid::Uuid;

pub(super) type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
pub(super) const USER: &str = "classic_polish_admin";
const PASSWORD: &str = "Classic-polish-fixture-42!";
pub(super) const INDEX_MIGRATION: &str =
    include_str!("../../../../../db/migrations/0007_submission_user_problem_idx.sql");

pub(super) struct Fixture {
    pub db: PgPool,
    pub redis: redis::Client,
    pub amqp_url: String,
    database_url: String,
    redis_url: String,
    scratch: Scratch,
    client: Client,
}

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0) {
            eprintln!("Failed to remove classic polish fixture files: {error}");
        }
    }
}

pub(super) struct Node {
    pub base: String,
    child: Child,
    log: PathBuf,
}

impl Node {
    pub(super) async fn stop(mut self) -> TestResult {
        self.child.kill().await?;
        Ok(())
    }
}

impl Fixture {
    pub(super) async fn new() -> TestResult<Self> {
        let database_url = loopback_url("POLISH_CLASSIC_PG_URL")?;
        let redis_url = loopback_url("POLISH_CLASSIC_REDIS_URL")?;
        let amqp_url = loopback_url("POLISH_CLASSIC_AMQP_URL")?;
        let db = PgPoolOptions::new()
            .max_connections(8)
            .connect(&database_url)
            .await?;
        let mut initialization = db.begin().await?;
        sqlx::query("SELECT pg_advisory_xact_lock(762451903704524)")
            .execute(&mut *initialization)
            .await?;
        let initialized: bool =
            sqlx::query_scalar("SELECT to_regclass('public.submission') IS NOT NULL")
                .fetch_one(&mut *initialization)
                .await?;
        let redis = redis::Client::open(redis_url.as_str())?;
        let redis_keys: usize = redis::cmd("DBSIZE")
            .query_async(&mut redis.get_multiplexed_async_connection().await?)
            .await?;
        if initialized || redis_keys != 0 {
            return Err("Supply an empty, one-time PostgreSQL and Redis fixture".into());
        }
        for migration in [
            include_str!("../../../../../db/migrations/0001_init.sql"),
            include_str!("../../../../../db/migrations/0002_submission_judge_version.sql"),
            include_str!("../../../../../db/migrations/0003_submission_intermediate_idx.sql"),
            include_str!("../../../../../db/migrations/0004_problem_judge_case_mode.sql"),
            include_str!("../../../../../db/migrations/0005_problem_id_start_1000.sql"),
            include_str!("../../../../../db/migrations/0006_cache_version_epochs.sql"),
            INDEX_MIGRATION,
            include_str!("../../../../../db/migrations/0008_user_fixed_initial_password.sql"),
            include_str!("../../../../../db/seed/001_init_rbac_languages.sql"),
        ] {
            sqlx::raw_sql(migration)
                .execute(&mut *initialization)
                .await?;
        }
        initialization.commit().await?;
        let scratch = Scratch(env::temp_dir().join(format!("rhenium-polish-{}", Uuid::new_v4())));
        tokio::fs::create_dir(&scratch.0).await?;
        Ok(Self {
            db,
            redis,
            amqp_url,
            database_url,
            redis_url,
            scratch,
            client: Client::builder().timeout(Duration::from_secs(10)).build()?,
        })
    }

    pub(super) async fn redis_conn(&self) -> TestResult<MultiplexedConnection> {
        Ok(self.redis.get_multiplexed_async_connection().await?)
    }

    pub(super) async fn start_node(&self, name: &str, v2: bool) -> TestResult<Node> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let address = listener.local_addr()?;
        drop(listener);
        let data = self.scratch.0.join(name);
        tokio::fs::create_dir(&data).await?;
        let log = self.scratch.0.join(format!("{name}.log"));
        let output = fs::File::create(&log)?;
        let mut child = Command::new(env!("CARGO_BIN_EXE_rhenium-api"))
            .env_clear()
            .current_dir(&data)
            .env("DATA_DIR", data.as_os_str())
            .env("DATABASE_URL", &self.database_url)
            .env("REDIS_URL", &self.redis_url)
            .env("AMQP_URL", &self.amqp_url)
            .env("API_BIND_ADDR", address.to_string())
            .env("CACHE_V2_READ_ENABLED", v2.to_string())
            .env("AUTH_SESSION_COOKIE_SECURE", "false")
            .env("RHENIUM_BOOTSTRAP_ADMIN_USERNAME", USER)
            .env("RHENIUM_BOOTSTRAP_ADMIN_PASSWORD", PASSWORD)
            .env("RUST_LOG", "info")
            .env("NO_COLOR", "1")
            .env("TOKIO_WORKER_THREADS", "4")
            .stdout(Stdio::from(output.try_clone()?))
            .stderr(Stdio::from(output))
            .kill_on_drop(true)
            .spawn()?;
        let base = format!("http://{address}");
        tokio::time::timeout(Duration::from_secs(15), async {
            loop {
                if let Some(status) = child.try_wait()? {
                    return Err(format!("Fixture API {name} exited with {status}").into());
                }
                if self
                    .client
                    .get(format!("{base}/health"))
                    .send()
                    .await
                    .is_ok_and(|r| r.status().is_success())
                {
                    return Ok::<(), Box<dyn std::error::Error>>(());
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        })
        .await??;
        Ok(Node { base, child, log })
    }

    pub(super) async fn login(&self, node: &Node) -> TestResult<Client> {
        self.login_as(node, USER, PASSWORD).await
    }

    pub(super) async fn login_as(
        &self,
        node: &Node,
        username: &str,
        password: &str,
    ) -> TestResult<Client> {
        let response = self
            .client
            .post(format!("{}/api/auth/login", node.base))
            .json(&json!({"username": username, "password": password}))
            .send()
            .await?
            .error_for_status()?;
        let cookie = response
            .headers()
            .get(header::SET_COOKIE)
            .ok_or("missing session cookie")?
            .to_str()?
            .split(';')
            .next()
            .ok_or("empty cookie")?;
        let mut headers = header::HeaderMap::new();
        headers.insert(header::COOKIE, header::HeaderValue::from_str(cookie)?);
        Ok(Client::builder()
            .timeout(Duration::from_secs(10))
            .default_headers(headers)
            .build()?)
    }
}

pub(super) async fn data(request: RequestBuilder) -> TestResult<Value> {
    let response = request.send().await?;
    let status = response.status();
    let body: Value = response.json().await?;
    assert!(status.is_success(), "HTTP {status}: {body}");
    Ok(body["data"].clone())
}

pub(super) async fn assert_loaders(nodes: &[&Node], prefix: &str, expected: usize) -> TestResult {
    let mut count = 0;
    for node in nodes {
        let log = tokio::fs::read_to_string(&node.log).await?;
        for line in log.lines().filter(|line| {
            line.contains("rhenium_cache:")
                && line.split_whitespace().any(|field| {
                    field
                        .strip_prefix("cache_tag=\"")
                        .is_some_and(|tag| tag.starts_with(prefix))
                })
        }) {
            count += usize::from(
                line.split_whitespace()
                    .any(|field| field == "business_loader_calls=1"),
            );
            assert!(!line
                .split_whitespace()
                .any(|field| field == "lock_timeouts=1"));
        }
    }
    assert_eq!(count, expected, "{prefix} business loaders");
    eprintln!("{prefix} business_loader_calls={count}");
    Ok(())
}

pub(super) async fn prewarm(
    redis: &mut MultiplexedConnection,
    tag: &str,
    envelope: Value,
) -> TestResult {
    let key = rhenium_infra::cache::RedisKey::CacheV2Data(tag).as_key();
    redis
        .set_ex::<_, _, ()>(key, envelope.to_string(), 30)
        .await?;
    Ok(())
}

fn loopback_url(variable: &str) -> TestResult<String> {
    let value = env::var(variable)?;
    let url = Url::parse(&value).map_err(|_| format!("Invalid {variable}"))?;
    if url.host_str() != Some("127.0.0.1") || matches!(url.path(), "" | "/") {
        return Err(format!("{variable} must name a disposable resource on 127.0.0.1").into());
    }
    Ok(value)
}
