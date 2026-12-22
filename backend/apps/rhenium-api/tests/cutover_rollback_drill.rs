//! Run phases in order against disposable data and the dedicated cutover vhost.
use reqwest::{header, Client, Url};
use serde_json::{json, Value};
use sqlx::{postgres::PgConnectOptions, Connection, PgConnection};
use std::{
    env,
    fs::File,
    net::TcpListener,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{process::Command, time::sleep};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
const VHOST: &str = "rhenium_block1b_cutover";
const USERNAME: &str = "cutover_drill_admin";
const PASSWORD: &str = "Cutover-Drill-Admin-42!";
struct Drill {
    root: PathBuf,
    dsn: String,
    amqp: String,
}

impl Drill {
    fn from_env() -> TestResult<Self> {
        let root = PathBuf::from(env::var("CUTOVER_EVIDENCE_DIR")?).canonicalize()?;
        let dsn = env::var("CUTOVER_PG_DSN")?;
        let amqp = env::var("CUTOVER_AMQP_URL")?;
        let options: PgConnectOptions = dsn.parse()?;
        assert!(options
            .get_database()
            .is_some_and(|name| name.starts_with("rhenium_language_0010_")));
        assert_eq!(Url::parse(&amqp)?.path(), format!("/{VHOST}"));
        Ok(Self { root, dsn, amqp })
    }

    fn process(&self, bin: &str) -> Command {
        let mut command = Command::new(bin);
        command
            .current_dir(&self.root)
            .env_clear()
            .kill_on_drop(true);
        command
            .env("AMQP_URL", &self.amqp)
            .env("DATA_DIR", &self.root);
        command
    }

    async fn migrated_db(&self) -> TestResult<PgConnection> {
        let mut pg = PgConnection::connect(&self.dsn).await?;
        let catalog: (String, i64) = sqlx::query_as(
            "SELECT (SELECT filename FROM schema_migrations WHERE version = 10),
             COUNT(*) FROM language WHERE is_enabled",
        )
        .fetch_one(&mut pg)
        .await?;
        assert_eq!(catalog, ("0010_expand_language_catalog.sql".to_owned(), 12));
        Ok(pg)
    }
}

#[tokio::test]
#[ignore = "requires an applied history manifest, an isolated database and vhost, and the old configuration"]
async fn block_seven_profiles_and_roll_back_history_with_0010_retained() -> TestResult {
    let drill = Drill::from_env()?;
    drill.migrated_db().await?;
    let newer_judger = env::var("CUTOVER_TRANSIENT_JUDGER_BIN")?;
    let blocked = tokio::time::timeout(
        Duration::from_secs(10),
        drill
            .process(&newer_judger)
            .env(
                "RHENIUM_LANGUAGES_CONFIG",
                env::var("CUTOVER_OLD_LANGUAGES")?,
            )
            .env("JUDGER_BIND_ADDR", "127.0.0.1:0")
            .output(),
    )
    .await??;
    let diagnostic = String::from_utf8(blocked.stderr)?;
    assert!(!blocked.status.success());
    assert!(
        diagnostic
            .contains("language configuration must define exactly twelve supported languages"),
        "{diagnostic}"
    );
    eprintln!("Seven-profile startup refused: {}", diagnostic.trim());

    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../db/legacy-migration/repair_language_history.py");
    let manifest = env::var("CUTOVER_REPAIR_MANIFEST")?;
    let undo = tokio::time::timeout(
        Duration::from_secs(30),
        Command::new("python3")
            .current_dir(&drill.root)
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .kill_on_drop(true)
            .arg(script)
            .args(["--pg-dsn", &drill.dsn, "--rollback", &manifest])
            .output(),
    )
    .await??;
    assert!(
        undo.status.success(),
        "{}",
        String::from_utf8_lossy(&undo.stderr)
    );
    let summary: Value = serde_json::from_slice(&undo.stdout)?;
    let restored = summary["rolled_back"]
        .as_u64()
        .ok_or("rollback count absent")?;
    assert!(restored > 0);
    drill.migrated_db().await?;
    eprintln!("History rollback with 0010 retained: {summary}");
    Ok(())
}

#[tokio::test]
#[ignore = "requires the matching real service binaries and dedicated cutover resources"]
async fn matched_pair_judges_new_catalog() -> TestResult {
    let mode = env::var("CUTOVER_MODE")?;
    assert!(matches!(mode.as_str(), "TRANSIENT" | "DURABLE"));
    let durable = mode == "DURABLE";
    let drill = Drill::from_env()?;
    let mut pg = drill.migrated_db().await?;
    let api_bin = env::var(format!("CUTOVER_{mode}_API_BIN"))?;
    let judger_bin = env::var(format!("CUTOVER_{mode}_JUDGER_BIN"))?;
    let client = Client::builder().timeout(Duration::from_secs(3)).build()?;
    let api_addr = TcpListener::bind("127.0.0.1:0")?.local_addr()?;
    let judger_addr = TcpListener::bind("127.0.0.1:0")?.local_addr()?;
    let api_url = format!("http://{api_addr}");
    let judger_url = format!("http://{judger_addr}");
    let mut judger = drill.process(&judger_bin);
    judger
        .env("JUDGER_BIND_ADDR", judger_addr.to_string())
        .env("GO_JUDGE_URL", env::var("CUTOVER_GO_JUDGE_URL")?)
        .env("GO_JUDGE_TOKEN", env::var("CUTOVER_GO_JUDGE_TOKEN")?);
    let mut api = drill.process(&api_bin);
    api.env("API_BIND_ADDR", api_addr.to_string())
        .env("DATABASE_URL", &drill.dsn)
        .env("REDIS_URL", env::var("CUTOVER_REDIS_URL")?)
        .env("AUTH_SESSION_COOKIE_SECURE", "false")
        .env("SUBMISSION_COOLDOWN_SECS", "0")
        .env("RHENIUM_BOOTSTRAP_ADMIN_USERNAME", USERNAME)
        .env("RHENIUM_BOOTSTRAP_ADMIN_PASSWORD", PASSWORD);

    let judger_log = drill.root.join(format!("{mode}-judger.log"));
    let api_log = drill.root.join(format!("{mode}-api.log"));
    let mut judger = start_logged(judger, &judger_log)?;
    let mut api = start_logged(api, &api_log)?;
    wait_healthy(&client, &judger_url, &judger_log).await?;
    wait_healthy(&client, &api_url, &api_log).await?;
    verify_broker(&client, durable).await?;

    let login = client
        .post(format!("{api_url}/api/auth/login"))
        .json(&json!({"username": USERNAME, "password": PASSWORD}))
        .send()
        .await?
        .error_for_status()?;
    let cookie = login
        .headers()
        .get(header::SET_COOKIE)
        .ok_or("login did not set a cookie")?
        .to_str()?
        .split(';')
        .next()
        .ok_or("empty session cookie")?;
    let catalog: Value = client
        .get(format!("{api_url}/api/languages"))
        .header(header::COOKIE, cookie)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let entries = catalog["data"]
        .as_array()
        .ok_or("language catalog absent")?;
    assert_eq!(entries.len(), 12);

    let problem: i64 =
        sqlx::query_scalar("INSERT INTO problem (title) VALUES ('Cutover fixture') RETURNING id")
            .fetch_one(&mut pg)
            .await?;
    let cases = drill.root.join(format!("judge/testcase/problem_{problem}"));
    tokio::fs::create_dir_all(&cases).await?;
    tokio::fs::write(cases.join("case.in"), "").await?;
    tokio::fs::write(cases.join("case.out"), "1\n").await?;
    sqlx::query("INSERT INTO problem_case (problem_id, sort_order, input_file, output_file) VALUES ($1, 1, 'case.in', 'case.out')")
        .bind(problem).execute(&mut pg).await?;
    sqlx::query(
        "INSERT INTO problem_language SELECT $1, id, NOW() FROM language
                 WHERE name IN ('C++ 11', 'C++ 17 With O2', 'C 11 With O2')",
    )
    .bind(problem)
    .execute(&mut pg)
    .await?;
    for name in ["C++ 11", "C++ 17 With O2", "C 11 With O2"] {
        let lang = entries
            .iter()
            .find(|entry| entry["name"] == name)
            .ok_or("language absent")?;
        let language = lang["id"].as_i64().ok_or("language ID absent")?;
        let response = client
            .post(format!("{api_url}/api/submissions"))
            .header(header::COOKIE, cookie)
            .json(&json!({"problem_id": problem, "language_id": language,
                "code": "#include <stdio.h>\nint main(void) { puts(\"1\"); return 0; }\n"}))
            .send()
            .await?;
        let status = response.status();
        let body: Value = response.json().await?;
        assert!(
            status.is_success(),
            "{name}: submission failed with {status}: {body}"
        );
        let id = body["data"]["submit_id"]
            .as_i64()
            .ok_or("submission ID absent")?;
        wait_accepted(&mut pg, id, name).await?;
    }
    api.kill().await?;
    judger.kill().await?;
    for log in [api_log, judger_log] {
        let contents = tokio::fs::read_to_string(log).await?;
        assert!(
            !contents.contains("code: 406") && !contents.contains("PRECONDITION_FAILED"),
            "{contents}"
        );
    }
    eprintln!("{mode} API and Judger both connected with zero 406 and accepted three new profiles");
    Ok(())
}

fn start_logged(mut command: Command, log: &Path) -> TestResult<tokio::process::Child> {
    let output = File::create_new(log)?;
    Ok(command
        .stdout(Stdio::from(output.try_clone()?))
        .stderr(Stdio::from(output))
        .spawn()?)
}

async fn wait_healthy(client: &Client, url: &str, log: &Path) -> TestResult {
    for _ in 0..60 {
        if client
            .get(format!("{url}/health"))
            .send()
            .await
            .is_ok_and(|res| res.status().is_success())
        {
            return Ok(());
        }
        sleep(Duration::from_millis(200)).await;
    }
    Err(format!(
        "{url} failed to become healthy: {}",
        tokio::fs::read_to_string(log).await?
    )
    .into())
}

async fn verify_broker(client: &Client, durable: bool) -> TestResult {
    let management = env::var("CUTOVER_MQ_MANAGEMENT_URL")?;
    let user = env::var("CUTOVER_MQ_MANAGEMENT_USER")?;
    let password = env::var("CUTOVER_MQ_MANAGEMENT_PASSWORD")?;
    for name in ["judge.task", "judge.result"] {
        let queue: Value = client
            .get(format!("{management}/api/queues/{VHOST}/{name}"))
            .basic_auth(&user, Some(&password))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        assert_eq!(queue["durable"], durable, "{name}");
    }
    Ok(())
}

async fn wait_accepted(pg: &mut PgConnection, id: i64, name: &str) -> TestResult {
    for _ in 0..150 {
        let (status, error, results): (i16, Option<String>, i64) = sqlx::query_as(
            "SELECT status, error_message, (SELECT COUNT(*) FROM submission_case WHERE submission_id = s.id)
             FROM submission s WHERE id = $1",
        ).bind(id).fetch_one(&mut *pg).await?;
        if status == 0 {
            assert_eq!(results, 1, "{name}: real testcase result missing for {id}");
            eprintln!("Real submission {id} accepted in {name}");
            return Ok(());
        }
        assert!(
            (5..=7).contains(&status),
            "{name}: final status {status}, {error:?}"
        );
        sleep(Duration::from_millis(200)).await;
    }
    Err(format!("{name}: submission {id} never finished").into())
}
