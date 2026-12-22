use axum::{http::StatusCode, response::IntoResponse};
use rhenium_core::{AppError, ErrorCode, JudgeCaseMode};
use rhenium_problem::problem::{validate_problem, ProblemExampleDto, ProblemWrite};
use serde_json::{json, Value};
use sqlx::postgres::PgPoolOptions;
use std::{env, process::Stdio, time::Duration};
use tokio::{io::AsyncWriteExt, process::Command};

fn problem() -> ProblemWrite {
    ProblemWrite {
        display_id: Some(" Rhenium_1-2 ".into()),
        title: " 混合题名 ABC 🐈 ".into(),
        description: None,
        input_desc: None,
        output_desc: None,
        examples: Vec::new(),
        hint: None,
        visibility: 1,
        judge_mode: "default".into(),
        judge_case_mode: JudgeCaseMode::default(),
        spj_code: None,
        spj_language: None,
        time_limit_ms: 1000,
        memory_limit_mb: 256,
        stack_limit_mb: 64,
        remove_end_blank: true,
        code_share: false,
        open_case_result: false,
        language_ids: vec![1],
        tag_ids: Vec::new(),
    }
}

fn assert_validation(request: &ProblemWrite, expected: &str) {
    let result = validate_problem(request);
    assert!(
        matches!(&result, Err(AppError::Business {code: ErrorCode::ValidationFailed, message, ..}) if message == expected),
        "{result:?}"
    );
    if let Err(error) = result {
        assert_eq!(error.into_response().status(), StatusCode::BAD_REQUEST);
    }
}

#[test]
fn validates_problem_fields_with_specific_safe_messages() {
    let mut request = problem();
    request.display_id = Some("题目-1".into());
    assert_validation(
        &request,
        "展示编号仅支持字母、数字、下划线和连字符，且不超过 32 个字符",
    );
    request = problem();
    request.visibility = 0;
    assert_validation(&request, "题目可见性必须为公开(1)或隐藏(2)");
    request = problem();
    request.time_limit_ms = 99;
    assert_validation(&request, "时间限制需在 100 至 30000 ms 之间");
    request = problem();
    request.memory_limit_mb = 2049;
    assert_validation(&request, "内存限制需在 16 至 2048 MiB 之间");
    request = problem();
    request.stack_limit_mb = 15;
    assert_validation(&request, "栈限制需在 16 至 2048 MiB 之间");
    request = problem();
    request.description = Some("题意\0".into());
    assert_validation(&request, "题面内容不能包含非法字符");
}

#[test]
fn counts_title_by_unicode_scalars_and_each_example_side_by_utf8_bytes() -> Result<(), AppError> {
    let request = validate_problem(&problem())?;
    assert_eq!(request.title, "混合题名 ABC 🐈");
    assert_eq!(request.display_id.as_deref(), Some("Rhenium_1-2"));

    let mut request = problem();
    request.title = format!(" {}A ", "🐈".repeat(127));
    request.examples = vec![ProblemExampleDto {
        input: "猫".repeat(21_845) + "1",
        output: "🐈".repeat(16_384),
    }];
    assert_eq!(validate_problem(&request)?.title.chars().count(), 128);
    request.title = "🐈".repeat(129);
    assert_validation(
        &request,
        "题目标题不能为空，不能包含非法字符，且不超过 128 个字符",
    );
    request.title = problem().title;
    let example_error = "样例数量不能超过 20 组，且单组输入输出各自不超过 64 KiB";
    request.examples[0].input.push('1');
    assert_validation(&request, example_error);
    request.examples[0].input.pop();
    request.examples[0].output.push('1');
    assert_validation(&request, example_error);
    request.examples[0].output = "\0".into();
    assert_validation(&request, example_error);
    Ok(())
}

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const VIEWER_USERNAME: &str = "visibility_viewer";
const VIEWER_PASSWORD: &str = "Visibility-viewer-fixture-29!";

