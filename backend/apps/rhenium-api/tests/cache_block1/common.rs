use super::*;

pub(crate) async fn run_cache_bypass_journey(fixture: &mut Fixture) -> TestResult {
    let client = redis::Client::open(fixture.redis_url.as_str())?;
    let mut connection = client.get_multiplexed_async_connection().await?;
    let stale_envelope = json!({
        "schema_ver": 1,
        "epoch_tuple": "e1",
        "published_at_ms": 1,
        "valid_until_ms": null,
        "entry": {"kind": "found", "value": []}
    })
    .to_string();
    let _: () = redis::cmd("SET")
        .arg("rhenium:cache:v2:{languages_global_e1}:d")
        .arg(stale_envelope)
        .query_async(&mut connection)
        .await?;
    let _: () = redis::cmd("SET")
        .arg("rhenium:problem:languages:all")
        .arg("[]")
        .query_async(&mut connection)
        .await?;
    fixture.start_api_with_cache_bypass()?;
    fixture.wait_until_healthy().await?;
    let admin = authenticated_client(
        login(
            &fixture.client,
            &fixture.base_url,
            ADMIN_USERNAME,
            ADMIN_PASSWORD,
        )
        .await?,
    )
    .await?;
    let languages = get(&admin, fixture, "/api/languages").await?;
    let names: Vec<_> = languages["data"]
        .as_array()
        .ok_or("language response data must be an array")?
        .iter()
        .filter_map(|language| language["name"].as_str())
        .collect();
    assert_eq!(names.len(), 7);
    assert!(names.contains(&"C++ 17"));
    assert!(names.contains(&"Rust"));
    fixture.stop_api_with_sigterm().await
}

pub(crate) fn business_loader_log_count(
    log_a: &std::path::Path,
    log_b: &std::path::Path,
    cache_tag: &str,
) -> TestResult<usize> {
    use audit_regressions::cache_events;
    Ok(cache_events(log_a, cache_tag)?[0] + cache_events(log_b, cache_tag)?[0])
}

pub(crate) async fn create_cache_test_contest(
    fixture: &Fixture,
    admin: &Client,
    problem_id: i64,
    contest_language: i64,
) -> TestResult<i64> {
    let now = time::OffsetDateTime::now_utc();
    let start = (now - time::Duration::minutes(5))
        .format(&time::format_description::well_known::Rfc3339)?;
    let end = (now + time::Duration::minutes(60))
        .format(&time::format_description::well_known::Rfc3339)?;
    let contest = envelope(
        admin
            .post(format!("{}/api/admin/contests", fixture.base_url))
            .json(&json!({
                "title": "Cache Coalescing Contest",
                "description": "Shared scoreboard fixture",
                "access_mode": "public",
                "password": null,
                "start_time": start,
                "end_time": end,
                "is_visible": true,
                "hide_admin_in_rank": false,
                "code_share": true,
                "open_case_result": true,
                "language_ids": [contest_language],
                "problems": [{
                    "problem_id": problem_id,
                    "display_seq": 0,
                    "time_limit_ms": 1500,
                    "memory_limit_mb": 256,
                    "stack_limit_mb": 128
                }],
                "collaborator_ids": [],
                "participant_ids": []
            })),
        StatusCode::CREATED,
    )
    .await?;
    required_id(&contest)
}

