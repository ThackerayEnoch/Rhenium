//! Run on a dedicated Docker host with cgroup v2:
//! `cargo test --manifest-path backend/Cargo.toml -p rhenium-judger --test go_judge_oom_stress -- --ignored --nocapture`
//! The drill builds the repository images and removes its unique Compose project and volumes.

use reqwest::{header, Client};
use rhenium_judger::sandbox::{HttpGoJudgeClient, SandboxClient};
use serde_json::{json, Value};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use uuid::Uuid;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
const FILEROOT: &str = "/var/lib/go-judge";
const SUBMISSIONS: usize = 3000;
const OLD_VERSION: i64 = 7;
const ADMIN_PASSWORD: &str = "Stress-fixture-admin-42!";
const SANDBOX_TOKEN: &str = "go-judge-stress-fixture";

// Compose runs a dedicated broker and a dedicated vhost, and publishes only
// random loopback ports used by the runner.
const ISOLATED_COMPOSE: &str = r#"
services:
  postgres:
    ports: !reset []
  redis:
    ports: !reset []
  rabbitmq:
    ports: !reset []
  go-judge:
    ports: !override ["127.0.0.1::5050"]
  rhenium-judger:
    ports: !reset []
    environment:
      AMQP_URL: amqp://rhenium:stress_mq_pass@rabbitmq:5672/stress
    volumes: !override ["stress_data:/data/rhenium"]
  rhenium-api:
    ports: !override ["127.0.0.1::8080"]
    environment:
      AMQP_URL: amqp://rhenium:stress_mq_pass@rabbitmq:5672/stress
      HTTP_REQUEST_TIMEOUT_SECS: "600"
      RHENIUM_BOOTSTRAP_ADMIN_USERNAME: stress_admin
      RHENIUM_BOOTSTRAP_ADMIN_PASSWORD: Stress-fixture-admin-42!
    volumes: !override ["stress_data:/data/rhenium"]
networks:
  rhenium_dev_net:
    name: ${COMPOSE_PROJECT_NAME}_net
volumes:
  stress_data:
"#;

const SEED: &str = r#"
BEGIN;
INSERT INTO problem (id, display_id, title, visibility, judge_case_mode)
VALUES (1000, 'OOM_STRESS', 'Disk store rejudge fixture', 1, 'all_cases');
INSERT INTO problem_language (problem_id, language_id)
SELECT 1000, id FROM language WHERE name = 'C++ 17' AND is_enabled;
INSERT INTO problem_case (problem_id, input_file, output_file, sort_order, is_enabled)
SELECT 1000, n || '.in', n || '.out', n, TRUE FROM generate_series(1, 3) AS n;
WITH source(code) AS (VALUES ($cpp$
#include <iostream>
int main() {
    std::ios::sync_with_stdio(false);
    std::cin.tie(nullptr);
    long long n, sum = 0;
    while (std::cin >> n) sum += n;
    std::cout << sum << '\n';
}
$cpp$))
INSERT INTO submission (id, problem_id, user_id, language_id, code, code_bytes, status,
                        judge_version, client_ip)
SELECT id, 1000,
       (SELECT id FROM user_account WHERE username = 'stress_admin'),
       (SELECT language_id FROM problem_language WHERE problem_id = 1000),
       code, octet_length(code), 0, 7, '127.0.0.1'
FROM generate_series(1, 3000) AS id CROSS JOIN source;
INSERT INTO submission_case (submission_id, case_id, seq, status, created_at)
SELECT s.id, c.id, c.sort_order, 0, '2000-01-01'
FROM submission s CROSS JOIN problem_case c
WHERE s.problem_id = 1000 AND c.problem_id = 1000;
COMMIT;
"#;

// submission_case has no version column. The API removes old cases on reset
// and writes new cases in the same transaction as the version-checked terminal
// status. Old fixture rows have a sentinel timestamp, so they cannot pass.
const RECONCILE: &str = "
SELECT s.id, s.judge_version, s.status, count(sc.id),
       count(sc.id) FILTER (WHERE expected.id IS NOT NULL AND sc.seq = expected.sort_order
                           AND sc.status = 0 AND sc.created_at > '2000-01-01')