// Use a disposable API stack, an empty problem catalog with migration 0010,
// and a bootstrap admin. Set PROBLEM_E2E_DB_URL, PROBLEM_E2E_API_URL,
// PROBLEM_E2E_ADMIN_USERNAME, and PROBLEM_E2E_ADMIN_PASSWORD.
#[tokio::test]
#[ignore = "requires a disposable API stack and pre-0011 database"]
async fn legacy_visibility_is_hidden_and_disabled_language_links_do_not_block_updates() -> TestResult
{
    let database_url = env::var("PROBLEM_E2E_DB_URL")?;
    let api = env::var("PROBLEM_E2E_API_URL")?;
    let username = env::var("PROBLEM_E2E_ADMIN_USERNAME")?;
    let password = env::var("PROBLEM_E2E_ADMIN_PASSWORD")?;
    let pool = PgPoolOptions::new()
        .acquire_timeout(Duration::from_secs(5))
        .connect(&database_url)
        .await?;
    let mut tx = pool.begin().await?;
    let empty: bool = sqlx::query_scalar("SELECT NOT EXISTS (SELECT 1 FROM problem)")
        .fetch_one(&mut *tx)
        .await?;
    assert!(empty, "a fresh disposable database is required");
    let enabled: i64 =
        sqlx::query_scalar("SELECT id FROM language WHERE name = 'C++ 17' AND is_enabled")
            .fetch_one(&mut *tx)
            .await?;
    let disabled: i64 = sqlx::query_scalar(
        "INSERT INTO language (name, is_enabled) VALUES ('Python2 E2E', FALSE) RETURNING id",
    )
    .fetch_one(&mut *tx)
    .await?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO problem (display_id, title, visibility, created_by, updated_by)
         SELECT 'E2E_LEGACY', 'Legacy problem', 3, id, id FROM user_account WHERE username = $1
         RETURNING id",
    )
    .bind(&username)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query("INSERT INTO problem_language (problem_id, language_id) VALUES ($1, $2), ($1, $3)")
        .bind(id)
        .bind(enabled)
        .bind(disabled)
        .execute(&mut *tx)
        .await?;
    let public_id: i64 = sqlx::query_scalar(
        "INSERT INTO problem (display_id, title, visibility)
         VALUES ('E2E_DUPLICATE', 'Public control', 1) RETURNING id",
    )
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;

    let legacy_route = format!("/api/problems/{id}");
    let public_route = format!("/api/problems/{public_id}");
    let (status, _, _) = http(&api, &legacy_route, "GET", None, None).await?;
    assert_eq!(
        status, 401,
        "the anonymous problem detail request must hit the login wall"
    );

    let (status, _, registered) = http(
        &api,
        "/api/auth/register",
        "POST",
        None,
        Some(json!({
            "username": VIEWER_USERNAME, "password": VIEWER_PASSWORD,
            "nickname": "Visibility viewer", "email": null, "student_no": null
        })),
    )
    .await?;
    assert_eq!(status, 201, "{registered}");
    let (status, viewer, viewer_login) = http(
        &api,
        "/api/auth/login",
        "POST",
        None,
        Some(json!({"username": VIEWER_USERNAME, "password": VIEWER_PASSWORD})),
    )
    .await?;
    assert_eq!(status, 200, "{viewer_login}");
    assert_eq!(viewer_login["data"]["roles"], json!(["user"]));
    let permissions = viewer_login["data"]["perms"]
        .as_array()
        .ok_or("viewer permissions missing")?;
    assert!(!permissions
        .iter()
        .any(|permission| permission.as_str() == Some("problem:view:all")));
    let viewer = viewer.ok_or("viewer session cookie missing")?;
    let (status, _, public) = http(&api, &public_route, "GET", Some(&viewer), None).await?;
    assert_eq!(status, 200, "{public}");
    assert_eq!(public["data"]["id"], public_id);
    let (status, _, hidden) = http(&api, &legacy_route, "GET", Some(&viewer), None).await?;
    assert_eq!(status, 403, "{hidden}");
    assert_eq!(hidden["code"], "PROBLEM_HIDDEN");

    let (status, cookie, _) = http(
        &api,
        "/api/auth/login",
        "POST",
        None,
        Some(json!({"username": username, "password": password})),
    )
    .await?;
    assert_eq!(status, 200);
    let cookie = cookie.ok_or("admin session cookie missing")?;

    let route = format!("/api/admin/problems/{id}");
    let (status, _, admin) = http(&api, &route, "GET", Some(&cookie), None).await?;
    assert_eq!(status, 200);
    assert_eq!(admin["data"]["language_ids"], json!([enabled]));

    let mut request = json!({
        "display_id": "E2E_LEGACY", "title": "Edited problem", "examples": [],
        "visibility": 2, "judge_mode": "default", "time_limit_ms": 1000,
        "memory_limit_mb": 256, "stack_limit_mb": 64,
        "remove_end_blank": true, "code_share": false, "open_case_result": false,
        "language_ids": admin["data"]["language_ids"], "tag_ids": []
    });
    let (status, _, updated) =
        http(&api, &route, "PUT", Some(&cookie), Some(request.clone())).await?;
    assert_eq!(status, 200);
    assert_eq!(updated["data"]["title"], "Edited problem");
    request["language_ids"] = json!([disabled]);
    let (status, _, unsupported) =
        http(&api, &route, "PUT", Some(&cookie), Some(request.clone())).await?;
    assert_eq!(status, 400);
    assert_eq!(unsupported["code"], "SUBMISSION_LANGUAGE_UNSUPPORTED");
    request["language_ids"] = json!([enabled]);
    request["display_id"] = json!("E2E_DUPLICATE");
    let (status, _, duplicate) = http(&api, &route, "PUT", Some(&cookie), Some(request)).await?;
    assert_eq!(status, 409);
    assert_eq!(duplicate["code"], "PROBLEM_ALREADY_EXISTS");
    println!("verified live API: anonymous 401, ordinary user public 200 and legacy 403 PROBLEM_HIDDEN, admin filtered GET and valid PUT, disabled language 400, duplicate display ID 409");
    Ok(())
}

