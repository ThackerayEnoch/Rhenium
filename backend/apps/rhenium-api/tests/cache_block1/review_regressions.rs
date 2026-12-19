use super::*;
use rhenium_core::UserId;
use rhenium_infra::{
    cache::RedisKey,
    db::{bump_cache_epoch, enqueue_session_revocations, load_cache_epochs},
};
use support::{legacy_api_binary, run_review};

pub(super) const PASSWORD: &str = "Block1-initial-42!";
const NEW_PASSWORD: &str = "Block1-changed-42!";

pub(super) async fn admin(fixture: &Fixture) -> TestResult<Client> {
    authenticated_client(
        login(
            &fixture.client,
            &fixture.base_url,
            ADMIN_USERNAME,
            ADMIN_PASSWORD,
        )
        .await?,
    )
    .await
}

pub(super) async fn create_user(
    fixture: &Fixture,
    admin: &Client,
    username: &str,
) -> TestResult<UserId> {
    let body = envelope(
        admin
            .post(format!("{}/api/admin/users", fixture.base_url))
            .json(&json!({
                "username": username,
                "password": PASSWORD,
                "nickname": username,
                "need_change_password": true
            })),
        StatusCode::CREATED,
    )
    .await?;
    Ok(UserId::try_from(required_id(&body)?)?)
}

pub(super) async fn database(fixture: &Fixture) -> TestResult<PgPool> {
    Ok(PgPoolOptions::new()
        .max_connections(3)
        .acquire_timeout(REQUEST_TIMEOUT)
        .connect(&fixture.database_url)
        .await?)
}

pub(super) async fn assert_error(
    response: reqwest::Response,
    status: StatusCode,
    code: &str,
) -> TestResult {
    assert_eq!(response.status(), status);
    let body: Value = response.json().await?;
    assert_eq!(body["code"], code);
    Ok(())
}

#[test]
#[ignore = "requires disposable PostgreSQL and RabbitMQ and the redis-server executable"]
fn first_password_keeps_session_and_does_not_enqueue_revocation() -> TestResult {
    run_review(|fixture| {
        Box::pin(async move {
            fixture.start_api(false)?;
            fixture.wait_until_healthy().await?;
            let username = "first_password_user";
            let id = create_user(fixture, &admin(fixture).await?, username).await?;
            let db = database(fixture).await?;
            let user = authenticated_client(
                login(&fixture.client, &fixture.base_url, username, PASSWORD).await?,
            )
            .await?;
            let me = format!("{}/api/users/me", fixture.base_url);
            let before = get(&user, fixture, "/api/users/me").await?;
            assert_eq!(before["data"]["password_initialized"], false);
            let mut barrier = db.begin().await?;
            sqlx::query("SELECT id FROM user_account WHERE id=$1 FOR UPDATE")
                .bind(id)
                .execute(&mut *barrier)
                .await?;
            let request = user
                .put(format!("{me}/password/first"))
                .json(&json!({"new_password": NEW_PASSWORD}));
            let first = tokio::spawn(
                request
                    .try_clone()
                    .ok_or("password fixture request cannot be cloned")?
                    .send(),
            );
            let second = tokio::spawn(request.send());
            wait_for_pg_waiters(
                &db,
                "%password_initialized FROM user_account%FOR UPDATE%",
                2,
            )
            .await?;
            barrier.commit().await?;
            let mut statuses = [first.await??.status(), second.await??.status()];
            statuses.sort_unstable();
            assert_eq!(statuses, [StatusCode::OK, StatusCode::BAD_REQUEST]);
            let after = get(&user, fixture, "/api/users/me").await?;
            assert_eq!(after["data"]["password_initialized"], true);
            assert_eq!(
                load_cache_epochs(&db, &[("user_session", id.get())]).await?,
                [0]
            );
            let pending: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM session_revocation_outbox WHERE user_id=$1",
            )
            .bind(id)
            .fetch_one(&db)
            .await?;
            assert_eq!(pending, 0);
            assert_eq!(
                login(&fixture.client, &fixture.base_url, username, NEW_PASSWORD)
                    .await?
                    .status(),
                StatusCode::OK
            );
            Ok(())
        })
    })
}