#[test]
#[ignore = "child process entry point for the ignored cache coalescing fixture"]
pub(crate) fn cache_coalescing_child_process() -> TestResult {
    let redis_url = env::var("RHENIUM_CACHE_BLOCK1_REDIS_URL")?;
    let tag = env::var("RHENIUM_CACHE_BLOCK1_TAG")?;
    let counter_key = env::var("RHENIUM_CACHE_BLOCK1_COUNTER_KEY")?;
    let metrics_path = env::var("RHENIUM_CACHE_BLOCK1_METRICS_PATH")?;
    let runtime = tokio::runtime::Runtime::new()?;
    let loader_calls = runtime.block_on(async move {
        let redis_client = redis::Client::open(redis_url)?;
        let manager = redis::aio::ConnectionManager::new(redis_client.clone()).await?;
        let cache = rhenium_infra::cache::CacheClient::new(manager);
        let epoch_tuple = "e1".to_owned();
        let mut requests = tokio::task::JoinSet::new();
        for _ in 0..100 {
            let cache = cache.clone();
            let tag = tag.clone();
            let epoch_tuple = epoch_tuple.clone();
            let counter_key = counter_key.clone();
            let redis_client = redis_client.clone();
            requests.spawn(async move {
                cache
                    .get_or_load_locked(
                        rhenium_infra::cache::CacheLoadSpec::new(
                            &tag,
                            &epoch_tuple,
                            15_000,
                            (rhenium_core::ErrorCode::UserNotFound, "missing"),
                            cache.cache_config(),
                        ),
                        move || async move {
                            let mut connection = redis_client
                                .get_multiplexed_async_connection()
                                .await
                                .map_err(rhenium_core::AppError::internal)?;
                            let _: i64 = redis::cmd("INCR")
                                .arg(counter_key)
                                .query_async(&mut connection)
                                .await
                                .map_err(rhenium_core::AppError::internal)?;
                            tokio::time::sleep(Duration::from_millis(100)).await;
                            Ok(Some("coalesced".to_owned()))
                        },
                    )
                    .await
            });
        }
        while let Some(result) = requests.join_next().await {
            assert_eq!(result??, "coalesced");
        }
        Ok::<_, Box<dyn std::error::Error>>(cache.metrics().snapshot().business_loader_calls)
    })?;
    std::fs::write(metrics_path, loader_calls.to_string())?;
    Ok(())
}

pub(crate) async fn authentication_lifecycle(
    f: &Fixture,
) -> Result<(Client, Client), Box<dyn std::error::Error>> {
    let unauthenticated = Client::builder().timeout(REQUEST_TIMEOUT).build()?;
    let response = login(
        &unauthenticated,
        &f.base_url,
        ADMIN_USERNAME,
        ADMIN_PASSWORD,
    )
    .await?;
    assert_eq!(response.status(), StatusCode::OK);
    let set_cookie = response
        .headers()
        .get(header::SET_COOKIE)
        .and_then(|value| value.to_str().ok())
        .ok_or("admin login omitted Set-Cookie")?;
    assert!(
        set_cookie.to_ascii_lowercase().contains("httponly"),
        "Authorization cookie must be HttpOnly"
    );
    let admin_cookie = set_cookie
        .split(';')
        .next()
        .ok_or("invalid Set-Cookie header")?;
    let admin = client_with_cookie(admin_cookie)?;
    let body: Value = response.json().await?;
    assert!(
        body.get("data").and_then(|d| d.get("token")).is_none(),
        "login JSON must not disclose bearer token"
    );
    let me: Value = admin
        .get(format!("{}/api/users/me", f.base_url))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    assert_eq!(me["code"], "OK");

    let registration = f.client.post(format!("{}/api/auth/register", f.base_url))
        .json(&json!({"username":STUDENT_USERNAME,"password":STUDENT_PASSWORD,"nickname":"E2E Student","email":null,"student_no":null}))
        .send().await?;
    assert_eq!(registration.status(), StatusCode::CREATED);
    let student_login = login(
        &unauthenticated,
        &f.base_url,
        STUDENT_USERNAME,
        STUDENT_PASSWORD,
    )
    .await?;
    assert_eq!(student_login.status(), StatusCode::OK);
    let student_cookie = student_login
        .headers()
        .get(header::SET_COOKIE)
        .and_then(|value| value.to_str().ok())
        .ok_or("student login omitted Set-Cookie")?;
    let student = client_with_cookie(
        student_cookie
            .split(';')
            .next()
            .ok_or("invalid Set-Cookie header")?,
    )?;
    let profile = student
        .put(format!("{}/api/users/me", f.base_url))
        .json(&json!({"nickname":"E2E Learner","email":null,"profile":null}))
        .send()
        .await?;
    assert_eq!(profile.status(), StatusCode::OK);
    assert_eq!(
        student
            .put(format!("{}/api/users/me/password", f.base_url))
            .json(
                &json!({"old_password":STUDENT_PASSWORD,"new_password":"E2e-student-Password-43!"})
            )
            .send()
            .await?
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        student
            .get(format!("{}/api/users/me", f.base_url))
            .send()
            .await?
            .status(),
        StatusCode::UNAUTHORIZED
    );
    let response = login(
        &f.client,
        &f.base_url,
        STUDENT_USERNAME,
        "E2e-student-Password-43!",
    )
    .await?;
    let student = authenticated_client(response).await?;
    let forbidden = student
        .get(format!("{}/api/admin/roles", f.base_url))
        .send()
        .await?;
    assert_eq!(forbidden.status(), StatusCode::FORBIDDEN);
    let forbidden_body: Value = forbidden.json().await?;
    assert_eq!(forbidden_body["code"], "PERM_FORBIDDEN");
    assert_eq!(
        student
            .post(format!("{}/api/auth/logout", f.base_url))
            .send()
            .await?
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        student
            .get(format!("{}/api/users/me", f.base_url))
            .send()
            .await?
            .status(),
        StatusCode::UNAUTHORIZED
    );
    let response = login(
        &f.client,
        &f.base_url,
        STUDENT_USERNAME,
        "E2e-student-Password-43!",
    )
    .await?;
    let student = authenticated_client(response).await?;
    Ok((admin, student))
}

