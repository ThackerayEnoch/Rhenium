use super::*;
use redis::aio::MultiplexedConnection;

struct Peer {
    child: Child,
    url: String,
}

impl Drop for Peer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

async fn peer(f: &Fixture, redis_url: &str) -> TestResult<Peer> {
    let bind = TcpListener::bind("127.0.0.1:0")?.local_addr()?;
    let peer = Peer {
        child: f
            .api_command(bind, true, None)
            .env("REDIS_URL", redis_url)
            .spawn()?,
        url: format!("http://{bind}"),
    };
    tokio::time::timeout(STARTUP_TIMEOUT, async {
        while !is_healthy(&f.client, &peer.url).await {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await?;
    Ok(peer)
}

pub(super) async fn run(f: &Fixture, admin: &Client, reader: &Client, db: &PgPool) -> TestResult {
    let mut redis = redis::Client::open(f.redis_url.as_str())?
        .get_multiplexed_async_connection()
        .await?;
    let suffix = Uuid::new_v4().simple().to_string();
    let username = format!("e2e_config_{suffix}");
    let password = format!("fixture-{suffix}");
    redis::cmd("ACL")
        .arg("SETUSER")
        .arg(&username)
        .arg("on")
        .arg(format!(">{password}"))
        .arg("~*")
        .arg("&*")
        .arg("+@all")
        .query_async::<()>(&mut redis)
        .await?;
    let outcome = async {
        let mut redis_url = reqwest::Url::parse(&f.redis_url)?;
        redis_url
            .set_username(&username)
            .map_err(|_| "test Redis username rejected")?;
        redis_url
            .set_password(Some(&password))
            .map_err(|_| "test Redis password rejected")?;
        let other = peer(f, redis_url.as_str()).await?;
        cross_instance(f, &other.url, admin, reader).await?;
        concurrency(f, &other.url, admin, reader, db).await?;
        rollback(f, admin, db, &mut redis).await?;
        failed_invalidation(
            f,
            admin,
            &other.url,
            db,
            &mut redis,
            &username,
            redis_url.as_str(),
        )
        .await
    }
    .await;
    let cleanup = redis::cmd("ACL")
        .arg("DELUSER")
        .arg(&username)
        .query_async::<i64>(&mut redis)
        .await;
    outcome?;
    assert_eq!(cleanup?, 1);
    Ok(())
}

async fn cross_instance(f: &Fixture, other: &str, admin: &Client, reader: &Client) -> TestResult {
    assert_eq!(policy(reader, other, FEATURES).await?, all_features(true));
    let registration = setting(admin, &f.base_url, "auth.policy").await?;
    save(
        admin,
        &f.base_url,
        "auth.policy",
        json!({
            "expected_revision":registration["revision"],
            "value":{"allow_register":false,"require_student_no":true},
        }),
    )
    .await?;
    assert_eq!(
        policy(&f.client, other, REGISTRATION).await?,
        json!({"allow_register":false,"require_student_no":true})
    );
    let feature = setting(admin, &f.base_url, "site.features").await?;
    let closed = save(
        admin,
        &f.base_url,
        "site.features",
        json!({
            "expected_revision":feature["revision"],"value":all_features(false),
        }),
    )
    .await?;
    assert_eq!(policy(reader, other, FEATURES).await?, all_features(false));
    save(
        admin,
        other,
        "site.features",
        json!({
            "expected_revision":closed["revision"],"value":all_features(true),
        }),
    )
    .await?;
    assert_eq!(
        policy(reader, &f.base_url, FEATURES).await?,
        all_features(true)
    );
    let warm = envelope(
        reader.get(format!("{other}/api/system/config")),
        StatusCode::OK,
    )
    .await?;
    let site = setting(admin, &f.base_url, "site.basic").await?;
    save(
        admin,
        &f.base_url,
        "site.basic",
        json!({
            "expected_revision":site["revision"],"value":{"site_name":"B4-Cross-Instance"},
        }),
    )
    .await?;
    let updated = envelope(
        reader.get(format!("{other}/api/system/config")),
        StatusCode::OK,
    )
    .await?;
    assert_ne!(warm["data"]["site.basic"], updated["data"]["site.basic"]);
    assert_eq!(
        updated["data"]["site.basic"]["site_name"],
        "B4-Cross-Instance"
    );
    assert!(updated["data"].get("site.features").is_none());
    println!("PASS cold and warm policy reads and immediate cross-instance close/reopen and public cache refresh");
    Ok(())
}

async fn concurrency(
    f: &Fixture,
    other: &str,
    admin: &Client,
    reader: &Client,
    db: &PgPool,
) -> TestResult {
    let row = setting(admin, &f.base_url, "site.basic").await?;
    let prior = snapshot(db).await?;
    let body =
        |name: &str| json!({"expected_revision": row["revision"], "value":{"site_name":name}});
    let (left, right) = tokio::try_join!(
        put(admin, &f.base_url, "site.basic", body("racer-a")).send(),
        put(admin, other, "site.basic", body("racer-b")).send(),
    )?;
    let (winner, loser) = if left.status() == StatusCode::OK {
        (left, right)
    } else {
        (right, left)
    };
    assert_eq!(winner.status(), StatusCode::OK);
    assert_eq!(loser.status(), StatusCode::CONFLICT);
    let rejected: Value = loser.json().await?;
    assert_eq!(rejected["code"], "CONFIG_REVISION_CONFLICT");
    assert!(rejected["data"].is_null());
    let final_row = setting(reader, &f.base_url, "site.basic").await?;
    let success: Value = winner.json().await?;
    assert_eq!(success["data"], final_row);
    let after = snapshot(db).await?;
    for key in ["epoch", "audits"] {
        assert_eq!(
            after[key].as_i64(),
            prior[key].as_i64().map(|number| number + 1)
        );
    }
    let audit: Value = sqlx::query_scalar(
        "SELECT to_jsonb(l) FROM operation_log l WHERE op_type='system_config.update' ORDER BY id DESC LIMIT 1",
    ).fetch_one(db).await?;
    assert_eq!(audit["user_id"], final_row["updated_by"]);
    assert_eq!(
        audit["detail"],
        json!({
            "key":"site.basic",
            "previous_revision":row["revision"],
            "revision":final_row["revision"],
            "value_fields":["site_name"],
            "metadata_fields":[],
            "switch_changes":{},
        })
    );
    let auth = setting(admin, &f.base_url, "auth.policy").await?;
    let banner = setting(admin, other, "home.banners").await?;
    let (auth, banner) = tokio::try_join!(
        save(
            admin,
            &f.base_url,
            "auth.policy",
            json!({"value":{"allow_register":true,"require_student_no":true},"expected_revision":auth["revision"]})
        ),
        save(
            admin,
            other,
            "home.banners",
            json!({"value":{"items":[{"image_url":"/api/uploads/site/fixture.png"}]},"expected_revision":banner["revision"]})
        ),
    )?;
    assert_eq!(auth["value"]["allow_register"], true);
    assert_eq!(
        banner["value"]["items"][0]["image_url"],
        "/api/uploads/site/fixture.png"
    );
    let switch_audit: Value = sqlx::query_scalar(
        "SELECT detail FROM operation_log WHERE op_type='system_config.update' AND detail->>'key'='auth.policy' ORDER BY id DESC LIMIT 1",
    ).fetch_one(db).await?;
    assert_eq!(
        switch_audit["switch_changes"],
        json!({"allow_register":{"from":false,"to":true}})
    );
    assert_eq!(setting(reader, &f.base_url, "site.basic").await?, final_row);
    println!("PASS concurrent same-key CAS, separate-key writes and minimal atomic audit");
    Ok(())
}

async fn rollback(
    f: &Fixture,
    admin: &Client,
    db: &PgPool,
    redis: &mut MultiplexedConnection,
) -> TestResult {
    let key = RedisKey::SystemConfigPublic.as_key();
    let row = setting(admin, &f.base_url, "site.basic").await?;
    redis::cmd("SET")
        .arg(&key)
        .arg("rollback marker")
        .query_async::<()>(redis)
        .await?;
    let before = snapshot(db).await?;
    for (inject, restore) in [
        (
            "ALTER TABLE operation_log ADD CONSTRAINT reject_fixture_settings CHECK (op_type <> 'system_config.update') NOT VALID",
            "ALTER TABLE operation_log DROP CONSTRAINT reject_fixture_settings",
        ),
        (
            "ALTER TABLE cache_epoch ADD CONSTRAINT reject_fixture_settings_epoch CHECK (scope <> 'config_public') NOT VALID",
            "ALTER TABLE cache_epoch DROP CONSTRAINT reject_fixture_settings_epoch",
        ),
    ] {
        sqlx::raw_sql(inject).execute(db).await?;
        let outcome = rejected(
            put(admin, &f.base_url, "site.basic", json!({"value":{"site_name":"would roll back"},"expected_revision":row["revision"]})),
            StatusCode::INTERNAL_SERVER_ERROR, "INTERNAL_ERROR",
        ).await;
        sqlx::raw_sql(restore).execute(db).await?;
        outcome?;
        assert_eq!(snapshot(db).await?, before);
        let marker: String = redis::cmd("GET").arg(&key).query_async(redis).await?;
        assert_eq!(marker, "rollback marker");
    }
    println!("PASS failed audit or epoch write rolls back configuration/version and avoids cache invalidation");
    Ok(())
}

async fn failed_invalidation(
    f: &Fixture,
    admin: &Client,
    other: &str,
    db: &PgPool,
    redis: &mut MultiplexedConnection,
    username: &str,
    redis_url: &str,
) -> TestResult {
    let key = RedisKey::SystemConfigPublic.as_key();
    redis::cmd("SET")
        .arg(&key)
        .arg("legacy marker")
        .query_async::<()>(redis)
        .await?;
    redis::cmd("ACL")
        .arg("SETUSER")
        .arg(username)
        .arg("-del")
        .query_async::<()>(redis)
        .await?;
    let mut restricted = redis::Client::open(redis_url)?
        .get_multiplexed_async_connection()
        .await?;
    assert!(redis::cmd("DEL")
        .arg(&key)
        .query_async::<i64>(&mut restricted)
        .await
        .is_err());

    let before = snapshot(db).await?;
    let row = setting(admin, other, "site.basic").await?;
    let updated = save(
        admin, other, "site.basic",
        json!({"value":{"site_name":"accepted despite Redis DEL failure"},"expected_revision":row["revision"]}),
    ).await?;
    assert_eq!(setting(admin, &f.base_url, "site.basic").await?, updated);
    assert_eq!(
        get(admin, f, "/api/system/config").await?["data"]["site.basic"],
        updated["value"]
    );
    let after = snapshot(db).await?;
    for field in ["epoch", "audits"] {
        assert_eq!(
            after[field].as_i64(),
            before[field].as_i64().map(|number| number + 1)
        );
    }
    let marker: String = redis::cmd("GET").arg(&key).query_async(redis).await?;
    assert_eq!(marker, "legacy marker");
    println!(
        "PASS confirmed Redis invalidation failure does not reverse a committed version and epoch"
    );
    Ok(())
}