#[test]
#[ignore = "requires E2E_LEGACY_API_BIN, disposable PostgreSQL and RabbitMQ, and redis-server"]
fn bypass_uses_authoritative_notice_visibility_and_session_epoch() -> TestResult {
    let legacy = legacy_api_binary()?;
    run_review(|fixture| Box::pin(check_notice_bypass(fixture, legacy)))
}

async fn check_notice_bypass(fixture: &mut Fixture, legacy: PathBuf) -> TestResult {
    fixture.start_api(false)?;
    fixture.wait_until_healthy().await?;
    let admin = admin(fixture).await?;
    let id = create_user(fixture, &admin, "notice_reader").await?;
    let list = "/api/notices?page=1&page_size=20";
    get(&admin, fixture, list).await?;
    let notice = envelope(
        admin
            .post(format!("{}/api/admin/notices", fixture.base_url))
            .json(&json!({
                "title": "Bypass notice",
                "content": "Previously visible",
                "is_visible": true,
                "is_pinned": false
            })),
        StatusCode::CREATED,
    )
    .await?;
    let notice_id = required_id(&notice)?;
    let path = format!("/api/notices/{notice_id}");
    let legacy = fixture.start_review_node(&legacy, false).await?;
    let public_notice = envelope(admin.get(format!("{legacy}{path}")), StatusCode::OK).await?;
    let user = authenticated_client(
        login(
            &fixture.client,
            &fixture.base_url,
            "notice_reader",
            PASSWORD,
        )
        .await?,
    )
    .await?;

    let client = redis::Client::open(fixture.redis_url.as_str())?;
    let mut redis = client.get_multiplexed_async_connection().await?;
    let legacy_key = format!("rhenium:notice:info:{notice_id}");
    let legacy_value: String = redis::cmd("GET")
        .arg(&legacy_key)
        .query_async(&mut redis)
        .await?;
    assert_eq!(
        serde_json::from_str::<Value>(&legacy_value)?,
        public_notice["data"]
    );
    envelope(
        admin
            .put(format!(
                "{}/api/admin/notices/{notice_id}",
                fixture.base_url
            ))
            .json(&json!({"title": "Bypass notice", "content": "Previously visible", "is_visible": false})),
        StatusCode::OK,
    )
    .await?;
    // Restore the actual previous legacy payload to model missed cache cleanup.
    redis::cmd("SET")
        .arg(&legacy_key)
        .arg(&legacy_value)
        .query_async::<()>(&mut redis)
        .await?;

    let db = database(fixture).await?;
    let mut tx = db.begin().await?;
    let epoch = bump_cache_epoch(&mut tx, "user_session", id.get()).await?;
    enqueue_session_revocations(&mut tx, &[(id.get(), epoch)]).await?;
    sqlx::query("UPDATE session_revocation_outbox SET next_retry_at=NOW()+INTERVAL '5 minutes' WHERE user_id=$1")
        .bind(id).execute(&mut *tx).await?;
    tx.commit().await?;
    fixture.stop_api_with_sigterm().await?;
    fixture.start_api_with_cache_bypass()?;
    fixture.wait_until_healthy().await?;
    let cached: String = redis::cmd("GET")
        .arg(&legacy_key)
        .query_async(&mut redis)
        .await?;
    assert_eq!(cached, legacy_value);
    let first_key = RedisKey::CacheV2Data("notices_global_e1").as_key();
    assert!(
        redis::cmd("EXISTS")
            .arg(&first_key)
            .query_async::<bool>(&mut redis)
            .await?
    );
    let token: Option<String> = redis::cmd("GET")
        .arg(RedisKey::LoginUser(id).as_key())
        .query_async(&mut redis)
        .await?;
    assert!(token.is_some(), "Redis cleanup must still be pending");
    let floor = RedisKey::UserMinEpoch(id).as_key();
    redis::pipe()
        .cmd("DEL")
        .arg(&floor)
        .ignore()
        .cmd("LPUSH")
        .arg(&floor)
        .arg("unavailable")
        .ignore()
        .query_async::<()>(&mut redis)
        .await?;
    assert_error(
        admin
            .get(format!("{}{path}", fixture.base_url))
            .send()
            .await?,
        StatusCode::NOT_FOUND,
        "NOTICE_NOT_FOUND",
    )
    .await?;
    assert_error(
        user.get(format!("{}/api/users/me", fixture.base_url))
            .send()
            .await?,
        StatusCode::UNAUTHORIZED,
        "AUTH_TOKEN_EXPIRED",
    )
    .await?;

    fixture.stop_api_with_sigterm().await?;
    fixture.flush_redis().await?;
    fixture.start_api(false)?;
    fixture.wait_until_healthy().await?;
    let reauthenticated = authenticated_client(
        login(
            &fixture.client,
            &fixture.base_url,
            "notice_reader",
            PASSWORD,
        )
        .await?,
    )
    .await?;
    let epoch = load_cache_epochs(&db, &[("notices_global", 0)]).await?[0];
    assert!(epoch >= 2);
    get(&reauthenticated, fixture, list).await?;
    let current_tag = format!("notices_global_e{epoch}");
    let (obsolete, current): (bool, bool) = redis::pipe()
        .cmd("EXISTS")
        .arg(&first_key)
        .cmd("EXISTS")
        .arg(RedisKey::CacheV2Data(&current_tag).as_key())
        .query_async(&mut redis)
        .await?;
    assert!(!obsolete && current);
    Ok(())
}