pub(crate) async fn login(
    client: &Client,
    base: &str,
    username: &str,
    password: &str,
) -> Result<reqwest::Response, reqwest::Error> {
    client
        .post(format!("{base}/api/auth/login"))
        .json(&json!({"username":username,"password":password}))
        .send()
        .await
}

pub(crate) fn client_with_cookie(cookie: &str) -> Result<Client, Box<dyn std::error::Error>> {
    let mut headers = header::HeaderMap::new();
    headers.insert(header::COOKIE, header::HeaderValue::from_str(cookie)?);
    Ok(Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .default_headers(headers)
        .build()?)
}

pub(crate) fn required_id(value: &Value) -> Result<i64, Box<dyn std::error::Error>> {
    value
        .pointer("/data/id")
        .and_then(Value::as_i64)
        .ok_or_else(|| "response data.id is absent or not an integer".into())
}

pub(crate) async fn ensure_success(
    response: reqwest::Response,
    operation: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    if !response.status().is_success() {
        return Err(format!("{operation} failed with HTTP {}", response.status()).into());
    }
    Ok(())
}

pub(crate) fn env_or_default(name: &str, default: &str) -> String {
    env::var(name)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| default.to_owned())
}

pub(crate) async fn is_healthy(client: &Client, base_url: &str) -> bool {
    matches!(
        client.get(format!("{base_url}/health")).send().await,
        Ok(response) if response.status() == StatusCode::OK
    )
}

