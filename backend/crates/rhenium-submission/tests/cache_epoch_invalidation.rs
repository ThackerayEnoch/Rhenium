use rhenium_core::{InternalJudgeResult, JudgeResultState, JudgeStatus, SubmissionId, UtcDateTime};
use rhenium_infra::mq::{topology, MqConfig};
use serde_json::{json, Value};
use sqlx::PgPool;
use std::{net::TcpListener, path::PathBuf, time::Duration};
use tokio::process::Command;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const USER: &str = "sub_epoch_admin";
const PASSWORD: &str = "Submission-epoch-fixture-42!";

#[tokio::test]
#[ignore = "requires disposable SUBMISSION_EPOCH_{PG,REDIS,AMQP}_URL resources, SUBMISSION_EPOCH_API_BIN and curl"]
async fn terminal_and_rejudge_advance_statistics_epochs_exactly_once() -> TestResult {
    tokio::time::timeout(Duration::from_secs(90), check_epochs()).await?
}

async fn check_epochs() -> TestResult {
    let binary = std::env::var("SUBMISSION_EPOCH_API_BIN")?;
    let pg_url = std::env::var("SUBMISSION_EPOCH_PG_URL")?;
    let redis_url = std::env::var("SUBMISSION_EPOCH_REDIS_URL")?;
    let amqp_url = std::env::var("SUBMISSION_EPOCH_AMQP_URL")?;
    let db = PgPool::connect(&pg_url).await?;
    let mut fixture_guard = db.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(762451903704523)")
        .execute(&mut *fixture_guard)
        .await?;
    let initialized: bool =
        sqlx::query_scalar("SELECT to_regclass('public.submission') IS NOT NULL")
            .fetch_one(&db)
            .await?;
    assert!(!initialized, "use an empty one-time fixture database");
    for sql in [
        include_str!("../../../../db/migrations/0001_init.sql"),
        include_str!("../../../../db/migrations/0002_submission_judge_version.sql"),
        include_str!("../../../../db/migrations/0003_submission_intermediate_idx.sql"),
        include_str!("../../../../db/migrations/0004_problem_judge_case_mode.sql"),
        include_str!("../../../../db/migrations/0005_problem_id_start_1000.sql"),
        include_str!("../../../../db/migrations/0006_cache_version_epochs.sql"),
        include_str!("../../../../db/seed/001_init_rbac_languages.sql"),
    ] {
        sqlx::raw_sql(sql).execute(&db).await?;
    }
    let fixture = Scratch::new()?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let addr = listener.local_addr()?;
    drop(listener);
    let base = format!("http://{addr}");
    let mut api = Command::new(binary)
        .env_remove("RHENIUM_CONFIG")
        .env("DATABASE_URL", pg_url)
        .env("REDIS_URL", redis_url)
        .env("AMQP_URL", &amqp_url)
        .env("DATA_DIR", &fixture.0)
        .env("API_BIND_ADDR", addr.to_string())
        .env("AUTH_SESSION_COOKIE_SECURE", "false")
        .env("RHENIUM_BOOTSTRAP_ADMIN_USERNAME", USER)
        .env("RHENIUM_BOOTSTRAP_ADMIN_PASSWORD", PASSWORD)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn()?;
    wait_until(async || {
        if let Some(status) = api.try_wait()? {
            return Err(format!("fixture API exited with {status}").into());
        }
        Ok(http(&base, "/health", &fixture, None)
            .await
            .is_ok_and(|(status, _)| status == 200))
    })
    .await?;
    let (status, _) = http(
        &base,
        "/api/auth/login",
        &fixture,
        Some(json!({"username":USER,"password":PASSWORD})),
    )
    .await?;
    assert_eq!(status, 200);

    let admin: i64 = sqlx::query_scalar("SELECT id FROM user_account WHERE username=$1")
        .bind(USER)
        .fetch_one(&db)
        .await?;
    let marker: i64 = sqlx::query_scalar(
        "INSERT INTO user_account(username,nickname,password_hash) VALUES ('epoch_marker','Marker','fixture-only') RETURNING id"
    ).fetch_one(&db).await?;
    let problem: i64 = sqlx::query_scalar(
        "INSERT INTO problem(title,created_by) VALUES ('Epoch fixture',$1) RETURNING id",
    )
    .bind(admin)
    .fetch_one(&db)
    .await?;
    let language: i64 = sqlx::query_scalar("SELECT min(id) FROM language WHERE is_enabled")
        .fetch_one(&db)
        .await?;
    let contest: i64 = sqlx::query_scalar(
        "INSERT INTO contest(creator_id,title,start_time,end_time) VALUES ($1,'Epoch contest',NOW()-INTERVAL '1 hour', NOW()+INTERVAL '1 hour') RETURNING id"
    ).bind(admin).fetch_one(&db).await?;
    sqlx::query("INSERT INTO contest_problem(contest_id,problem_id,display_seq) VALUES ($1,$2,0)")
        .bind(contest)
        .bind(problem)
        .execute(&db)
        .await?;
    sqlx::query("INSERT INTO problem_case(problem_id,input_file,output_file) VALUES ($1,'test.in','test.out')")
        .bind(problem).execute(&db).await?;
    let insert = async |user: i64, cid: Option<i64>| -> TestResult<SubmissionId> {
        Ok(sqlx::query_scalar(
            "INSERT INTO submission(problem_id,user_id,language_id,contest_id,code,client_ip)
            VALUES ($1,$2,$3,$4,'fixture','127.0.0.1') RETURNING id",
        )
        .bind(problem)
        .bind(user)
        .bind(language)
        .bind(cid)
        .fetch_one(&db)
        .await?)
    };
    let target = insert(admin, Some(contest)).await?;
    let state = async || -> TestResult<(i64, i16, i64, i64)> {
        Ok(sqlx::query_as(
            "SELECT s.judge_version,s.status,COALESCE(p.version,0),COALESCE(r.version,0)
             FROM submission AS s
             LEFT JOIN cache_epoch AS p ON p.scope='user_profile' AND p.entity_id=s.user_id
             LEFT JOIN cache_epoch AS r ON r.scope='contest_rank' AND r.entity_id=s.contest_id
             WHERE s.id=$1",
        )
        .bind(target)
        .fetch_one(&db)
        .await?)
    };
    let mq = MqConfig {
        amqp_url,
        consumer_prefetch: 8,
    }
    .connect()
    .await?;
    let publish = async |submit_id, submission_judge_version| -> TestResult {
        mq.publish_json(
            topology::JUDGE_RESULT_QUEUE,
            &InternalJudgeResult {
                submit_id,
                submission_judge_version,
                problem_judge_version: 1,
                state: JudgeResultState::Finished,
                status: JudgeStatus::Accepted,
                completed_cases: None,
                passed_cases: None,
                total_cases: None,
                time_ms: Some(10),
                memory_kb: Some(32),
                judger_node: None,
                error_message: None,
                compile_output: None,
                updated_at: UtcDateTime::now().unix_timestamp(),
                cases: Vec::new(),
            },
        )
        .await?;
        Ok(())
    };
    let barrier = async || -> TestResult {
        // The single consumer processes this separate user's result after the request under test.
        let sentinel = insert(marker, None).await?;
        publish(sentinel, 1).await?;
        wait_until(async || {
            let status: i16 = sqlx::query_scalar("SELECT status FROM submission WHERE id=$1")
                .bind(sentinel)
                .fetch_one(&db)
                .await?;
            Ok(status == JudgeStatus::Accepted.as_i16())
        })
        .await
    };

    let accepted = JudgeStatus::Accepted.as_i16();
    let initial: i16 = sqlx::query_scalar("SELECT status FROM submission WHERE id=$1")
        .bind(target)
        .fetch_one(&db)
        .await?;
    assert_eq!(state().await?, (1, initial, 0, 0));
    publish(target, 1).await?;
    barrier().await?;
    assert_eq!(state().await?, (1, accepted, 1, 0));
    publish(target, 1).await?;
    barrier().await?;
    assert_eq!(state().await?, (1, accepted, 1, 0));

    let rejudge = async || {
        http(
            &base,
            "/api/admin/rejudge",
            &fixture,
            Some(json!({"scope":"submission","submit_id":target})),
        )
        .await
    };
    let (status, body) = rejudge().await?;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["total_count"], 1);
    assert_eq!(body["data"]["failed_count"], 0);
    assert_eq!(state().await?, (2, initial, 2, 1));
    publish(target, 1).await?;
    barrier().await?;
    assert_eq!(state().await?, (2, initial, 2, 1));
    publish(target, 2).await?;
    barrier().await?;
    assert_eq!(state().await?, (2, accepted, 3, 1));

    // The rank write fails after the profile update, forcing the whole rejudge transaction to roll back.
    sqlx::query(
        "ALTER TABLE cache_epoch ADD CONSTRAINT fixture_reject_next_rank
                 CHECK (scope <> 'contest_rank' OR version < 2)",
    )
    .execute(&db)
    .await?;
    let (status, _) = rejudge().await?;
    assert_ne!(status, 200);
    assert_eq!(state().await?, (2, accepted, 3, 1));
    api.kill().await?;
    fixture_guard.rollback().await?;
    Ok(())
}