FROM submission s
LEFT JOIN submission_case sc ON sc.submission_id = s.id
LEFT JOIN problem_case expected ON expected.id = sc.case_id
  AND expected.problem_id = s.problem_id AND expected.is_enabled
WHERE s.problem_id = 1000 GROUP BY s.id ORDER BY s.id";

struct Stack {
    name: String,
    tmp: PathBuf,
}

impl Stack {
    fn new() -> TestResult<Self> {
        let name = format!("rhenium-oom-{}", Uuid::new_v4().simple());
        let tmp = env::temp_dir().join(&name);
        fs::create_dir(&tmp)?;
        let stack = Self { name, tmp };
        fs::write(stack.tmp.join("compose.yml"), ISOLATED_COMPOSE)?;
        Ok(stack)
    }

    fn compose(&self) -> Command {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let mut cmd = Command::new("docker");
        cmd.current_dir(root)
            .args(["compose", "--env-file", "/dev/null", "-p", &self.name])
            .args(["-f", "deploy/compose.dev.yml", "-f"])
            .arg(self.tmp.join("compose.yml"))
            .envs([
                ("COMPOSE_PROJECT_NAME", self.name.as_str()),
                ("POSTGRES_USER", "rhenium"),
                ("POSTGRES_DB", "rhenium"),
                ("POSTGRES_PASSWORD", "stress_db_pass"),
                ("RABBITMQ_DEFAULT_USER", "rhenium"),
                ("RABBITMQ_DEFAULT_PASS", "stress_mq_pass"),
                ("GO_JUDGE_TOKEN", SANDBOX_TOKEN),
                ("GO_JUDGE_DIR", FILEROOT),
                ("GO_JUDGE_FILE_TIMEOUT", "10m"),
                ("GO_JUDGE_MEM_LIMIT", "2g"),
                ("GO_JUDGE_GOMEMLIMIT", "1536MiB"),
                ("GO_JUDGE_PARALLELISM", "4"),
                ("JUDGER_MAX_CONCURRENCY", "4"),
                ("JUDGER_INTERNAL_TOKEN", "stress_internal_token"),
            ]);
        cmd
    }

    fn call(&self, args: &[&str], stdin: Option<&[u8]>) -> TestResult<String> {
        output(self.compose().args(args), stdin)
    }

    fn sql(&self, sql: &str) -> TestResult<String> {
        self.call(
            &[
                "exec",
                "-T",
                "postgres",
                "psql",
                "-XqAt",
                "-v",
                "ON_ERROR_STOP=1",
                "-U",
                "rhenium",
                "-d",
                "rhenium",
            ],
            Some(sql.as_bytes()),
        )
    }

    fn sandbox(&self, args: &[&str]) -> TestResult<String> {
        let mut command = self.compose();
        command.args(["exec", "-T", "go-judge"]).args(args);
        output(&mut command, None)
    }
}

impl Drop for Stack {
    fn drop(&mut self) {
        if self.tmp.join("compose.yml").is_file() {
            if let Err(error) = self.call(&["down", "--volumes", "--remove-orphans"], None) {
                eprintln!(
                    "could not remove isolated Compose project {}: {error}",
                    self.name
                );
            }
        }
        if let Err(error) = fs::remove_dir_all(&self.tmp) {
            eprintln!("could not remove {}: {error}", self.tmp.display());
        }
    }
}

fn output(command: &mut Command, stdin: Option<&[u8]>) -> TestResult<String> {
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    command.stdin(if stdin.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    });
    let mut child = command.spawn()?;
    let write_result = if let Some(bytes) = stdin {
        child
            .stdin
            .take()
            .ok_or("command stdin missing")?
            .write_all(bytes)
    } else {
        Ok(())
    };
    let result = child.wait_with_output()?;
    if !result.status.success() {
        return Err(format!(
            "{} exited {}: {}",
            command.get_program().to_string_lossy(),
            result.status,
            String::from_utf8_lossy(&result.stderr)
        )
        .into());
    }
    write_result?;
    Ok(String::from_utf8(result.stdout)?.trim().to_owned())
}

