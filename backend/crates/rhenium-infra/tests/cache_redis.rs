use redis::AsyncCommands;
use rhenium_core::{AppError, ErrorCode};
use rhenium_infra::{
    cache::{CacheClient, CacheEntry, CacheEnvelope, CacheLoadSpec, RedisKey},
    config::CacheConfig,
};
use std::time::Duration;

#[tokio::test]
#[ignore = "requires a dedicated Redis database via RHENIUM_CACHE_LOCK_TEST_REDIS_URL"]
async fn slow_loader_serves_one_request_and_bounds_both_follower_paths() {
    fn spec(tag: &str) -> CacheLoadSpec<'_> {
        CacheLoadSpec::new(
            tag,
            "e1",
            15_000,
            (ErrorCode::UserNotFound, "missing"),
            CacheConfig {
                lock_wait_budget_ms: 120,
                ..CacheConfig::default()
            },
        )
    }
    let redis =
        redis::Client::open(std::env::var("RHENIUM_CACHE_LOCK_TEST_REDIS_URL").unwrap()).unwrap();
    let node = CacheClient::new(
        redis::aio::ConnectionManager::new(redis.clone())
            .await
            .unwrap(),
    );
    let other = CacheClient::new(redis::aio::ConnectionManager::new(redis).await.unwrap());
    let tag = format!("slow_loader_{}", uuid::Uuid::new_v4());
    let (loaded, started) = tokio::sync::oneshot::channel();
    let (resume, pending) = tokio::sync::oneshot::channel();
    let leader_client = node.clone();
    let leader_tag = tag.clone();
    let loader = || async move {
        loaded.send(()).unwrap();
        pending.await.unwrap();
        Ok(Some("loaded".to_owned()))
    };
    let leader = tokio::spawn(async move {
        leader_client
            .get_or_load_locked(spec(&leader_tag), loader)
            .await
    });
    tokio::time::timeout(Duration::from_secs(2), started)
        .await
        .unwrap()
        .unwrap();
    let same = node.get_or_load_locked::<String, _, _>(spec(&tag), || async {
        panic!("local follower loaded")
    });
    let remote = other.get_or_load_locked::<String, _, _>(spec(&tag), || async {
        panic!("remote follower loaded")
    });
    let (a, b) = tokio::time::timeout(Duration::from_millis(750), async {
        tokio::join!(same, remote)
    })
    .await
    .expect("both followers must finish before the leader is released");
    for error in [a.unwrap_err(), b.unwrap_err()] {
        assert!(
            matches!(error, AppError::Business { code, message, details: None }
            if code.default_http_status().as_u16() == 503 && message == "cache service temporarily unavailable")
        );
    }
    resume.send(()).unwrap();
    assert_eq!(leader.await.unwrap().unwrap(), "loaded");
    let cached = other.get_or_load_locked::<String, _, _>(spec(&tag), || async {
        panic!("cache miss after publish")
    });
    assert_eq!(cached.await.unwrap(), "loaded");
    let local_counts = node.metrics().snapshot();
    let remote_counts = other.metrics().snapshot();
    assert_eq!(
        (local_counts.lock_timeouts, remote_counts.lock_timeouts),
        (1, 1)
    );
    assert_eq!(
        (
            local_counts.business_loader_calls,
            remote_counts.business_loader_calls
        ),
        (1, 0)
    );
}

