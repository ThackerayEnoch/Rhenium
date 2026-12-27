pub mod amqp;
mod db;
mod http;
mod redis;

use db::init_database;
pub use http::decode;
use http::{curl, Scratch};

use std::{net::TcpListener, time::Duration};

use rhenium_core::{InternalJudgeTask, SubmissionId, UserId};
use rhenium_infra::{
    cache::RedisKey,
    mq::{topology, MqClient, MqConfig},
};
use serde_json::{json, Value};
use sqlx::PgPool;
use tokio::process::{Child, Command};

pub type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
const USER: &str = "block1a_admin";
const PASSWORD: &str = "Block1a-isolated-fixture-42!";

pub struct Fixture {
    _api: Child,
    dir: Scratch,
    pub db: PgPool,
    mq: MqClient,
    redis: String,
    base: String,
    user_id: UserId,
}

impl Fixture {
    pub async fn start(amqp_proxy: Option<&str>) -> TestResult<Self> {
        let pg = std::env::var("BLOCK1A_PG_URL")?;
        let amqp = isolated_amqp_url()?;
        let redis = std::env::var("BLOCK1A_REDIS_URL")?;
        let redis_address = redis::isolated_address(&redis).await?;
        let binary = std::fs::canonicalize(std::env::var("BLOCK1A_API_BIN")?)?;
        let dir = Scratch::new()?;
        let (db, database_url) = init_database(&pg).await?;
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?;
        drop(listener);
        let mut api = Command::new(binary)
            .current_dir(&dir.0)
            .env_remove("RHENIUM_CONFIG")
            .env("DATABASE_URL", database_url)
            .env("REDIS_URL", &redis)
            .env("AMQP_URL", amqp_proxy.unwrap_or(&amqp))
            .env("DATA_DIR", &dir.0)
            .env("API_BIND_ADDR", addr.to_string())
            .env("AUTH_SESSION_COOKIE_SECURE", "false")
            .env("RHENIUM_BOOTSTRAP_ADMIN_USERNAME", USER)
            .env("RHENIUM_BOOTSTRAP_ADMIN_PASSWORD", PASSWORD)
            .stdout(std::process::Stdio::null())
            .kill_on_drop(true)
            .spawn()?;
        let base = format!("http://{addr}");
        wait_until(async || {
            if let Some(status) = api.try_wait()? {
                return Err(format!("fixture API exited with {status}").into());
            }
            Ok(curl(&dir.0, &base, "/health", None)?
                .output()
                .await?
                .status
                .success())
        })
        .await?;
        let output = curl(
            &dir.0,
            &base,
            "/api/auth/login",
            Some(json!({"username": USER, "password": PASSWORD})),
        )?
        .output()
        .await?;
        let (status, body) = decode(output)?;
        assert_eq!(status, 200, "{body}");
        let user_id = sqlx::query_scalar("SELECT id FROM user_account WHERE username = $1")
            .bind(USER)
            .fetch_one(&db)
            .await?;
        let mq = MqConfig {
            amqp_url: amqp,
            ..MqConfig::default()
        }
        .connect()
        .await?;
        let fixture = Self {
            _api: api,
            dir,
            db,
            mq,
            redis: redis_address,
            base,
            user_id,
        };
        if fixture.queue_count().await? != 0 {
            return Err("fixture requires an empty judge task queue in its isolated vhost".into());
        }
        Ok(fixture)
    }

    pub async fn seed(&self, count: i32, spj_bytes: i32) -> TestResult<i64> {
        let contest: i64 = sqlx::query_scalar(
            "INSERT INTO contest(creator_id,title,start_time,end_time)
             VALUES ($1,'Batch fixture',now()-interval '1 hour',now()+interval '1 hour') RETURNING id",
        ).bind(self.user_id).fetch_one(&self.db).await?;
        for cases in [50, 100] {
            let problem: i64 = sqlx::query_scalar(
                "INSERT INTO problem(title,created_by,judge_mode,spj_code,spj_language)
                 VALUES ('Repeated SPJ',$1,'spj',repeat('x',$2),'C++ 17') RETURNING id",
            )
            .bind(self.user_id)
            .bind(spj_bytes)
            .fetch_one(&self.db)
            .await?;
            sqlx::query(
                "INSERT INTO contest_problem(contest_id,problem_id,display_seq) VALUES ($1,$2,$3)",
            )
            .bind(contest)
            .bind(problem)
            .bind(cases)
            .execute(&self.db)
            .await?;
            sqlx::query(
                "INSERT INTO problem_case(problem_id,input_file,output_file,sort_order)
                 SELECT $1, 'fixture/'||n||'.in', 'fixture/'||n||'.out', n FROM generate_series(1,$2) n",
            ).bind(problem).bind(cases).execute(&self.db).await?;
            let rows = if cases == 50 {
                count / 2
            } else {
                count - count / 2
            };
            sqlx::query(
                "INSERT INTO submission(problem_id,user_id,contest_id,language_id,status,code,client_ip)
                 SELECT $1,$2,$3,(SELECT MIN(id) FROM language),0,'fixture','127.0.0.1' FROM generate_series(1,$4)",
            ).bind(problem).bind(self.user_id).bind(contest).bind(rows).execute(&self.db).await?;
        }
        Ok(contest)
    }

