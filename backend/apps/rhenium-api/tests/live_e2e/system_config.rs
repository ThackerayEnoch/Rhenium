use super::*;
use rhenium_infra::cache::RedisKey;

#[path = "system_config_atomic.rs"]
mod atomic;

const REGISTRATION: &str = "/api/auth/registration-policy";
const FEATURES: &str = "/api/system/feature-policy";
const SETTINGS: &str = "/api/admin/system-configs";
const CONFIG_KEYS: [&str; 4] = ["site.basic", "home.banners", "auth.policy", "site.features"];

pub(super) async fn run(f: &Fixture, admin: &Client) -> TestResult {
    let db = PgPool::connect(&f.database_url).await?;
    policy_reads(f, admin, &db).await?;
    let reader = operator(f, &db, "config_viewer", "system_config:view").await?;
    let writer = operator(f, &db, "config_writer", "system_config:update").await?;
    revisions_and_permissions(f, admin, &reader, &writer, &db).await?;
    revoked_while_waiting(f, &reader, &writer, &db).await?;
    atomic::run(f, admin, &reader, &db).await?;
    db.close().await;
    Ok(())
}

async fn operator(f: &Fixture, db: &PgPool, name: &str, permission: &str) -> TestResult<Client> {
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO user_account(username, password_hash, nickname, password_initialized)
         SELECT $1, password_hash, $1, TRUE FROM user_account WHERE username = $2 RETURNING id",
    )
    .bind(name)
    .bind(ADMIN_USERNAME)
    .fetch_one(db)
    .await?;
    let role_id: i64 =
        sqlx::query_scalar("INSERT INTO role(name, code) VALUES ($1, $1) RETURNING id")
            .bind(name)
            .fetch_one(db)
            .await?;
    assert_eq!(
        sqlx::query("INSERT INTO role_permission(role_id, permission_id) SELECT $1, id FROM permission WHERE code=$2")
            .bind(role_id).bind(permission).execute(db).await?.rows_affected(),
        1,
    );
    sqlx::query("INSERT INTO user_role(user_id, role_id) VALUES($1, $2)")
        .bind(user_id)
        .bind(role_id)
        .execute(db)
        .await?;
    authenticated_client(login(&f.client, &f.base_url, name, ADMIN_PASSWORD).await?).await
}

async fn policy_reads(f: &Fixture, admin: &Client, db: &PgPool) -> TestResult {
    let defaults =
        json!({"allow_register":true,"require_student_no":false,"allow_legacy_login":false});
    assert_eq!(
        policy(&f.client, &f.base_url, REGISTRATION).await?,
        defaults
    );
    assert_eq!(
        policy(admin, &f.base_url, FEATURES).await?,
        all_features(true)
    );
    rejected(
        f.client.get(format!("{}{FEATURES}", f.base_url)),
        StatusCode::UNAUTHORIZED,
        "AUTH_UNAUTHORIZED",
    )
    .await?;
    assert!(get(admin, f, "/api/system/config").await?["data"]
        .get("site.features")
        .is_none());

    sqlx::query("DELETE FROM system_config WHERE key IN ('auth.policy','site.features')")
        .execute(db)
        .await?;
    assert_eq!(
        policy(&f.client, &f.base_url, REGISTRATION).await?,
        defaults
    );
    assert_eq!(
        policy(admin, &f.base_url, FEATURES).await?,
        all_features(true)
    );
    sqlx::raw_sql(
        "INSERT INTO system_config(key, value) VALUES
           ('auth.policy', '{\"allow_register\":false,\"legacy_secret\":\"must-not-leak\"}'),
           ('site.features', '{\"allow_submission\":false,\"legacy_secret\":\"must-not-leak\"}')",
    )
    .execute(db)
    .await?;
    assert_eq!(
        policy(&f.client, &f.base_url, REGISTRATION).await?,
        json!({"allow_register":false,"require_student_no":false,"allow_legacy_login":false}),
    );
    assert_eq!(
        policy(admin, &f.base_url, FEATURES).await?,
        json!({"allow_avatar_upload":true,"allow_profile_update":true,"allow_submission":false,"allow_issue_feedback":true}),
    );

    for (key, path, client, bad_values) in [
        (
            "auth.policy",
            REGISTRATION,
            &f.client,
            [
                json!([true, false]),
                json!({"allow_register":"PRIVATE-MARKER"}),
            ],
        ),
        (
            "site.features",
            FEATURES,
            admin,
            [json!(false), json!({"allow_submission":null})],
        ),
    ] {
        for value in bad_values {
            sqlx::query("UPDATE system_config SET value=$1 WHERE key=$2")
                .bind(value)
                .bind(key)
                .execute(db)
                .await?;
            unavailable(client, &f.base_url, path).await?;
        }
    }

    sqlx::query("ALTER TABLE system_config RENAME TO fixture_unavailable_system_config")
        .execute(db)
        .await?;
    let checks = async {
        unavailable(&f.client, &f.base_url, REGISTRATION).await?;
        unavailable(admin, &f.base_url, FEATURES).await
    }
    .await;
    sqlx::query("ALTER TABLE fixture_unavailable_system_config RENAME TO system_config")
        .execute(db)
        .await?;
    checks?;
    // Repair both bad policy rows through the management API without changing the public metadata.
    for (key, value) in [
        ("auth.policy", defaults),
        ("site.features", all_features(true)),
    ] {
        let row = setting(admin, &f.base_url, key).await?;
        save(
            admin,
            &f.base_url,
            key,
            json!({"value": value, "expected_revision": row["revision"]}),
        )
        .await?;
    }
    println!("PASS policy projections, missing defaults, explicit false, cache headers and sanitized 503");
    Ok(())
}

