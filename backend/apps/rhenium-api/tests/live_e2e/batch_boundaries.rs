use super::*;

const MIGRATED_USER: &str = "fixture_migrated";

pub(super) fn probe_client() -> TestResult<Client> {
    // Keep the added probes on a separate client IP from the original journey.
    let mut headers = header::HeaderMap::new();
    headers.insert(
        "X-Real-IP",
        header::HeaderValue::from_static("203.0.113.73"),
    );
    Ok(Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .default_headers(headers)
        .build()?)
}

pub(super) async fn upgrade_from_0007(pool: &PgPool) -> TestResult {
    let restriction_exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM information_schema.columns
         WHERE table_schema='public' AND table_name='user_account'
           AND column_name='must_change_initial_password')",
    )
    .fetch_one(pool)
    .await?;
    assert!(!restriction_exists, "fixture must be inserted before 0008");
    let hash = rhenium_auth::hash_password(admin_batch::fixture_initial()).await?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO user_account (username, nickname, password_hash, password_initialized)
         VALUES ($1, 'Migration fixture', $2, false) RETURNING id",
    )
    .bind(MIGRATED_USER)
    .bind(hash)
    .fetch_one(pool)
    .await?;
    let path = repo_path("db/migrations/0008_user_fixed_initial_password.sql");
    let migration = tokio::fs::read_to_string(path).await?;
    sqlx::raw_sql(AssertSqlSafe(migration))
        .execute(pool)
        .await?;
    let stored: (String, bool, bool) = sqlx::query_as(
        "SELECT username, password_initialized, must_change_initial_password
         FROM user_account WHERE id=$1",
    )
    .bind(id)
    .fetch_one(pool)
    .await?;
    assert_eq!(stored, (MIGRATED_USER.into(), false, false));
    Ok(())
}

pub(super) async fn verify_migrated_login(f: &Fixture) -> TestResult {
    let response = login(
        &probe_client()?,
        &f.base_url,
        MIGRATED_USER,
        &admin_batch::fixture_initial(),
    )
    .await?;
    assert_eq!(response.status(), StatusCode::OK);
    let identity = get(&authenticated_client(response).await?, f, "/api/users/me").await?;
    assert_eq!(identity["data"]["username"], MIGRATED_USER);
    assert_eq!(identity["data"]["password_initialized"], false);
    assert!(identity["data"].get("first_password_required").is_none());
    println!("Batch 3.4 migration: pre-0008 user remains unrestricted after upgrade");
    Ok(())
}

pub(super) async fn verify_disabled_configurations(f: &Fixture) -> TestResult {
    let database = PgPoolOptions::new().connect(&f.database_url).await?;
    for (label, fixed) in [("missing", None), ("invalid", Some("invalid-fixture"))] {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let address = listener.local_addr()?;
        drop(listener);
        let base = format!("http://{address}");
        let mut child = admin_batch::Secondary(f.launch_api_with_fixed(address, true, fixed)?);
        let outcome = verify_import_modes(f, &base, label, &database).await;
        let cleanup = child.0.kill().and_then(|()| child.0.wait());
        outcome?;
        cleanup?;
        println!("Batch 3.4 {label} configuration: fixed returns 400, other modes return 201");
    }
    database.close().await;
    Ok(())
}

async fn verify_import_modes(
    f: &Fixture,
    base: &str,
    label: &str,
    database: &PgPool,
) -> TestResult {
    tokio::time::timeout(STARTUP_TIMEOUT, async {
        while !is_healthy(&f.client, base).await {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await?;
    let probe = probe_client()?;
    let admin =
        authenticated_client(login(&probe, base, ADMIN_USERNAME, ADMIN_PASSWORD).await?).await?;
    let import = format!("{base}/api/admin/users/import");
    let rejected = format!("f_{label}_fixed");
    let fixed = admin
        .post(&import)
        .json(&json!({"initial_password_mode":"OWNER_DEFAULT","items":[{"username":rejected}]}))
        .send()
        .await?;
    assert_eq!(fixed.status(), StatusCode::BAD_REQUEST, "{label}");
    let result: Value = fixed.json().await?;
    assert_eq!(result["code"], "INITIAL_PASSWORD_MODE_UNAVAILABLE");
    assert!(result["data"].is_null());
    let exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM user_account WHERE username=$1)")
            .bind(&rejected)
            .fetch_one(database)
            .await?;
    assert!(
        !exists,
        "{label} configuration must not create a fixed user"
    );
    let custom = format!("f_{label}_custom");
    let random = format!("f_{label}_random");
    let legacy = format!("f_{label}_legacy");
    let random_fixture = ["Fixture", "A2", "b"].concat();
    for (username, body) in [
        (
            &custom,
            json!({"initial_password_mode":"CUSTOM_UNIFORM","initial_password":admin_batch::fixture_initial(),
                   "items":[{"username":custom}]}),
        ),
        (
            &random,
            json!({"initial_password_mode":"RANDOM_ALPHANUMERIC_10",
                   "items":[{"username":random,"password":random_fixture}]}),
        ),
        (&legacy, json!({"items":[{"username":legacy}]})),
    ] {
        let response = admin.post(&import).json(&body).send().await?;
        assert_eq!(
            response.status(),
            StatusCode::CREATED,
            "{label}: {username}"
        );
        let result: Value = response.json().await?;
        assert_eq!(result["data"]["items"][0]["user"]["username"], *username);
        let generated = &result["data"]["items"][0]["generated_password"];
        assert!(if username == &legacy {
            generated.is_string()
        } else {
            generated.is_null()
        });
    }
    Ok(())
}
