use super::*;

struct Secondary(Child);

impl Drop for Secondary {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

async fn account(f: &Fixture, admin: &Client, username: &str) -> TestResult<i64> {
    let url = format!("{}/api/admin/users", f.base_url);
    let result: Value = admin.post(url).json(&json!({
        "username": username, "password": admin_batch::fixture_initial(), "need_change_password": false,
    })).send().await?.error_for_status()?.json().await?;
    required_id(&result)
}

async fn login_at(
    f: &Fixture,
    base: &str,
    username: &str,
    address: &str,
) -> TestResult<reqwest::Response> {
    Ok(f.client
        .post(format!("{base}/api/auth/login"))
        .header("X-Real-IP", address)
        .json(&json!({"username":username,"password":admin_batch::fixture_initial()}))
        .send()
        .await?)
}

pub(super) async fn run(f: &Fixture, admin: &Client) -> TestResult {
    let list = format!("{}/api/admin/ip-strategies", f.base_url);
    assert_eq!(
        f.client.get(&list).send().await?.status(),
        StatusCode::UNAUTHORIZED
    );
    let db = PgPool::connect(&f.database_url).await?;
    let viewer = account(f, admin, "fixture_ip_viewer").await?;
    let writer = account(f, admin, "fixture_ip_writer").await?;
    let target = account(f, admin, "fixture_ip_target").await?;
    let target_name = "fixture_ip_target";
    for (id, code, permission) in [
        (viewer, "fixture_viewer", "whitelist:view"),
        (writer, "fixture_writer", "whitelist:manage"),
    ] {
        let role: i64 = sqlx::query_scalar(
            "INSERT INTO role(name,code,is_enabled) VALUES($1,$1,TRUE) RETURNING id",
        )
        .bind(code)
        .fetch_one(&db)
        .await?;
        let assigned = sqlx::query("INSERT INTO role_permission(role_id,permission_id) SELECT $1,id FROM permission WHERE code=$2")
            .bind(role).bind(permission).execute(&db).await?;
        assert_eq!(assigned.rows_affected(), 1);
        sqlx::query("INSERT INTO user_role(user_id,role_id) VALUES($1,$2)")
            .bind(id)
            .bind(role)
            .execute(&db)
            .await?;
    }
    let viewer =
        authenticated_client(login_at(f, &f.base_url, "fixture_ip_viewer", "192.0.2.40").await?)
            .await?;
    let writer =
        authenticated_client(login_at(f, &f.base_url, "fixture_ip_writer", "192.0.2.41").await?)
            .await?;
    assert_eq!(
        writer.get(&list).send().await?.status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(viewer.get(&list).send().await?.status(), StatusCode::OK);
    assert_eq!(
        viewer.get(format!("{list}?bad=1")).send().await?.status(),
        StatusCode::BAD_REQUEST
    );

    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = listener.local_addr()?;
    drop(listener);
    let secondary = format!("http://{address}");
    let _process = Secondary(f.launch_api(address, true)?);
    tokio::time::timeout(STARTUP_TIMEOUT, async {
        while !is_healthy(&f.client, &secondary).await {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await?;
    let existing =
        authenticated_client(login_at(f, &f.base_url, target_name, "192.0.2.21").await?).await?;
    let path = format!("/api/admin/users/{target}/ip-strategy");
    let primary_write = format!("{}{path}", f.base_url);
    let other_write = format!("{secondary}{path}");
    let policy = |note: &str| {
        json!({
          "create_only":true,"ipv4_mode":"WHITELIST","ipv6_mode":"DENY_ALL","ip_scope":"PUBLIC_ONLY",
          "is_enabled":true,"remark":note,"whitelist":["192.0.2.20"],
        })
    };
    assert_eq!(
        viewer
            .put(&primary_write)
            .json(&policy("read-only"))
            .send()
            .await?
            .status(),
        StatusCode::FORBIDDEN
    );
    let (first, second) = tokio::try_join!(
        writer.put(&primary_write).json(&policy("primary")).send(),
        writer.put(&other_write).json(&policy("secondary")).send(),
    )?;
    let (success, conflict) = if first.status().is_success() {
        (first, second)
    } else {
        (second, first)
    };
    assert_eq!(success.status(), StatusCode::OK);
    assert_eq!(conflict.status(), StatusCode::CONFLICT);
    let conflict: Value = conflict.json().await?;
    assert_eq!(conflict["code"], "IP_STRATEGY_VERSION_CONFLICT");
    assert_eq!(
        writer.get(&primary_write).send().await?.status(),
        StatusCode::FORBIDDEN
    );
    let saved: Value = viewer
        .get(&primary_write)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    assert_eq!(saved["data"]["whitelist"], json!(["192.0.2.20/32"]));
    let active = existing
        .get(format!("{}/api/users/me", f.base_url))
        .send()
        .await?;
    assert_eq!(active.status(), StatusCode::OK);
    let denied = login_at(f, &secondary, target_name, "192.0.2.21").await?;
    assert_eq!(denied.status(), StatusCode::FORBIDDEN);
    let denial: Value = denied.json().await?;
    assert_eq!(denial["code"], "AUTH_IP_BLOCKED");
    assert_eq!(
        login_at(f, &secondary, target_name, "2001:db8::20")
            .await?
            .status(),
        StatusCode::FORBIDDEN
    );

    let mut change = db.begin().await?;
    sqlx::query("UPDATE user_ip_whitelist SET ip_cidr='192.0.2.21/32' WHERE user_id=$1")
        .bind(target)
        .execute(&mut *change)
        .await?;
    assert_eq!(
        login_at(f, &secondary, target_name, "192.0.2.21")
            .await?
            .status(),
        StatusCode::FORBIDDEN
    );
    change.commit().await?;
    assert_eq!(
        login_at(f, &secondary, target_name, "192.0.2.21")
            .await?
            .status(),
        StatusCode::OK
    );
    sqlx::query("UPDATE user_ip_strategy SET expire_at=statement_timestamp() WHERE user_id=$1")
        .bind(target)
        .execute(&db)
        .await?;
    assert_eq!(
        login_at(f, &f.base_url, target_name, "192.0.2.22")
            .await?
            .status(),
        StatusCode::OK
    );
    let expired: Value = viewer
        .get(format!("{list}?status=expired"))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    assert_eq!(expired["data"]["items"][0]["user_id"], target);
    Ok(())
}
