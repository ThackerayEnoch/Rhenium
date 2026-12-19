use super::{isolated, support::*, *};
use rhenium_core::{AppError, ErrorCode, UserId};
use rhenium_infra::{
    cache::{AuthzCacheKey, AuthzEvaluation, CacheClient, RedisKey},
    db::{bump_cache_epoch, load_cache_epochs},
};

#[test]
#[ignore = "requires disposable PostgreSQL and RabbitMQ plus an isolated Redis process"]
fn authoritative_epoch_updates_publish_only_after_a_matching_snapshot() -> TestResult {
    isolated::run_review(|fixture| Box::pin(epoch_drifts(fixture)))
}

async fn epoch_drifts(fixture: &mut isolated::Fixture) -> TestResult {
    let nodes = Nodes::start(fixture, 900).await?;
    for drifts in 1..=3 {
        let redis = redis::Client::open(fixture.redis_url.as_str())?;
        let cache = CacheClient::new(redis.get_connection_manager().await?);
        let user = UserId::try_from(nodes.user(&format!("version_update_{drifts}"), &[]).await?)?;
        let policy = "test:epoch_update";
        let initial = load_cache_epochs(
            &nodes.db,
            &[
                ("user_session", user.get()),
                ("user_authz", user.get()),
                ("rbac_global", 0),
            ],
        )
        .await?;
        assert_eq!(initial, [0, 0, 1]);
        let rbac_global = initial[2];
        let tag = |version| format!("authz:{policy}:{user}:0:e0_{version}_{rbac_global}");
        let mut leases = Vec::new();
        for generation in 1..drifts {
            let tag = tag(generation);
            leases.push(
                cache
                    .acquire_lock(RedisKey::CacheV2Lock(&tag), Duration::from_secs(5))
                    .await?
                    .ok_or("expected a fresh Redis lease")?,
            );
        }
        advance(&nodes.db, user, 1).await?;
        let key = AuthzCacheKey {
            policy,
            user,
            resource: None,
        };
        let load = cache.get_or_load_authz(&nodes.db, key, initial, |conn, _, _, _| {
            Box::pin(async move {
                let active: bool =
                    sqlx::query_scalar("SELECT NOT is_disabled FROM user_account WHERE id=$1")
                        .bind(user)
                        .fetch_one(conn)
                        .await
                        .map_err(AppError::internal)?;
                Ok(AuthzEvaluation {
                    decision: active,
                    boundaries_ms: [None; 3],
                })
            })
        });
        let updates = async {
            let metrics = cache.metrics();
            for (i, lease) in leases.iter().enumerate() {
                // The previous snapshot has started before the next generation can
                // wait on its lease. Wait for new contention before committing.
                wait_for(|| metrics.snapshot().authoritative_epoch_queries > i as u64).await?;
                let waits = metrics.snapshot().lock_waits;
                wait_for(|| metrics.snapshot().lock_waits > waits).await?;
                advance(&nodes.db, user, i as i64 + 2).await?;
                assert!(cache.release_lock(lease).await?);
            }
            Ok::<_, Box<dyn std::error::Error>>(())
        };
        let (result, updates) = tokio::join!(load, updates);
        updates?;
        let mut conn = cache.redis_conn();
        for stale in 0..drifts {
            assert!(
                !published(&mut conn, &tag(stale)).await?,
                "stale generation {stale}"
            );
        }
        if drifts < 3 {
            let (active, epochs) = result?;
            assert!(active);
            assert_eq!(epochs, [0, drifts, rbac_global]);
            assert!(published(&mut conn, &tag(drifts)).await?);
            assert_eq!(cache.metrics().snapshot().entry_authz_loader_calls, 1);
        } else {
            assert!(matches!(result, Err(AppError::Business {
                code: ErrorCode::ServiceUnavailable, message, details: None
            }) if message == "cache service temporarily unavailable"));
            assert!(!published(&mut conn, &tag(drifts)).await?);
            assert_eq!(cache.metrics().snapshot().entry_authz_loader_calls, 0);
            assert_eq!(cache.metrics().snapshot().authoritative_epoch_queries, 3);
        }
    }
    Ok(())
}

async fn advance(pool: &PgPool, user: UserId, expected: i64) -> TestResult {
    let mut tx = pool.begin().await?;
    assert_eq!(
        bump_cache_epoch(&mut tx, "user_authz", user.get()).await?,
        expected
    );
    tx.commit().await?;
    Ok(())
}

async fn wait_for(mut ready: impl FnMut() -> bool) -> TestResult {
    tokio::time::timeout(Duration::from_secs(1), async {
        while !ready() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await?;
    Ok(())
}

async fn published(conn: &mut redis::aio::ConnectionManager, tag: &str) -> TestResult<bool> {
    Ok(redis::cmd("EXISTS")
        .arg(RedisKey::CacheV2Data(tag).as_key())
        .query_async(conn)
        .await?)
}