#[test]
#[ignore = "requires disposable PostgreSQL and RabbitMQ and the redis-server executable"]
fn login_post_issue_epoch_check_rejects_pending_stale_issuance() -> TestResult {
    run_review(|fixture| Box::pin(check_post_issue(fixture)))
}

async fn check_post_issue(fixture: &mut Fixture) -> TestResult {
    fixture.start_api(false)?;
    fixture.wait_until_healthy().await?;
    let username = "post_issue_user";
    let id = create_user(fixture, &admin(fixture).await?, username).await?;
    let db = database(fixture).await?;
    let mut barrier = db.begin().await?;
    sqlx::query("LOCK TABLE user_role IN ACCESS EXCLUSIVE MODE")
        .execute(&mut *barrier)
        .await?;
    let base = fixture.base_url.clone();
    let client = fixture.client.clone();
    let login_task = tokio::spawn(async move { login(&client, &base, username, PASSWORD).await });
    wait_for_pg_waiters(&db, "%array_agg(r.code%user_role%", 1).await?;
    let client = redis::Client::open(fixture.redis_url.as_str())?;
    let mut redis = client.get_multiplexed_async_connection().await?;
    redis::cmd("CLIENT")
        .arg("PAUSE")
        .arg(5_000)
        .arg("WRITE")
        .query_async::<()>(&mut redis)
        .await?;
    barrier.commit().await?;

    // The login transaction already owns this account row lock. Acquire it after
    // the login reads epoch 0 and commits, while the Redis issue is still paused.
    let mut tx = db.begin().await?;
    sqlx::query("SELECT id FROM user_account WHERE id=$1 FOR UPDATE")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    assert!(!login_task.is_finished());
    let epoch = bump_cache_epoch(&mut tx, "user_session", id.get()).await?;
    assert_eq!(epoch, 1);
    enqueue_session_revocations(&mut tx, &[(id.get(), epoch)]).await?;
    sqlx::query("UPDATE session_revocation_outbox SET next_retry_at=NOW()+INTERVAL '5 minutes' WHERE user_id=$1")
        .bind(id).execute(&mut *tx).await?;
    tx.commit().await?;
    let key = RedisKey::LoginUser(id).as_key();
    let pending: Option<String> = redis::cmd("GET").arg(&key).query_async(&mut redis).await?;
    assert!(pending.is_none());
    let floor: Option<i64> = redis::cmd("GET")
        .arg(RedisKey::UserMinEpoch(id).as_key())
        .query_async(&mut redis)
        .await?;
    assert!(
        floor.is_none(),
        "Redis issuance must reach the post-issue PostgreSQL check"
    );
    redis::cmd("CLIENT")
        .arg("UNPAUSE")
        .query_async::<()>(&mut redis)
        .await?;

    let response = login_task.await??;
    assert!(!response.headers().contains_key(header::SET_COOKIE));
    assert_error(response, StatusCode::UNAUTHORIZED, "AUTH_TOKEN_EXPIRED").await?;
    let (pending, floor): (Option<String>, i64) = redis::pipe()
        .cmd("GET")
        .arg(&key)
        .cmd("GET")
        .arg(RedisKey::UserMinEpoch(id).as_key())
        .query_async(&mut redis)
        .await?;
    assert!(pending.is_none());
    assert_eq!(floor, 1);
    Ok(())
}