async fn revisions_and_permissions(
    f: &Fixture,
    admin: &Client,
    reader: &Client,
    writer: &Client,
    db: &PgPool,
) -> TestResult {
    let base = &f.base_url;
    let mut redis = redis::Client::open(f.redis_url.as_str())?
        .get_multiplexed_async_connection()
        .await?;
    let cache_key = RedisKey::SystemConfigPublic.as_key();
    rejected(
        writer.get(format!("{base}{SETTINGS}")),
        StatusCode::FORBIDDEN,
        "PERM_FORBIDDEN",
    )
    .await?;
    let readable = setting(reader, base, "site.basic").await?;
    let before = snapshot(db).await?;
    rejected(
        put(
            reader,
            base,
            "site.basic",
            json!({"value":readable["value"],"expected_revision":readable["revision"]}),
        ),
        StatusCode::FORBIDDEN,
        "PERM_FORBIDDEN",
    )
    .await?;
    assert_eq!(snapshot(db).await?, before);
    let receipt = save(
        writer, base, "site.basic",
        json!({"value":{"site_name":"written privately by fixture"}, "expected_revision":readable["revision"]}),
    ).await?;
    assert_eq!(receipt, json!({"key":"site.basic"}));
    let changed = setting(reader, base, "site.basic").await?;
    assert_eq!(changed["revision"], "2");
    assert_eq!(changed["description"], readable["description"]);
    assert_eq!(changed["is_public"], readable["is_public"]);
    assert_eq!(
        changed["value"],
        json!({"site_name":"written privately by fixture"})
    );

    for key in CONFIG_KEYS {
        let row = setting(reader, base, key).await?;
        redis::cmd("SET")
            .arg(&cache_key)
            .arg("retained")
            .query_async::<()>(&mut redis)
            .await?;
        let before = snapshot(db).await?;
        const BAD: StatusCode = StatusCode::BAD_REQUEST;
        for value in [
            Value::Null,
            json!(1),
            json!(""),
            json!("0"),
            json!("01"),
            json!("+1"),
            json!(" 1"),
            json!("9223372036854775808"),
        ] {
            rejected(
                put(
                    writer,
                    base,
                    key,
                    json!({"value":row["value"],"expected_revision":value}),
                ),
                BAD,
                "VALIDATION_FAILED",
            )
            .await?;
        }
        rejected(
            put(writer, base, key, json!({"value":row["value"]})),
            BAD,
            "VALIDATION_FAILED",
        )
        .await?;
        if key == "site.features" {
            rejected(
                put(admin, base, key, json!({"value":row["value"],"expected_revision":row["revision"],"is_public":true})),
                BAD, "VALIDATION_FAILED",
            ).await?;
        }
        assert_eq!(snapshot(db).await?, before);
        let raw: String = redis::cmd("GET")
            .arg(&cache_key)
            .query_async(&mut redis)
            .await?;
        assert_eq!(raw, "retained");

        let updated = save(
            admin,
            base,
            key,
            json!({"value":row["value"],"expected_revision":row["revision"]}),
        )
        .await?;
        assert_eq!(updated["key"], key);
        assert_eq!(updated["value"], row["value"]);
        assert_ne!(updated["revision"], row["revision"]);
        let stale = snapshot(db).await?;
        redis::cmd("SET")
            .arg(&cache_key)
            .arg("stale request must preserve this")
            .query_async::<()>(&mut redis)
            .await?;
        rejected(
            put(
                writer,
                base,
                key,
                json!({"value":row["value"],"expected_revision":row["revision"]}),
            ),
            StatusCode::CONFLICT,
            "CONFIG_REVISION_CONFLICT",
        )
        .await?;
        assert_eq!(snapshot(db).await?, stale);
        let raw: String = redis::cmd("GET")
            .arg(&cache_key)
            .query_async(&mut redis)
            .await?;
        assert_eq!(raw, "stale request must preserve this");
    }
    rejected(
        put(admin, base, "config.unknown", json!({"value":{}})),
        StatusCode::NOT_FOUND,
        "CONFIG_NOT_FOUND",
    )
    .await?;
    sqlx::query("INSERT INTO system_config(key, value) VALUES('config.compat', '{}')")
        .execute(db)
        .await?;
    let legacy = save(
        writer,
        base,
        "config.compat",
        json!({"value":{"existing":true}}),
    )
    .await?;
    assert_eq!(legacy["value"], json!({"existing":true}));
    rejected(
        put(
            writer,
            base,
            "config.compat",
            json!({"value":{},"expected_revision":"1"}),
        ),
        StatusCode::CONFLICT,
        "CONFIG_REVISION_CONFLICT",
    )
    .await?;
    println!("PASS independent permissions, distinct receipts, four-key 400/409 and legacy key compatibility");
    Ok(())
}