async fn verify_filestore(stack: &Stack) -> TestResult {
    assert_eq!(stack.sandbox(&["stat", "-c", "%a", FILEROOT])?, "700");
    assert_eq!(
        stack.sandbox(&["stat", "-f", "-c", "%T", FILEROOT])?,
        "overlayfs"
    );
    assert_eq!(stack.sandbox(&["printenv", "ES_DIR"])?, FILEROOT);
    let url = stack.call(&["port", "go-judge", "5050"], None)?;
    let client = HttpGoJudgeClient::new(
        format!("http://{url}"),
        SANDBOX_TOKEN.to_owned(),
        Duration::from_secs(10),
        4,
    )?;
    let before = stack.sandbox(&["find", FILEROOT, "-type", "f"])?;
    let id = client.upload_file(b"disk backed filestore probe").await?;
    let uploaded = stack.sandbox(&["find", FILEROOT, "-type", "f"]);
    client.delete_file(&id).await?;
    let after = stack.sandbox(&["find", FILEROOT, "-type", "f"])?;
    let uploaded = uploaded?;
    let additions: Vec<_> = uploaded
        .lines()
        .filter(|file| !before.lines().any(|old| old == *file))
        .collect();
    assert_eq!(additions.len(), 1);
    assert_eq!(stack.sandbox(&["test", "!", "-e", additions[0]])?, "");
    assert_eq!(after, before);
    eprintln!("disk filestore verified: mode 0700, overlayfs, POST and DELETE");
    Ok(())
}

fn stage_testcases(stack: &Stack) -> TestResult {
    let large_input = b"7 ".repeat(786_432);
    for (index, (input, answer)) in [
        (&b"1 2 3\n"[..], &b"6\n"[..]),
        (&b"-1 5\n"[..], &b"4\n"[..]),
        (large_input.as_slice(), &b"5505024\n"[..]),
    ]
    .into_iter()
    .enumerate()
    {
        for (ext, content) in [("in", input), ("out", answer)] {
            let file = format!("{}.{ext}", index + 1);
            stack.call(
                &[
                    "exec",
                    "-T",
                    "rhenium-judger",
                    "sh",
                    "-c",
                    "mkdir -p /data/rhenium/judge/testcase/problem_1000 &&
                 cat > /data/rhenium/judge/testcase/problem_1000/\"$1\"",
                    "sh",
                    &file,
                ],
                Some(content),
            )?;
        }
    }
    Ok(())
}

async fn rejudge(stack: &Stack) -> TestResult {
    let addr = stack.call(&["port", "rhenium-api", "8080"], None)?;
    let client = Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(620))
        .build()?;
    let login = client
        .post(format!("http://{addr}/api/auth/login"))
        .json(&json!({"username": "stress_admin", "password": ADMIN_PASSWORD}))
        .send()
        .await?
        .error_for_status()?;
    let cookie = login
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .filter_map(|value| value.split(';').next())
        .find(|value| value.starts_with("Authorization="))
        .ok_or("login did not return an Authorization cookie")?;
    let response: Value = client
        .post(format!("http://{addr}/api/admin/rejudge"))
        .header(header::COOKIE, cookie)
        .json(&json!({"scope": "problem", "problem_id": 1000}))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    assert_eq!(
        response["data"]["total_count"].as_u64(),
        Some(SUBMISSIONS as u64)
    );
    assert_eq!(response["data"]["failed_count"].as_u64(), Some(0));
    Ok(())
}

fn reconcile(output: &str, new_version: i64) -> TestResult<(usize, usize)> {
    let rows = output.lines();
    if rows.clone().count() != SUBMISSIONS {
        return Err(format!("expected {SUBMISSIONS} fixture rows, got {}", rows.count()).into());
    }
    let mut accepted = 0;
    let mut executed = 0;
    for (index, row) in rows.enumerate() {
        let values = row
            .split('|')
            .map(str::parse::<i64>)
            .collect::<Result<Vec<_>, _>>()?;
        let [id, version, status, cases, new_cases] = values.as_slice() else {
            return Err("unexpected reconciliation columns".into());
        };
        if *id != i64::try_from(index + 1)? || *version != new_version {
            return Err(format!("unexpected submission ID or stale judge version: {row}").into());
        }
        match *status {
            5..=7 => (),
            0 if *cases == 3 && *new_cases == 3 => {
                accepted += 1;
                executed += 3;
            }
            _ => {
                return Err(
                    format!("submission did not accept with all three fresh cases: {row}").into(),
                )
            }
        }
    }
    Ok((accepted, executed))
}