async fn wait_until(mut condition: impl AsyncFnMut() -> TestResult<bool>) -> TestResult {
    tokio::time::timeout(Duration::from_secs(12), async {
        while !condition().await? {
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        Ok(())
    })
    .await?
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> TestResult<Self> {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "rhenium-submission-epoch-{}-{nonce}",
            std::process::id()
        ));
        std::fs::create_dir(&path)?;
        Ok(Self(path))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn http(
    base: &str,
    path: &str,
    fixture: &Scratch,
    body: Option<Value>,
) -> TestResult<(u16, Value)> {
    let cookie = fixture.0.join("session-cookie");
    let mut command = Command::new("curl");
    command
        .args([
            "--noproxy",
            "*",
            "--silent",
            "--show-error",
            "--max-time",
            "5",
            "--write-out",
            "\n%{http_code}",
        ])
        .arg("--cookie")
        .arg(&cookie)
        .arg("--cookie-jar")
        .arg(&cookie)
        .arg(format!("{base}{path}"))
        .kill_on_drop(true);
    if let Some(body) = body {
        command
            .args(["--header", "Content-Type: application/json", "--data"])
            .arg(body.to_string());
    }
    let output = command.output().await?;
    if !output.status.success() {
        return Err("fixture HTTP request failed".into());
    }
    let output = std::str::from_utf8(&output.stdout)?;
    let (body, status) = output
        .rsplit_once('\n')
        .ok_or("missing fixture HTTP status")?;
    Ok((status.parse()?, serde_json::from_str(body)?))
}