#[tokio::test]
#[ignore = "requires a dedicated Redis database via RHENIUM_CACHE_LOCK_TEST_REDIS_URL"]
async fn expired_cache_lease_cannot_replace_value_or_delete_new_owner() {
    tokio::time::timeout(Duration::from_secs(15), async {
        let redis_client =
            redis::Client::open(std::env::var("RHENIUM_CACHE_LOCK_TEST_REDIS_URL").unwrap())
                .unwrap();
        let first = CacheClient::new(
            redis::aio::ConnectionManager::new(redis_client.clone())
                .await
                .unwrap(),
        );
        let second = CacheClient::new(
            redis::aio::ConnectionManager::new(redis_client)
                .await
                .unwrap(),
        );
        let tag = format!("lease_{}", uuid::Uuid::new_v4());
        let data_key = RedisKey::CacheV2Data(&tag).as_key();
        let lock_key = RedisKey::CacheV2Lock(&tag).as_key();
        let (started, loading) = tokio::sync::oneshot::channel();
        let (finish, paused) = tokio::sync::oneshot::channel();
        let loader = || async move {
            started.send(()).unwrap();
            paused.await.unwrap();
            Ok(Some("expired-owner".to_owned()))
        };
        let stale = tokio::spawn({
            let first = first.clone();
            let tag = tag.clone();
            async move {
                first
                    .get_or_load_locked(
                        CacheLoadSpec::new(
                            &tag,
                            "e1",
                            15_000,
                            (ErrorCode::UserNotFound, "missing"),
                            first.cache_config(),
                        ),
                        loader,
                    )
                    .await
            }
        });
        loading.await.unwrap();

        let mut connection = second.redis_conn();
        let expired: bool = connection.pexpire(&lock_key, 1).await.unwrap();
        assert!(expired, "the first process must own a live lease");
        while connection.exists::<_, bool>(&lock_key).await.unwrap() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let fresh = second
            .get_or_load_locked(
                CacheLoadSpec::new(
                    &tag,
                    "e1",
                    15_000,
                    (ErrorCode::UserNotFound, "missing"),
                    CacheConfig::default(),
                ),
                || async { Ok(Some("new-owner".to_owned())) },
            )
            .await
            .unwrap();
        assert_eq!(fresh, "new-owner");
        let third = second
            .acquire_lock(RedisKey::CacheV2Lock(&tag), Duration::from_secs(5))
            .await
            .unwrap()
            .unwrap();
        finish.send(()).unwrap();
        assert_eq!(stale.await.unwrap().unwrap(), "new-owner");
        assert!(first.metrics().snapshot().stale_publish_rejections >= 1);
        let owner: String = connection.get(third.key()).await.unwrap();
        let value: String = connection.get(&data_key).await.unwrap();
        assert_eq!(owner, third.token());
        let published: CacheEnvelope<String> = serde_json::from_str(&value).unwrap();
        assert_eq!(published.entry, CacheEntry::Found("new-owner".to_owned()));

        second.release_lock(&third).await.unwrap();
        let _: () = connection.del(data_key).await.unwrap();
    })
    .await
    .unwrap();
}

#[tokio::test]
#[ignore = "requires a dedicated Redis database via RHENIUM_CACHE_LOCK_TEST_REDIS_URL"]
async fn locked_loader_preserves_business_errors_times_out_and_does_not_cache_5xx() {
    let redis_url = std::env::var("RHENIUM_CACHE_LOCK_TEST_REDIS_URL").unwrap();
    let redis_client = redis::Client::open(redis_url).unwrap();
    let manager = redis::aio::ConnectionManager::new(redis_client)
        .await
        .unwrap();
    let cache = CacheClient::new(manager);

    fn test_spec(tag: &str) -> CacheLoadSpec<'_> {
        CacheLoadSpec::new(
            tag,
            "e1",
            15_000,
            (ErrorCode::UserNotFound, "missing"),
            CacheConfig {
                lock_wait_budget_ms: 100,
                ..CacheConfig::default()
            },
        )
    }
    let business_tag = format!("business_{}", uuid::Uuid::new_v4());
    let business = cache
        .get_or_load_locked::<String, _, _>(test_spec(&business_tag), || async {
            Err(AppError::biz_with_details(
                ErrorCode::BadRequest,
                "invalid",
                serde_json::json!({"field":"name"}),
            ))
        })
        .await
        .unwrap_err();
    assert!(matches!(
        business,
        AppError::Business { code: ErrorCode::BadRequest, details: Some(details), .. }
            if details == serde_json::json!({"field":"name"})
    ));

    let timeout_tag = format!("timeout_{}", uuid::Uuid::new_v4());
    let lease = cache
        .acquire_lock(RedisKey::CacheV2Lock(&timeout_tag), Duration::from_secs(3))
        .await
        .unwrap()
        .unwrap();
    let timeout = cache
        .get_or_load_locked::<String, _, _>(test_spec(&timeout_tag), || async {
            panic!("loader must not run while another lease is held")
        })
        .await
        .unwrap_err();
    assert!(matches!(
        timeout,
        AppError::Business {
            code: ErrorCode::ServiceUnavailable,
            ..
        }
    ));
    assert_eq!(cache.metrics().snapshot().lock_timeouts, 1);
    cache.release_lock(&lease).await.unwrap();

    let transient_tag = format!("transient_{}", uuid::Uuid::new_v4());
    let first = cache
        .get_or_load_locked::<String, _, _>(test_spec(&transient_tag), || async {
            Err(AppError::internal("loader failed"))
        })
        .await
        .unwrap_err();
    assert!(matches!(first, AppError::Internal(message) if message == "loader failed"));
    let key = RedisKey::CacheV2Lock(&transient_tag).as_key();
    let lease_exists: bool = redis::cmd("EXISTS")
        .arg(key)
        .query_async(&mut cache.redis_conn())
        .await
        .unwrap();
    assert!(
        !lease_exists,
        "loader errors must release the lease before returning"
    );
    let value = cache
        .get_or_load_locked(test_spec(&transient_tag), || async {
            Ok(Some("recovered".to_owned()))
        })
        .await
        .unwrap();
    assert_eq!(value, "recovered");
    let key = RedisKey::CacheV2Data(&transient_tag).as_key();
    redis::cmd("DEL")
        .arg(key)
        .query_async::<()>(&mut cache.redis_conn())
        .await
        .unwrap();
}