pub(crate) async fn reap_child(child: &mut Child) -> std::io::Result<()> {
    loop {
        if child.try_wait()?.is_some() {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

pub(crate) fn replace_database(
    url: &str,
    database: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    let mut parsed = reqwest::Url::parse(url)?;
    parsed.set_path(&format!("/{database}"));
    Ok(parsed.to_string())
}

pub(crate) fn urlencoding_path(value: &str) -> String {
    value.replace('%', "%25").replace('/', "%2F")
}
pub(crate) fn repo_path(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

pub(crate) async fn authenticated_client(response: reqwest::Response) -> TestResult<Client> {
    assert_eq!(response.status(), StatusCode::OK);
    let cookie = response
        .headers()
        .get(header::SET_COOKIE)
        .ok_or("missing cookie")?
        .to_str()?
        .split(';')
        .next()
        .ok_or("empty cookie")?;
    assert!(cookie.starts_with("Authorization="));
    client_with_cookie(cookie)
}
pub(crate) async fn envelope(
    request: reqwest::RequestBuilder,
    status: StatusCode,
) -> TestResult<Value> {
    let response = request.send().await?;
    let actual = response.status();
    let url = response.url().clone();
    let text = response.text().await?;
    assert_eq!(
        actual, status,
        "unexpected HTTP status for {url}: body={text}"
    );
    let body: Value = serde_json::from_str(&text)?;
    assert_eq!(body["code"], "OK");
    assert!(body["message"].is_string());
    assert!(body["trace_id"].is_string());
    Ok(body)
}
pub(crate) async fn get(client: &Client, f: &Fixture, path: &str) -> TestResult<Value> {
    envelope(client.get(format!("{}{path}", f.base_url)), StatusCode::OK).await
}

#[test]
fn drain_probe_rejects_bad_inputs_and_probe_configuration_without_polling() -> TestResult {
    let directory = env::temp_dir().join(format!("rhenium-drain-probe-{}", Uuid::new_v4()));
    std::fs::create_dir(&directory)?;
    let failing = directory.join("failing");
    write_probe(&failing, "exit 77\n")?;
    let command = |probe: &std::path::Path, budget: &str, poll: &str| {
        Command::new("bash")
            .arg(repo_path("scripts/cache-cutover-gate.sh"))
            .arg("cutover")
            .env("CACHE_CUTOVER_DRAIN_PROBE", probe)
            .env("CACHE_CUTOVER_TIMEOUT_SECS", budget)
            .env("CACHE_CUTOVER_POLL_SECS", poll)
            .output()
    };
    for invalid in [
        "",
        "0",
        "-1",
        "1+1",
        "0008",
        "1000000000",
        "18446744073709551616",
    ] {
        assert_eq!(command(&failing, invalid, "1")?.status.code(), Some(2));
        assert_eq!(command(&failing, "1", invalid)?.status.code(), Some(2));
    }
    assert_eq!(
        command(&directory.join("missing"), "999999999", "1")?
            .status
            .code(),
        Some(2)
    );
    assert_eq!(
        command(&directory, "1", "999999999")?.status.code(),
        Some(2)
    );
    assert_eq!(command(&failing, "1", "1")?.status.code(), Some(77));
    std::fs::remove_dir_all(directory)?;
    Ok(())
}
pub(super) async fn spawn_node(
    fixture: &mut Fixture,
    log: &std::path::Path,
    options: &[(&str, &str)],
) -> TestResult<String> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let addr = listener.local_addr()?;
    drop(listener);
    let output = std::fs::File::create(log)?;
    fixture.extra_children.push(
        Command::new(env!("CARGO_BIN_EXE_rhenium-api"))
            .env_remove("RHENIUM_CONFIG")
            .env("DATABASE_URL", &fixture.database_url)
            .env("REDIS_URL", &fixture.redis_url)
            .env("AMQP_URL", &fixture.rabbit_base_url)
            .env("DATA_DIR", &fixture.data_dir)
            .env("API_BIND_ADDR", addr.to_string())
            .env("CACHE_V2_READ_ENABLED", "true")
            .env("RUST_LOG", "info")
            .envs(options.iter().copied())
            .stdin(Stdio::null())
            .stderr(output.try_clone()?)
            .stdout(output)
            .spawn()?,
    );
    let base = format!("http://{addr}");
    tokio::time::timeout(STARTUP_TIMEOUT, async {
        while !is_healthy(&fixture.client, &base).await {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await?;
    Ok(base)
}
#[test]
fn loader_log_count_matches_ansi_decorated_fields_and_cache_tag() -> TestResult {
    let directory = env::temp_dir().join(format!("rhenium-loader-{}", Uuid::new_v4()));
    std::fs::create_dir(&directory)?;
    let (first, second) = (directory.join("a.log"), directory.join("b.log"));
    std::fs::write(&first, "rhenium_cache: \x1b[3mcache_tag\x1b[0m\x1b[2m=\x1b[0m\"languages_global_e1\" business_loader_calls\x1b[0m=1\n")?;
    std::fs::write(&second, "rhenium_cache: cache_tag=\"languages_global_e1\" business_loader_calls=1\nrhenium_cache: cache_tag=\"different_e1\" business_loader_calls=1\nrhenium_cache: cache_tag=\"languages_global_e1\" business_loader_calls=10\n")?;
    let first_count = business_loader_log_count(&first, &first, "languages_global_")?;
    let count = business_loader_log_count(&first, &second, "languages_global_")?;
    std::fs::remove_dir_all(directory)?;
    assert_eq!(first_count, 2);
    assert_eq!(count, 2);
    Ok(())
}