#[test]
fn reconciliation_rejects_terminal_failures_stale_versions_and_missing_cases() -> TestResult {
    let rows: Vec<_> = (1..=SUBMISSIONS)
        .map(|id| format!("{id}|8|0|3|3"))
        .collect();
    assert_eq!(reconcile(&rows.join("\n"), 8)?, (3000, 9000));
    for invalid in [
        "2|7|0|3|3",
        "2|8|-2|0|0",
        "2|8|4|0|0",
        "2|8|-1|3|2",
        "2|8|0|2|2",
        "2|8|0|3|0",
        "3|8|0|3|3",
    ] {
        let mut rows = rows.clone();
        rows[1] = invalid.to_owned();
        assert!(reconcile(&rows.join("\n"), 8).is_err(), "{invalid}");
    }
    Ok(())
}

fn verify_container_counters(stack: &Stack, container_id: &str) -> TestResult {
    assert_eq!(stack.call(&["ps", "-q", "go-judge"], None)?, container_id);
    let state = output(
        Command::new("docker").args([
            "inspect",
            "--format",
            "{{.State.OOMKilled}} {{.RestartCount}}",
            container_id,
        ]),
        None,
    )?;
    assert_eq!(state, "false 0");
    let events = stack.sandbox(&["cat", "/sys/fs/cgroup/memory.events"])?;
    assert_eq!(
        events
            .lines()
            .find_map(|line| line.strip_prefix("oom_kill ")),
        Some("0")
    );
    eprintln!("go-judge OOM kills: 0, restarts: 0");
    Ok(())
}

#[tokio::test]
#[ignore = "requires a dedicated Docker host with cgroup v2 and permission to run the go-judge test stack"]
async fn disk_filestore_and_three_thousand_submission_rejudge() -> TestResult {
    output(
        Command::new("docker").args(["info", "--format", "{{.CgroupVersion}}"]),
        None,
    )
    .and_then(|version| {
        if version == "2" {
            Ok(())
        } else {
            Err("cgroup v2 required".into())
        }
    })?;
    let stack = Stack::new()?;
    stack.call(
        &[
            "up", "-d", "--build", "--wait", "postgres", "redis", "rabbitmq", "go-judge",
        ],
        None,
    )?;
    let container = stack.call(&["ps", "-q", "go-judge"], None)?;
    verify_filestore(&stack).await?;
    stack.sql(include_str!("../../../../db/DB_init.sql"))?;
    stack.call(
        &[
            "exec",
            "-T",
            "rabbitmq",
            "rabbitmqctl",
            "add_vhost",
            "stress",
        ],
        None,
    )?;
    stack.call(
        &[
            "exec",
            "-T",
            "rabbitmq",
            "rabbitmqctl",
            "set_permissions",
            "-p",
            "stress",
            "rhenium",
            ".*",
            ".*",
            ".*",
        ],
        None,
    )?;
    stack.call(
        &[
            "up",
            "-d",
            "--build",
            "--wait",
            "--no-deps",
            "rhenium-api",
            "rhenium-judger",
        ],
        None,
    )?;
    stage_testcases(&stack)?;
    stack.sql(SEED)?;
    rejudge(&stack).await?;
    let deadline = Instant::now() + Duration::from_secs(1800);
    loop {
        let progress = reconcile(&stack.sql(RECONCILE)?, OLD_VERSION + 1)?;
        if progress == (SUBMISSIONS, 9000) {
            eprintln!("3,000/3,000 Accepted at judge_version=8 with 9,000 fresh case records");
            break;
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "rejudge timed out: {} accepted, {} executed cases",
                progress.0, progress.1
            )
            .into());
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let size = stack.sandbox(&["du", "-sk", FILEROOT])?;
        let kib = size
            .split_whitespace()
            .next()
            .ok_or("missing filestore size")?
            .parse::<u64>()?;
        if kib <= 32 * 1024 {
            eprintln!("post-drain filestore: {kib} KiB");
            break;
        }
        if Instant::now() >= deadline {
            return Err(format!("filestore still holds {kib} KiB after 60 seconds").into());
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    verify_container_counters(&stack, &container)
}
