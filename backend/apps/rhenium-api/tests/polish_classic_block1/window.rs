use redis::AsyncCommands;
use rhenium_core::{ErrorCode, UtcDateTime};
use rhenium_infra::{
    cache::{CacheClient, RedisKey},
    config::CacheConfig,
};
use serde::{Deserialize, Serialize, Serializer};
use std::{cell::Cell, time::Duration};

use super::{
    fixture::{Fixture, TestResult},
    rank::sleep_until,
};

struct DelayedValue {
    value: u8,
    delay_ms: Cell<u64>,
}

impl Serialize for DelayedValue {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let delay = self.delay_ms.replace(0);
        if delay != 0 {
            // Serialization occurs after the DB snapshot commits and before Redis publish.
            tokio::task::block_in_place(|| {
                tokio::runtime::Handle::current()
                    .block_on(tokio::time::sleep(Duration::from_millis(delay)));
            });
        }
        self.value.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for DelayedValue {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Self {
            value: u8::deserialize(deserializer)?,
            delay_ms: Cell::new(0),
        })
    }
}

pub(super) async fn check(fixture: &Fixture) -> TestResult {
    let cache = CacheClient::new_with_config(
        fixture.redis.get_connection_manager().await?,
        CacheConfig {
            v2_read_enabled: true,
            lock_lease_ms: 15_000,
            ..CacheConfig::default()
        },
    );
    let load = |tag, value, delay| {
        cache.get_or_load_versioned_windowed(
            &fixture.db,
            &[],
            tag,
            5_000,
            (ErrorCode::ContestNotFound, "fixture"),
            move |_| {
                Box::pin(async move {
                    Ok(Some(DelayedValue {
                        value,
                        delay_ms: Cell::new(delay),
                    }))
                })
            },
        )
    };
    let mut redis = fixture.redis_conn().await?;
    let (value, window) = load("polish_window_short", 1, 1200).await?;
    let window = window.ok_or("window missing after publication")?;
    assert_eq!(value.value, 1);
    assert_eq!(window.valid_until_ms - window.published_at_ms, 5000);
    let data_key = RedisKey::CacheV2Data("polish_window_short_e").as_key();
    let ttl: i64 = redis.pttl(&data_key).await?;
    assert!(
        (1..=3800).contains(&ttl),
        "remaining Redis TTL was {ttl} ms"
    );
    let hit = load("polish_window_short", 2, 0).await?;
    assert_eq!(hit.0.value, 1);
    assert_eq!(hit.1, Some(window));
    assert_eq!(cache.metrics().snapshot().business_loader_calls, 1);

    // Keep the key physically present to prove the envelope itself rejects the expired value.
    let extended: bool = redis.pexpire(&data_key, 30_000).await?;
    assert!(extended);
    let deadline = time::OffsetDateTime::from_unix_timestamp_nanos(
        i128::from(window.valid_until_ms) * 1_000_000,
    )?;
    sleep_until(deadline).await?;
    let fresh = load("polish_window_short", 2, 0).await?;
    assert_eq!(fresh.0.value, 2);
    assert_ne!(fresh.1, Some(window));
    assert_eq!(cache.metrics().snapshot().business_loader_calls, 2);
    eprintln!("1200 ms publish delay left {ttl} ms Redis TTL; first read at expiry loaded value 2");

    let (value, window) = load("polish_window_expired", 3, 5200).await?;
    assert_eq!(value.value, 3);
    let expired = window.ok_or("slow load fell back without timestamps")?;
    assert!(
        i128::from(expired.valid_until_ms) * 1_000_000
            <= UtcDateTime::now().into_inner().unix_timestamp_nanos()
    );
    for key in [
        RedisKey::CacheV2Lock("polish_window_expired_e"),
        RedisKey::CacheV2Data("polish_window_expired_e"),
    ] {
        let exists: bool = redis.exists(key.as_key()).await?;
        assert!(!exists);
    }
    let retried = load("polish_window_expired", 4, 0).await?;
    assert_eq!(retried.0.value, 4);
    assert_eq!(cache.metrics().snapshot().business_loader_calls, 4);
    eprintln!("5200 ms publish delay returned loaded value, released lock and left no data key");
    Ok(())
}
