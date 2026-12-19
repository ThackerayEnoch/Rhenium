use super::*;
use reqwest::Method;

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

pub(super) fn client_with_cookie(cookie: &str) -> Result<Client, Box<dyn std::error::Error>> {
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

pub(super) async fn get(client: &Client, base: &str, path: &str) -> TestResult<Value> {
    envelope(client.get(format!("{base}{path}")), StatusCode::OK).await
}

pub(super) async fn send(
    client: &Client,
    method: Method,
    base: &str,
    path: &str,
    body: Value,
    status: StatusCode,
) -> TestResult<Value> {
    envelope(
        client.request(method, format!("{base}{path}")).json(&body),
        status,
    )
    .await
}

pub(super) async fn rejected(
    request: reqwest::RequestBuilder,
    status: StatusCode,
    code: &str,
) -> TestResult {
    let response = request.send().await?;
    let actual = response.status();
    let body: Value = response.json().await?;
    assert_eq!(actual, status, "{body}");
    assert_eq!(body["code"], code, "{body}");
    Ok(())
}
