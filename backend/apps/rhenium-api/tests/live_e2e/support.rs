use super::*;

pub(super) async fn health_and_openapi(
    f: &Fixture,
    admin: &Client,
) -> Result<(), Box<dyn std::error::Error>> {
    let health = get(&f.client, f, "/health").await?;
    assert_eq!(health["data"], "healthy");
    let anonymous_openapi = f
        .client
        .get(format!("{}/api-docs/openapi.json", f.base_url))
        .send()
        .await?;
    assert_eq!(anonymous_openapi.status(), StatusCode::UNAUTHORIZED);
    let openapi: Value = admin
        .get(format!("{}/api-docs/openapi.json", f.base_url))
        .send()
        .await?
        .json()
        .await?;
    let expected: Value = serde_json::from_str(
        &tokio::fs::read_to_string(repo_path("contracts/openapi.json")).await?,
    )?;
    assert_eq!(
        openapi["paths"]
            .as_object()
            .ok_or("live paths missing")?
            .len(),
        95
    );
    let operations = signature(&openapi);
    assert_eq!(operations.len(), 116);
    assert_eq!(
        operations
            .iter()
            .filter(|(path, _, _)| path.starts_with("/api/admin/monitor/"))
            .count(),
        8
    );
    assert_eq!(operations, signature(&expected));
    Ok(())
}

pub(super) async fn authentication_lifecycle(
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

pub(super) async fn login(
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

fn client_with_cookie(cookie: &str) -> Result<Client, Box<dyn std::error::Error>> {
    let mut headers = header::HeaderMap::new();
    headers.insert(header::COOKIE, header::HeaderValue::from_str(cookie)?);
    Ok(Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .default_headers(headers)
        .build()?)
}

pub(super) fn required_id(value: &Value) -> Result<i64, Box<dyn std::error::Error>> {
    value
        .pointer("/data/id")
        .and_then(Value::as_i64)
        .ok_or_else(|| "response data.id is absent or not an integer".into())
}

pub(super) async fn ensure_success(
    response: reqwest::Response,
    operation: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    if !response.status().is_success() {
        return Err(format!("{operation} failed with HTTP {}", response.status()).into());
    }
    Ok(())
}

pub(super) fn env_or_default(name: &str, default: &str) -> String {
    env::var(name)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| default.to_owned())
}

pub(super) async fn is_healthy(client: &Client, base_url: &str) -> bool {
    matches!(
        client.get(format!("{base_url}/health")).send().await,
        Ok(response) if response.status() == StatusCode::OK
    )
}

pub(super) async fn reap_child(child: &mut Child) -> std::io::Result<()> {
    loop {
        if child.try_wait()?.is_some() {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

pub(super) fn replace_database(
    url: &str,
    database: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    let mut parsed = reqwest::Url::parse(url)?;
    parsed.set_path(&format!("/{database}"));
    Ok(parsed.to_string())
}

pub(super) fn force_redis_db_15(url: &str) -> Result<String, Box<dyn std::error::Error>> {
    let mut parsed = reqwest::Url::parse(url)?;
    parsed.set_path("/15");
    Ok(parsed.to_string())
}

pub(super) fn urlencoding_path(value: &str) -> String {
    value.replace('%', "%25").replace('/', "%2F")
}
pub(super) fn repo_path(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

pub(super) async fn authenticated_client(response: reqwest::Response) -> TestResult<Client> {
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
pub(super) async fn envelope(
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
pub(super) async fn get(client: &Client, f: &Fixture, path: &str) -> TestResult<Value> {
    envelope(client.get(format!("{}{path}", f.base_url)), StatusCode::OK).await
}

fn signature(document: &Value) -> std::collections::BTreeSet<(&str, &str, &str)> {
    document["paths"]
        .as_object()
        .into_iter()
        .flatten()
        .flat_map(|(path, item)| {
            item.as_object()
                .into_iter()
                .flatten()
                .filter_map(move |(method, operation)| {
                    let id = operation["operationId"].as_str()?;
                    Some((path.as_str(), method.as_str(), id))
                })
        })
        .collect()
}