async fn http(
    api: &str,
    route: &str,
    method: &str,
    cookie: Option<&str>,
    body: Option<Value>,
) -> TestResult<(u16, Option<String>, Value)> {
    let mut cmd = Command::new("curl");
    cmd.args([
        "--silent",
        "--show-error",
        "--max-time",
        "10",
        "--noproxy",
        "*",
        "--include",
        "--request",
        method,
    ]);
    if let Some(cookie) = cookie {
        cmd.args(["--cookie", cookie]);
    }
    if body.is_some() {
        cmd.args([
            "--header",
            "Content-Type: application/json",
            "--data-binary",
            "@-",
        ])
        .stdin(Stdio::piped());
    }
    let mut child = cmd
        .arg(format!("{api}{route}"))
        .stdout(Stdio::piped())
        .spawn()?;
    if let Some(body) = body {
        child
            .stdin
            .take()
            .ok_or("curl stdin missing")?
            .write_all(body.to_string().as_bytes())
            .await?;
    }
    let response = child.wait_with_output().await?;
    if !response.status.success() {
        return Err(format!("curl exited {}", response.status).into());
    }
    let raw = String::from_utf8(response.stdout)?;
    let (headers, body) = raw.split_once("\r\n\r\n").ok_or("HTTP body missing")?;
    let status = headers
        .split_whitespace()
        .nth(1)
        .ok_or("HTTP status missing")?
        .parse()?;
    let cookie = headers
        .lines()
        .filter_map(|line| line.split_once(": "))
        .filter(|(name, _)| name.eq_ignore_ascii_case("set-cookie"))
        .filter_map(|(_, value)| value.split(';').next())
        .find(|value| value.starts_with("Authorization="))
        .map(str::to_owned);
    Ok((status, cookie, serde_json::from_str(body)?))
}
