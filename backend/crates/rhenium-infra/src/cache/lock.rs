use std::{future::Future, time::Duration};

use redis::Script;
use rhenium_core::{AppError, AppResult};
use uuid::Uuid;

use super::{keys::RedisKey, CacheClient};

/// An acquired Redis lock with a unique owner token.
///
/// Dropping a lease does not unlock it. Call release_lock(&lease).await or use try_with_lock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockLease {
    key: String,
    token: String,
}

impl LockLease {
    pub fn key(&self) -> &str {
        &self.key
    }
    pub fn token(&self) -> &str {
        &self.token
    }
}

impl CacheClient {
    pub async fn acquire_lock(
        &self,
        key: RedisKey<'_>,
        ttl: Duration,
    ) -> AppResult<Option<LockLease>> {
        let key_name = validate_lock_key(&key)?;
        let ttl_ms = ttl_millis(ttl)?;
        let token = new_lock_token();
        let mut connection = self.redis_conn();
        let response: Option<String> = redis::cmd("SET")
            .arg(&key_name)
            .arg(&token)
            .arg("NX")
            .arg("PX")
            .arg(ttl_ms)
            .query_async(&mut connection)
            .await
            .map_err(AppError::internal)?;
        if parse_set_response(response.as_deref())? {
            Ok(Some(LockLease {
                key: key_name,
                token,
            }))
        } else {
            Ok(None)
        }
    }

    pub async fn acquire_lock_default_ttl(
        &self,
        key: RedisKey<'_>,
    ) -> AppResult<Option<LockLease>> {
        let secs = key
            .default_ttl()
            .resolve_secs()
            .ok_or_else(|| AppError::internal("lock key has no fixed default TTL"))?;
        self.acquire_lock(key, Duration::from_secs(secs)).await
    }

    pub async fn release_lock(&self, lease: &LockLease) -> AppResult<bool> {
        const SCRIPT: &str = "if redis.call('GET', KEYS[1]) == ARGV[1] then return redis.call('DEL', KEYS[1]) else return 0 end";
        let mut connection = self.redis_conn();
        let deleted: i64 = Script::new(SCRIPT)
            .key(&lease.key)
            .arg(&lease.token)
            .invoke_async(&mut connection)
            .await
            .map_err(AppError::internal)?;
        Ok(deleted == 1)
    }

    pub async fn renew_lock(&self, lease: &LockLease, ttl: Duration) -> AppResult<bool> {
        const SCRIPT: &str = "if redis.call('GET', KEYS[1]) == ARGV[1] then return redis.call('PEXPIRE', KEYS[1], tonumber(ARGV[2])) else return 0 end";
        let ttl_ms = ttl_millis(ttl)?;
        let mut connection = self.redis_conn();
        let renewed: i64 = Script::new(SCRIPT)
            .key(&lease.key)
            .arg(&lease.token)
            .arg(ttl_ms)
            .invoke_async(&mut connection)
            .await
            .map_err(AppError::internal)?;
        Ok(renewed == 1)
    }

    pub async fn try_with_lock<T, F, Fut>(
        &self,
        key: RedisKey<'_>,
        ttl: Duration,
        work: F,
    ) -> AppResult<Option<T>>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = AppResult<T>>,
    {
        let lease = self.acquire_lock(key, ttl).await?;
        run_with_lock_lifecycle(lease, work, |lease| async move {
            self.release_lock(&lease).await
        })
        .await
    }
}

fn validate_lock_key(key: &RedisKey<'_>) -> AppResult<String> {
    if !key.is_lock_key() {
        return Err(AppError::internal(
            "Redis key is not registered as a lock key",
        ));
    }
    if let RedisKey::LockCronJob(name) = key {
        if name.trim().is_empty() || name.chars().any(|ch| ch.is_whitespace() || ch.is_control()) {
            return Err(AppError::internal(
                "cron lock name must be non-empty and contain no whitespace or control characters",
            ));
        }
    }
    Ok(key.as_key())
}

fn ttl_millis(ttl: Duration) -> AppResult<u64> {
    let millis = u64::try_from(ttl.as_millis()).map_err(AppError::internal)?;
    if millis == 0 {
        return Err(AppError::internal(
            "Redis lock TTL must be at least one millisecond",
        ));
    }
    Ok(millis)
}

fn parse_set_response(response: Option<&str>) -> AppResult<bool> {
    match response {
        Some("OK") => Ok(true),
        None => Ok(false),
        Some(_) => Err(AppError::internal("unexpected Redis SET NX PX response")),
    }
}