pub(super) async fn wait_for_pg_waiters(db: &PgPool, pattern: &str, expected: i64) -> TestResult {
    tokio::time::timeout(Duration::from_secs(4), async {
        loop {
            let waiting: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity WHERE datname=current_database()
                 AND pid<>pg_backend_pid() AND wait_event_type='Lock' AND query LIKE $1",
            )
            .bind(pattern)
            .fetch_one(db)
            .await?;
            if waiting >= expected {
                break Ok::<_, sqlx::Error>(());
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await??;
    Ok(())
}

#[test]
#[ignore = "requires disposable PostgreSQL and RabbitMQ and the redis-server executable"]
fn assigning_roles_waits_for_requested_role_before_locking_account() -> TestResult {
    run_review(|fixture| {
        Box::pin(async move {
            fixture.start_api(false)?;
            fixture.wait_until_healthy().await?;
            let admin = admin(fixture).await?;
            let user = create_user(fixture, &admin, "role_order_user").await?;
            let pool = database(fixture).await?;
            let mut role_writer = pool.begin().await?;
            let role: i64 = sqlx::query_scalar("SELECT id FROM role WHERE code='user' FOR UPDATE")
                .fetch_one(&mut *role_writer)
                .await?;
            let request = admin
                .put(format!("{}/api/admin/users/{user}/roles", fixture.base_url))
                .json(&json!({"role_ids": [role]}));
            let update = tokio::spawn(request.send());
            wait_for_pg_waiters(&pool, "%FROM role WHERE code=%ORDER BY id FOR UPDATE%", 1).await?;

            let mut account_writer = pool.begin().await?;
            let locked: i64 =
                sqlx::query_scalar("SELECT id FROM user_account WHERE id=$1 FOR UPDATE NOWAIT")
                    .bind(user)
                    .fetch_one(&mut *account_writer)
                    .await?;
            assert_eq!(locked, user.get());
            account_writer.rollback().await?;
            role_writer.rollback().await?;
            assert_eq!(update.await??.status(), StatusCode::OK);
            Ok(())
        })
    })
}

#[test]
#[ignore = "requires disposable PostgreSQL and RabbitMQ, redis-server and psql"]
fn sigterm_is_prompt_and_drains_pending_system_error_logs() -> TestResult {
    use rhenium_infra::mq::{topology, MqConfig};
    run_review(|f| {
        Box::pin(async move {
            f.start_api(false)?;
            f.wait_until_healthy().await?;
            let start = tokio::time::Instant::now();
            f.stop_api_with_sigterm().await?;
            assert!(start.elapsed() < Duration::from_secs(3));
            f.start_api(true)?;
            f.wait_until_healthy().await?;
            let db = database(f).await?;
            let mut barrier = db.begin().await?;
            sqlx::query("LOCK TABLE system_error_log IN ACCESS EXCLUSIVE MODE")
                .execute(&mut *barrier)
                .await?;
            let mq = MqClient::connect(&MqConfig {
                amqp_url: f.rabbit_base_url.clone(),
                consumer_prefetch: 8,
            })
            .await?;
            f.mq = Some(mq.clone());
            mq.publish_json(
                topology::JUDGE_RESULT_QUEUE,
                &json!({"fixture": "malformed result for log drain"}),
            )
            .await?;
            wait_for_pg_waiters(&db, "%INSERT INTO system_error_log%", 1).await?;
            let start = tokio::time::Instant::now();
            tokio::try_join!(f.stop_api_with_sigterm(), async {
                tokio::time::sleep(Duration::from_millis(100)).await;
                barrier.commit().await?;
                Ok::<_, Box<dyn std::error::Error>>(())
            })?;
            assert!(start.elapsed() < Duration::from_secs(3));
            let persisted: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM system_error_log WHERE message='Malformed judge result'",
            )
            .fetch_one(&db)
            .await?;
            assert_eq!(persisted, 1);
            Ok(())
        })
    })
}
