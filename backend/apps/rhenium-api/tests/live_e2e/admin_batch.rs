use super::*;
use axum::{
    body::{to_bytes, Body},
    middleware,
    routing::get,
    Router,
};
use reqwest::Method;
use rhenium_auth::{optional_auth_middleware, SessionConfig, SessionStore};
use rhenium_infra::cache::{CacheClient, RedisKey};
use tower::ServiceExt;

pub(super) struct Secondary(pub(super) Child);

impl Drop for Secondary {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub(super) fn fixture_initial() -> String {
    ["Fixture", "Only9", "."].concat()
}

fn fixture_replacement() -> String {
    ["Fixture", "Replace9", "!"].concat()
}

fn token(response: &reqwest::Response) -> TestResult<String> {
    Ok(response
        .headers()
        .get(header::SET_COOKIE)
        .ok_or("missing cookie")?
        .to_str()?
        .split(';')
        .next()
        .and_then(|cookie| cookie.strip_prefix("Authorization="))
        .ok_or("missing session cookie value")?
        .to_owned())
}

#[allow(clippy::too_many_arguments)]
async fn rejected(
    client: &Client,
    method: Method,
    base: &str,
    route: &str,
    token: &str,
    bearer: bool,
    expected: StatusCode,
    code: &str,
) -> TestResult {
    let request = client.request(method, format!("{base}{route}"));
    let request = if bearer {
        request.bearer_auth(token)
    } else {
        request.header(header::COOKIE, format!("Authorization={token}"))
    };
    let response = request.send().await?;
    assert_eq!(response.status(), expected, "route {route}");
    let body: Value = response.json().await?;
    assert_eq!(body["code"], code, "route {route}");
    assert!(body["data"].is_null());
    assert!(body["trace_id"]
        .as_str()
        .is_some_and(|value| !value.is_empty()));
    Ok(())
}

async fn verify_optional_auth(f: &Fixture, token: &str) -> TestResult {
    let pool = PgPool::connect(&f.database_url).await?;
    let manager = redis::Client::open(f.redis_url.as_str())?
        .get_connection_manager()
        .await?;
    let store = SessionStore::with_config(CacheClient::new(manager), SessionConfig::default())?
        .with_epoch_pool(pool);
    let router = Router::new()
        .route("/fixture/optional", get(|| async { StatusCode::OK }))
        .route_layer(middleware::from_fn_with_state(
            store,
            optional_auth_middleware,
        ));
    let anonymous = router
        .clone()
        .oneshot(axum::http::Request::get("/fixture/optional").body(Body::empty())?)
        .await?;
    assert_eq!(anonymous.status(), StatusCode::OK);
    let denied = router
        .oneshot(
            axum::http::Request::get("/fixture/optional")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(denied.status(), StatusCode::FORBIDDEN);
    let body: Value = serde_json::from_slice(&to_bytes(denied.into_body(), 4096).await?)?;
    assert_eq!(body["code"], "AUTH_FIRST_PASSWORD_REQUIRED");
    Ok(())
}

async fn logout_restricted_cookie(f: &Fixture, username: &str) -> TestResult {
    let client = batch_boundaries::probe_client()?;
    let login = login(&client, &f.base_url, username, &fixture_initial()).await?;
    assert_eq!(login.status(), StatusCode::OK);
    let active = token(&login)?;
    rejected(
        &f.client,
        Method::GET,
        &f.base_url,
        "/api/users/me",
        &active,
        false,
        StatusCode::FORBIDDEN,
        "AUTH_FIRST_PASSWORD_REQUIRED",
    )
    .await?;
    let logout = f
        .client
        .post(format!("{}/api/auth/logout", f.base_url))
        .header(header::COOKIE, format!("Authorization={active}"))
        .send()
        .await?;
    assert_eq!(logout.status(), StatusCode::OK);
    assert!(logout
        .headers()
        .get(header::SET_COOKIE)
        .is_some_and(|value| {
            value.to_str().is_ok_and(|cookie| {
                cookie.starts_with("Authorization=;") && cookie.contains("Max-Age=0")
            })
        }));
    rejected(
        &f.client,
        Method::GET,
        &f.base_url,
        "/api/users/me",
        &active,
        true,
        StatusCode::UNAUTHORIZED,
        "AUTH_TOKEN_EXPIRED",
    )
    .await?;
    println!("Batch 3.5 restricted Cookie logout: 200, cookie cleared, previous Bearer 401");
    Ok(())
}

pub(super) async fn run(f: &Fixture, admin: &Client) -> TestResult {
    let spec: Value = serde_json::from_str(include_str!("../../../../../contracts/openapi.json"))?;
    let runtime: Value = admin
        .get(format!("{}/api-docs/openapi.json", f.base_url))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    assert!(
        runtime == spec,
        "CLI-generated and runtime OpenAPI documents differ"
    );
    let username = "fixture_fixed_login";
    let response = admin
        .post(format!("{}/api/admin/users/import", f.base_url))
        .json(&json!({
            "initial_password_mode": "OWNER_DEFAULT", "items": [{"username": username}]
        }))
        .send()
        .await?;
    assert_eq!(response.status(), StatusCode::CREATED);
    assert!(response
        .headers()
        .get(header::CACHE_CONTROL)
        .is_some_and(|value| value == "no-store"));
    let created: Value = response.json().await?;
    assert!(created["data"]["items"][0]["generated_password"].is_null());
    logout_restricted_cookie(f, username).await?;

    let first_login = login(&f.client, &f.base_url, username, &fixture_initial()).await?;
    assert_eq!(first_login.status(), StatusCode::OK);
    let old = token(&first_login)?;
    let second_login = login(&f.client, &f.base_url, username, &fixture_initial()).await?;
    assert_eq!(second_login.status(), StatusCode::OK);
    let active = token(&second_login)?;
    verify_optional_auth(f, &active).await?;
    let summary: Value = second_login.json().await?;
    assert_eq!(summary["data"]["first_password_required"], true);
    assert_eq!(summary["data"]["roles"], json!([]));
    assert_eq!(summary["data"]["perms"], json!([]));
    let base = &f.base_url;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = listener.local_addr()?;
    drop(listener);
    let secondary = format!("http://{address}");
    let _secondary = Secondary(f.launch_api(address, true)?);
    tokio::time::timeout(STARTUP_TIMEOUT, async {
        while !is_healthy(&f.client, &secondary).await {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await?;
    rejected(
        &f.client,
        Method::GET,
        base,
        "/api/users/me",
        &old,
        true,
        StatusCode::UNAUTHORIZED,
        "AUTH_TOKEN_EXPIRED",
    )
    .await?;
    for (method, route, bearer) in [
        (Method::GET, "/api/users/me", false),
        (Method::PUT, "/api/users/me/password", true),
        (Method::GET, "/api/admin/monitor/overview", true),
        (Method::POST, "/api/uploads/issue", true),
        (
            Method::POST,
            "/api/admin/problems/1/testcases/upload",
            false,
        ),
        (Method::GET, "/api/contests/1", false),
    ] {
        rejected(
            &f.client,
            method,
            base,
            route,
            &active,
            bearer,
            StatusCode::FORBIDDEN,
            "AUTH_FIRST_PASSWORD_REQUIRED",
        )
        .await?;
    }
    let change = format!("{base}/api/users/me/password/first");
    let oversized = f
        .client
        .put(&change)
        .bearer_auth(&active)
        .header(header::CONTENT_TYPE, "application/json")
        .body(vec![b' '; 4 * 1024 * 1024])
        .send()
        .await?;
    assert_eq!(oversized.status(), StatusCode::PAYLOAD_TOO_LARGE);
    let limit: Value = oversized.json().await?;
    assert_eq!(limit["code"], "BAD_REQUEST");
    let same = f
        .client
        .put(&change)
        .bearer_auth(&active)
        .json(&json!({"new_password": fixture_initial()}))
        .send()
        .await?;
    assert_eq!(same.status(), StatusCode::BAD_REQUEST);
    let changed = f
        .client
        .put(&change)
        .header(header::COOKIE, format!("Authorization={active}"))
        .json(&json!({"new_password": fixture_replacement()}))
        .send()
        .await?;
    assert_eq!(changed.status(), StatusCode::OK);
    assert!(changed
        .headers()
        .get(header::SET_COOKIE)
        .is_some_and(|value| value.to_str().is_ok_and(|cookie| cookie
            .starts_with("Authorization=;")
            && cookie.contains("Max-Age=0"))));
    rejected(
        &f.client,
        Method::GET,
        &secondary,
        "/api/users/me",
        &active,
        true,
        StatusCode::UNAUTHORIZED,
        "AUTH_TOKEN_EXPIRED",
    )
    .await?;
    let new_login = login(&f.client, base, username, &fixture_replacement()).await?;
    assert_eq!(new_login.status(), StatusCode::OK);
    let renewed = token(&new_login)?;
    let identity: Value = f
        .client
        .get(format!("{base}/api/users/me"))
        .bearer_auth(&renewed)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    assert_eq!(identity["data"]["password_initialized"], true);
    let repeat = f
        .client
        .put(&change)
        .bearer_auth(&renewed)
        .json(&json!({"new_password": fixture_replacement()}))
        .send()
        .await?;
    assert_eq!(repeat.status(), StatusCode::BAD_REQUEST);
    let legacy = "fixture_legacy_login";
    let seeded = admin
        .post(format!("{base}/api/admin/users/import"))
        .json(&json!({"items":[{"username":legacy,"password":fixture_initial()}]}))
        .send()
        .await?;
    assert_eq!(seeded.status(), StatusCode::CREATED);
    let legacy_login = login(&f.client, base, legacy, &fixture_initial()).await?;
    assert_eq!(legacy_login.status(), StatusCode::OK);
    let legacy_token = token(&legacy_login)?;
    let legacy_summary: Value = legacy_login.json().await?;
    assert_eq!(legacy_summary["data"]["password_initialized"], false);
    assert!(legacy_summary["data"]
        .get("first_password_required")
        .is_none());
    let redis = redis::Client::open(f.redis_url.as_str())?;
    let mut connection = redis.get_multiplexed_async_connection().await?;
    let key = RedisKey::LoginToken(&legacy_token).as_key();
    // Use a 300 s remaining TTL, above the API's 30 s renewal threshold and
    // distinct from its full 900 s TTL. Compare absolute Redis deadlines.
    let shortened: bool = redis::cmd("PEXPIRE")
        .arg(&key)
        .arg(300_000)
        .query_async(&mut connection)
        .await?;
    assert!(shortened);
    let deadline: i64 = redis::cmd("PEXPIRETIME")
        .arg(&key)
        .query_async(&mut connection)
        .await?;
    assert!(deadline > 0);
    let legacy_update = f
        .client
        .put(&change)
        .bearer_auth(&legacy_token)
        .json(&json!({"new_password":fixture_replacement()}))
        .send()
        .await?;
    assert_eq!(legacy_update.status(), StatusCode::OK);
    assert!(!legacy_update.headers().contains_key(header::SET_COOKIE));
    let after: i64 = redis::cmd("PEXPIRETIME")
        .arg(&key)
        .query_async(&mut connection)
        .await?;
    assert_eq!(
        after, deadline,
        "legacy first change moved the Redis deadline"
    );
    let remaining: i64 = redis::cmd("PTTL")
        .arg(&key)
        .query_async(&mut connection)
        .await?;
    assert!(remaining > 30_000 && remaining <= 300_000);
    let legacy_profile = f
        .client
        .get(format!("{secondary}/api/users/me"))
        .bearer_auth(&legacy_token)
        .send()
        .await?;
    assert_eq!(legacy_profile.status(), StatusCode::OK);
    println!(
        "Batch 3.5 legacy Redis deadline before={deadline} after={after} remaining_ms={remaining}"
    );
    Ok(())
}