async fn snapshot(db: &PgPool) -> TestResult<Value> {
    Ok(sqlx::query_scalar(
        "SELECT jsonb_build_object(
            'rows', (SELECT jsonb_agg(to_jsonb(c) ORDER BY key) FROM system_config c),
            'epoch', (SELECT version FROM cache_epoch WHERE scope='config_public' AND entity_id=0),
            'audits', (SELECT count(*) FROM operation_log WHERE op_type='system_config.update')
         )",
    )
    .fetch_one(db)
    .await?)
}

async fn revoked_while_waiting(
    f: &Fixture,
    reader: &Client,
    writer: &Client,
    db: &PgPool,
) -> TestResult {
    let row = setting(reader, &f.base_url, "site.basic").await?;
    let before = snapshot(db).await?;
    let mut lock = db.begin().await?;
    sqlx::query("SELECT key FROM system_config WHERE key='site.basic' FOR UPDATE")
        .execute(&mut *lock)
        .await?;
    let request = put(
        writer,
        &f.base_url,
        "site.basic",
        json!({
                "value": {"site_name": "revoked writer"},
                "expected_revision": row["revision"],
        }),
    );
    let request = tokio::spawn(async move {
        rejected(request, StatusCode::FORBIDDEN, "PERM_FORBIDDEN")
            .await
            .map_err(|error| error.to_string())
    });
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let blocked: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM pg_stat_activity
                 WHERE datname = current_database() AND wait_event_type = 'Lock'
                   AND query LIKE '%FROM system_config WHERE key = $1 FOR UPDATE%')",
            )
            .fetch_one(db)
            .await?;
            if blocked {
                return Ok::<(), sqlx::Error>(());
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await??;
    sqlx::query("DELETE FROM role_permission WHERE role_id = (SELECT id FROM role WHERE code='config_writer')")
        .execute(db)
        .await?;
    lock.rollback().await?;
    request.await??;
    assert_eq!(snapshot(db).await?, before);
    println!("PASS transaction rechecks a permission revoked while the request waits for the row");
    Ok(())
}

async fn policy(client: &Client, base: &str, path: &str) -> TestResult<Value> {
    let response = client.get(format!("{base}{path}")).send().await?;
    assert_eq!(response.status(), StatusCode::OK, "{path}");
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    let body: Value = response.json().await?;
    assert_eq!(body["code"], "OK");
    assert!(body["trace_id"].is_string());
    Ok(body["data"].clone())
}

async fn unavailable(client: &Client, base: &str, path: &str) -> TestResult {
    let response = client.get(format!("{base}{path}")).send().await?;
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    let body: Value = response.json().await?;
    assert_eq!(body["code"], "SERVICE_UNAVAILABLE");
    assert_eq!(body["message"], "系统策略暂不可用");
    assert_eq!(body["data"], Value::Null);
    assert!(body["trace_id"].is_string());
    Ok(())
}

async fn rejected(request: reqwest::RequestBuilder, status: StatusCode, code: &str) -> TestResult {
    let response = request.send().await?;
    assert_eq!(response.status(), status);
    let body: Value = response.json().await?;
    assert_eq!(body["code"], code);
    assert_eq!(body["data"], Value::Null);
    assert!(body["trace_id"].is_string());
    Ok(())
}

pub(super) async fn setting(client: &Client, base: &str, key: &str) -> TestResult<Value> {
    let response = envelope(client.get(format!("{base}{SETTINGS}")), StatusCode::OK).await?;
    let row = response["data"]
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["key"] == key))
        .ok_or("managed setting not found")?;
    Ok(row.clone())
}

fn put(client: &Client, base: &str, key: &str, body: Value) -> reqwest::RequestBuilder {
    client.put(format!("{base}{SETTINGS}/{key}")).json(&body)
}

async fn save(client: &Client, base: &str, key: &str, body: Value) -> TestResult<Value> {
    Ok(envelope(put(client, base, key, body), StatusCode::OK).await?["data"].clone())
}

fn all_features(allowed: bool) -> Value {
    json!({
        "allow_avatar_upload": allowed,
        "allow_profile_update": allowed,
        "allow_submission": allowed,
        "allow_issue_feedback": allowed,
    })
}