fn new_lock_token() -> String {
    Uuid::new_v4().to_string()
}

async fn run_with_lock_lifecycle<T, F, Fut, R, RFut>(
    lease: Option<LockLease>,
    work: F,
    release: R,
) -> AppResult<Option<T>>
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = AppResult<T>>,
    R: FnOnce(LockLease) -> RFut,
    RFut: Future<Output = AppResult<bool>>,
{
    let Some(lease) = lease else {
        return Ok(None);
    };
    let result = work().await;
    let key = lease.key.clone();
    if let Err(error) = release(lease).await {
        tracing::warn!(key = %key, error = %error, "Failed to release Redis distributed lock");
    }
    result.map(Some)
}

#[cfg(test)]
mod tests {
    use super::{
        new_lock_token, parse_set_response, run_with_lock_lifecycle, ttl_millis, validate_lock_key,
        LockLease,
    };
    use crate::cache::keys::RedisKey;
    use rhenium_core::{AppError, ContestId};
    use std::{
        num::NonZeroI64,
        sync::{
            atomic::{AtomicBool, Ordering},
            Arc,
        },
        time::Duration,
    };

    fn lease() -> LockLease {
        LockLease {
            key: "lock".into(),
            token: "owner".into(),
        }
    }

    #[test]
    fn lock_key_validation_covers_registered_and_invalid_keys() {
        let id = ContestId(NonZeroI64::MIN);
        assert!(validate_lock_key(&RedisKey::LockContestRank(id)).is_ok());
        assert!(validate_lock_key(&RedisKey::LockCronJob("contest_rank_flush")).is_ok());
        assert!(validate_lock_key(&RedisKey::LoginToken("token")).is_err());
        let control = format!("bad{}name", char::from(7));
        for name in ["", "   ", "bad name", "bad\nname", control.as_str()] {
            assert!(validate_lock_key(&RedisKey::LockCronJob(name)).is_err());
        }
    }

    #[test]
    fn ttl_validation_rejects_zero_submillisecond_and_overflow() {
        assert!(ttl_millis(Duration::ZERO).is_err());
        assert!(ttl_millis(Duration::from_nanos(999_999)).is_err());
        assert_eq!(ttl_millis(Duration::from_millis(1)).ok(), Some(1));
        assert_eq!(ttl_millis(Duration::from_secs(10)).ok(), Some(10_000));
        assert!(ttl_millis(Duration::new(u64::MAX, 0)).is_err());
    }

    #[test]
    fn set_response_and_owner_tokens_are_valid() {
        assert!(matches!(parse_set_response(Some("OK")), Ok(true)));
        assert!(matches!(parse_set_response(None), Ok(false)));
        assert!(parse_set_response(Some("NO")).is_err());
        let first = new_lock_token();
        let second = new_lock_token();
        assert!(!first.is_empty());
        assert_ne!(first, second);
    }

    #[tokio::test]
    async fn lifecycle_without_lease_skips_work_and_release() {
        let called = Arc::new(AtomicBool::new(false));
        let work_called = Arc::clone(&called);
        let release_called = Arc::clone(&called);
        let result = run_with_lock_lifecycle(
            None,
            move || async move {
                work_called.store(true, Ordering::SeqCst);
                Ok::<_, AppError>(42)
            },
            move |_| async move {
                release_called.store(true, Ordering::SeqCst);
                Ok(true)
            },
        )
        .await;
        assert!(matches!(result, Ok(None)));
        assert!(!called.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn lifecycle_releases_after_success() {
        let released = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&released);
        let result = run_with_lock_lifecycle(
            Some(lease()),
            || async { Ok::<_, AppError>(42) },
            move |_| async move {
                flag.store(true, Ordering::SeqCst);
                Ok(true)
            },
        )
        .await;
        assert!(matches!(result, Ok(Some(42))));
        assert!(released.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn lifecycle_releases_after_work_error_and_preserves_it() {
        let released = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&released);
        let result = run_with_lock_lifecycle(
            Some(lease()),
            || async { Err::<i32, _>(AppError::internal("work failed")) },
            move |_| async move {
                flag.store(true, Ordering::SeqCst);
                Ok(true)
            },
        )
        .await;
        assert!(result.is_err_and(|err| err.to_string().contains("work failed")));
        assert!(released.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn lifecycle_ignores_release_error_after_success() {
        let result = run_with_lock_lifecycle(
            Some(lease()),
            || async { Ok::<_, AppError>(42) },
            |_| async { Err(AppError::internal("release failed")) },
        )
        .await;
        assert!(matches!(result, Ok(Some(42))));
    }
}