type DriftResult<T = ()> = Result<T, Box<dyn std::error::Error + Send + Sync>>;
const DRIFT_NOT_FOUND: (ErrorCode, &str) = (ErrorCode::UserNotFound, "versioned row missing");
const DRIFT_WAIT: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, PartialEq, Eq)]
enum DriftCase {
    Single,
    Found,
    Missing,
    Deadline,
}

#[tokio::test]
#[ignore = "requires RHENIUM_EPOCH_TEST_PG_URL and RHENIUM_CACHE_LOCK_TEST_REDIS_URL"]
async fn versioned_epoch_drift_coalesces_late_followers_and_bounds_their_wait() -> DriftResult {
    let pg_url = std::env::var("RHENIUM_EPOCH_TEST_PG_URL")?;
    let admin = sqlx::PgPool::connect(&pg_url).await?;
    let mut guard = admin.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(762451903704524)")
        .execute(&mut *guard)
        .await?;
    sqlx::query("CREATE SCHEMA rhenium_versioned_drift_test")
        .execute(&admin)
        .await?;
    // Join the bounded fixture before cleanup, even if an assertion panics.
    let result = tokio::spawn(async move {
        tokio::time::timeout(Duration::from_secs(35), check_versioned_drift(pg_url)).await?
    })
    .await;
    sqlx::query("DROP SCHEMA rhenium_versioned_drift_test CASCADE")
        .execute(&admin)
        .await?;
    guard.rollback().await?;
    result?
}

async fn check_versioned_drift(pg_url: String) -> DriftResult {
    let pool = sqlx::postgres::PgPoolOptions::new()
        .after_connect(|conn, _| {
            Box::pin(async {
                sqlx::query("SET search_path TO rhenium_versioned_drift_test")
                    .execute(conn)
                    .await?;
                Ok(())
            })
        })
        .connect(&pg_url)
        .await?;
    sqlx::raw_sql(include_str!(
        "../../../../db/migrations/0006_cache_version_epochs.sql"
    ))
    .execute(&pool)
    .await?;
    let redis = redis::Client::open(std::env::var("RHENIUM_CACHE_LOCK_TEST_REDIS_URL")?)?;
    for (scope, case) in [
        ("config_public", DriftCase::Single),
        ("notices_global", DriftCase::Found),
        ("tags_global", DriftCase::Missing),
        ("languages_global", DriftCase::Deadline),
    ] {
        run_drift_case(&pool, &redis, scope, case).await?;
    }
    Ok(())
}