    pub async fn rows(&self, contest: i64) -> TestResult<Vec<(SubmissionId, i64, i16)>> {
        Ok(sqlx::query_as(
            "SELECT id,judge_version,status FROM submission WHERE contest_id=$1 ORDER BY id",
        )
        .bind(contest)
        .fetch_all(&self.db)
        .await?)
    }

    pub async fn error_records(&self, count: i64) -> TestResult<Vec<Value>> {
        self.wait_until(async || {
            Ok(sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM system_error_log WHERE context ? 'submit_id'",
            )
            .fetch_one(&self.db)
            .await?
                >= count)
        })
        .await?;
        Ok(
            sqlx::query_scalar("SELECT context FROM system_error_log WHERE context ? 'submit_id'")
                .fetch_all(&self.db)
                .await?,
        )
    }

    pub async fn next_task(&self) -> TestResult<Option<InternalJudgeTask>> {
        let message = self
            .mq
            .channel()
            .basic_get(topology::JUDGE_TASK_QUEUE.into(), Default::default())
            .await?;
        let Some(message) = message else {
            return Ok(None);
        };
        let task = serde_json::from_slice(&message.delivery.data)?;
        message.delivery.ack(Default::default()).await?;
        Ok(Some(task))
    }

    pub async fn queue_count(&self) -> TestResult<u32> {
        let metrics = self
            .mq
            .inspect_queues(&[topology::JUDGE_TASK_QUEUE])
            .await?;
        Ok(metrics
            .first()
            .ok_or("missing fixture queue metrics")?
            .messages)
    }

    pub async fn unbind_tasks(&self) -> TestResult {
        self.mq
            .channel()
            .queue_unbind(
                topology::JUDGE_TASK_QUEUE.into(),
                topology::JUDGE_EXCHANGE.into(),
                topology::JUDGE_TASK_QUEUE.into(),
                Default::default(),
            )
            .await?;
        Ok(())
    }

    pub async fn rejudge(&self, contest: i64) -> TestResult<Value> {
        let (status, body) = self.rejudge_status(contest).await?;
        assert_eq!(status, 200, "{body}");
        Ok(body)
    }

    pub async fn rejudge_status(&self, contest: i64) -> TestResult<(u16, Value)> {
        decode(
            self.request_rejudge(contest)
                .await?
                .wait_with_output()
                .await?,
        )
    }

    pub async fn request_rejudge(&self, contest: i64) -> TestResult<Child> {
        self.request(
            "/api/admin/rejudge",
            json!({"scope": "contest", "contest_id": contest}),
        )
    }

    pub fn request(&self, path: &str, body: Value) -> TestResult<Child> {
        Ok(curl(&self.dir.0, &self.base, path, Some(body))?
            .stdout(std::process::Stdio::piped())
            .spawn()?)
    }

    pub async fn login_as(&self, username: &str) -> TestResult {
        let (status, body) = decode(
            self.request(
                "/api/auth/login",
                json!({"username": username, "password": PASSWORD}),
            )?
            .wait_with_output()
            .await?,
        )?;
        assert_eq!(status, 200, "{body}");
        Ok(())
    }

    pub fn status_key(&self, id: SubmissionId) -> String {
        RedisKey::SubmissionStatus(id).as_key()
    }

    pub async fn set_stats(&self, marker: &[u8]) -> TestResult {
        self.redis(&[
            "SET",
            &RedisKey::UserStats(self.user_id).as_key(),
            std::str::from_utf8(marker)?,
        ])
        .await?;
        Ok(())
    }

    pub async fn stats(&self) -> TestResult<Vec<u8>> {
        self.redis(&["GET", &RedisKey::UserStats(self.user_id).as_key()])
            .await
    }

    pub async fn redis(&self, args: &[&str]) -> TestResult<Vec<u8>> {
        redis::command(&self.redis, args).await
    }

    pub async fn wait_until(&self, condition: impl AsyncFnMut() -> TestResult<bool>) -> TestResult {
        wait_until(condition).await
    }
}

pub fn isolated_amqp_url() -> TestResult<String> {
    let amqp = std::env::var("BLOCK1A_AMQP_URL")?;
    if amqp
        .rsplit('/')
        .next()
        .is_some_and(|name| name.starts_with("rhenium_block1a_"))
    {
        return Ok(amqp);
    }
    Err("use a dedicated rhenium_block1a_* RabbitMQ vhost".into())
}

async fn wait_until(mut condition: impl AsyncFnMut() -> TestResult<bool>) -> TestResult {
    tokio::time::timeout(Duration::from_secs(16), async {
        while !condition().await? {
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
        Ok(())
    })
    .await?
}