async fn run_drift_case(
    pool: &sqlx::PgPool,
    redis: &redis::Client,
    scope: &'static str,
    case: DriftCase,
) -> DriftResult {
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };
    use tokio::{task::JoinSet, time::Instant};

    let cache = CacheClient::new_with_config(
        redis::aio::ConnectionManager::new(redis.clone()).await?,
        CacheConfig {
            lock_wait_budget_ms: DRIFT_WAIT.as_millis() as u64,
            ..CacheConfig::default()
        },
    );
    let prefix = format!("versioned_drift_{}", uuid::Uuid::new_v4());
    let tag = |epoch| format!("{prefix}_e{epoch}");
    let last_epoch = if case == DriftCase::Single { 2 } else { 4 };
    let mut barriers = Vec::new();
    for epoch in 1..=last_epoch {
        barriers.push(
            cache
                .acquire_lock(RedisKey::CacheV2Lock(&tag(epoch)), Duration::from_secs(15))
                .await?
                .ok_or("could not acquire a unique fixture lock")?,
        );
    }
    let final_barrier = barriers.pop().ok_or("missing final fixture lock")?;

    let calls = Arc::new(AtomicUsize::new(0));
    let mut requests = JoinSet::new();
    let request = || {
        let (cache, pool, calls, prefix) = (
            cache.clone(),
            pool.clone(),
            Arc::clone(&calls),
            prefix.clone(),
        );
        async move {
            let start = Instant::now();
            let result = cache.get_or_load_versioned::<i64, _>(
                &pool, &[(scope, 0)], &prefix, 15_000, DRIFT_NOT_FOUND,
                move |tx| {
                    calls.fetch_add(1, Ordering::Relaxed);
                    Box::pin(async move {
                        sqlx::query_scalar(
                            "SELECT version FROM cache_epoch WHERE scope = $1 AND entity_id = 0 AND $2",
                        )
                            .bind(scope)
                            .bind(case != DriftCase::Missing)
                            .fetch_optional(tx)
                            .await
                            .map_err(AppError::internal)
                    })
                },
            ).await;
            (start.elapsed(), result)
        }
    };

    let cohort = if case == DriftCase::Single { 1 } else { 16 };
    for _ in 0..cohort {
        requests.spawn(request());
    }
    wait_for_drift_misses(&cache, cohort).await?;
    if case == DriftCase::Deadline {
        // Spend part of the original budget before announcing the new generation.
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    advance_drift_epoch(pool, scope, 2).await?;
    assert!(cache.release_lock(&barriers[0]).await?);
    wait_for_drift_misses(&cache, cohort * 2).await?;
    if case != DriftCase::Single {
        advance_drift_epoch(pool, scope, 3).await?;
        // This request starts at e3 and creates the local e3 flight while e2 is held.
        requests.spawn(request());
        wait_for_drift_misses(&cache, cohort * 2 + 1).await?;
        assert!(cache.release_lock(&barriers[1]).await?);
        // The current-thread runtime observes each miss after the request joins its flight.
        wait_for_drift_misses(&cache, cohort * 3 + 1).await?;
        advance_drift_epoch(pool, scope, 4).await?;
        assert!(cache.release_lock(&barriers[2]).await?);
    }
    let final_misses = if last_epoch == 2 { 2 } else { cohort * 4 + 2 };
    wait_for_drift_misses(&cache, final_misses).await?;
    assert_eq!(calls.load(Ordering::Relaxed), 0);
    if case != DriftCase::Deadline {
        assert!(cache.release_lock(&final_barrier).await?);
    }
    let mut completed = 0;
    while let Some(request) = requests.join_next().await {
        let (elapsed, result) = request?;
        match case {
            DriftCase::Single | DriftCase::Found => assert_eq!(result?, last_epoch),
            DriftCase::Missing => assert!(matches!(
                result, Err(AppError::Business { code, message, details: None })
                    if code == DRIFT_NOT_FOUND.0 && message == DRIFT_NOT_FOUND.1
                        && code.default_http_status().as_u16() == 404
            )),
            DriftCase::Deadline => {
                assert!(matches!(
                    result,
                    Err(AppError::Business {
                        code: ErrorCode::ServiceUnavailable,
                        ..
                    })
                ));
                assert!(
                    elapsed < DRIFT_WAIT + Duration::from_secs(1),
                    "wait budget was reset: {elapsed:?}"
                );
            }
        }
        completed += 1;
    }

    let metrics = cache.metrics().snapshot();
    let expected_requests = if case == DriftCase::Single { 1 } else { 17 };
    assert_eq!(completed, expected_requests);
    let expected_loads = usize::from(case != DriftCase::Deadline);
    assert_eq!(calls.load(Ordering::Relaxed), expected_loads);
    assert_eq!(metrics.business_loader_calls, expected_loads as u64);
    assert_eq!(metrics.lock_timeouts > 0, case == DriftCase::Deadline);
    if case == DriftCase::Deadline {
        assert!(cache.release_lock(&final_barrier).await?);
    }

    let mut connection = cache.redis_conn();
    for epoch in 1..=last_epoch {
        let key = RedisKey::CacheV2Data(&tag(epoch)).as_key();
        let exists: bool = connection.exists(&key).await?;
        let should_publish = epoch == last_epoch && case != DriftCase::Deadline;
        assert_eq!(exists, should_publish, "e{epoch} cache");
        let _: () = connection.del(key).await?;
    }
    Ok(())
}

async fn wait_for_drift_misses(cache: &CacheClient, expected: u64) -> DriftResult {
    tokio::time::timeout(Duration::from_secs(2), async {
        while cache.metrics().snapshot().misses < expected {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await?;
    assert_eq!(cache.metrics().snapshot().misses, expected);
    Ok(())
}

async fn advance_drift_epoch(pool: &sqlx::PgPool, scope: &str, expected: i64) -> DriftResult {
    let mut tx = pool.begin().await?;
    assert_eq!(
        rhenium_infra::db::bump_cache_epoch(&mut tx, scope, 0).await?,
        expected
    );
    tx.commit().await?;
    Ok(())
}
