use moka::future::Cache;
use redis::aio::ConnectionManager;
use redis::{AsyncCommands, Script};
use rhenium_core::{AppError, AppResult, SubmissionId, UserId};
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::future::Future;
use std::time::Duration;

pub use super::judge_status::JudgeStatusCache;
#[cfg(test)]
use super::judge_status::{cached_version_from_json, decode_cached_judge_status};
use crate::cache::keys::RedisKey;
use crate::cache::metrics::CacheMetrics;
use crate::config::CacheConfig;
use std::sync::Arc;

#[derive(Clone)]
pub struct CacheClient {
    redis: ConnectionManager,
    l1_json: Cache<String, String>,
    pub(super) metrics: Arc<CacheMetrics>,
    pub(super) singleflight: Arc<super::singleflight::FlightTable>,
    config: CacheConfig,
}

fn queue_ahead_from_zrank(rank: Option<usize>) -> AppResult<Option<u64>> {
    rank.map(|value| u64::try_from(value).map_err(AppError::internal))
        .transpose()
}

const LUA_SUBMISSION_RATE_LIMIT: &str = r"
local cooldown = tonumber(ARGV[1])
local cap = tonumber(ARGV[2])
if not cap or cap <= 0 or (cooldown > 0 and redis.call('EXISTS', KEYS[1]) == 1) then
    return 0
end
local raw = redis.call('GET', KEYS[2])
-- Redis INCR accepts canonical signed 64-bit integers. Counts must be nonnegative.
local valid = raw and (raw == '0' or raw:match('^[1-9][0-9]*$'))
    and (#raw < 19 or (#raw == 19 and raw <= '9223372036854775807'))
if valid then
    if redis.call('TTL', KEYS[2]) < 0 then
        redis.call('EXPIRE', KEYS[2], ARGV[3])
    end
    if tonumber(raw) >= cap then
        return 0
    end
    redis.call('INCR', KEYS[2])
else
    redis.call('SET', KEYS[2], '1', 'EX', ARGV[3])
end
if cooldown > 0 then
    redis.call('SET', KEYS[1], '1', 'EX', cooldown)
end
return 1
";

impl CacheClient {
    pub async fn check_submission_rate_limit(
        &self,
        uid: UserId,
        cooldown_secs: u64,
        max_per_minute: u64,
    ) -> AppResult<bool> {
        let minute_key = RedisKey::SubmissionMinuteWindow(uid);
        let minute_ttl = minute_key
            .default_ttl()
            .resolve_secs()
            .ok_or_else(|| AppError::internal("submission minute TTL must be finite"))?;
        let mut conn = self.redis.clone();
        Script::new(LUA_SUBMISSION_RATE_LIMIT)
            .key(RedisKey::SubmissionCooldown(uid).as_key())
            .key(minute_key.as_key())
            .arg(cooldown_secs)
            .arg(max_per_minute)
            .arg(minute_ttl)
            .invoke_async(&mut conn)
            .await
            .map_err(AppError::internal)
    }

    pub fn new(redis: ConnectionManager) -> Self {
        Self::new_with_config(redis, CacheConfig::default())
    }

    pub fn new_with_config(redis: ConnectionManager, config: CacheConfig) -> Self {
        let l1_json = Cache::builder()
            .max_capacity(10_000)
            .time_to_live(Duration::from_secs(2))
            .build();
        Self {
            redis,
            l1_json,
            metrics: Arc::new(CacheMetrics::default()),
            singleflight: Arc::new(super::singleflight::FlightTable::default()),
            config,
        }
    }

    pub fn cache_config(&self) -> CacheConfig {
        self.config
    }

    pub fn metrics(&self) -> Arc<CacheMetrics> {
        Arc::clone(&self.metrics)
    }

    pub fn redis_conn(&self) -> ConnectionManager {
        self.redis.clone()
    }

    pub async fn get_json<T: DeserializeOwned>(&self, key: RedisKey<'_>) -> Option<T> {
        let mut conn = self.redis.clone();
        let raw = match conn.get::<_, Option<String>>(key.as_key()).await {
            Ok(Some(raw)) => raw,
            Ok(None) => return None,
            Err(error) => {
                tracing::warn!(key = %key.as_key(), %error, "JSON cache read failed");
                return None;
            }
        };
        match serde_json::from_str(&raw) {
            Ok(value) => Some(value),
            Err(error) => {
                tracing::warn!(key = %key.as_key(), %error, "Ignoring invalid JSON cache payload");
                None
            }
        }
    }

    pub async fn set_json<T: Serialize>(&self, key: RedisKey<'_>, value: &T) -> AppResult<()> {
        let raw = serde_json::to_string(value).map_err(AppError::internal)?;
        let ttl = key
            .default_ttl()
            .resolve_secs()
            .ok_or_else(|| AppError::internal("JSON cache TTL must be finite"))?;
        let mut conn = self.redis.clone();
        if let Err(error) = conn.set_ex::<_, _, ()>(key.as_key(), raw, ttl).await {
            tracing::warn!(%error, "JSON cache write failed");
        }
        Ok(())
    }

    pub async fn ping(&self) -> AppResult<()> {
        let mut conn = self.redis.clone();
        let _: String = redis::cmd("PING")
            .query_async(&mut conn)
            .await
            .map_err(AppError::internal)?;
        Ok(())
    }

    pub async fn enqueue_pending_submission(&self, submission_id: SubmissionId) -> AppResult<()> {
        let mut conn = self.redis.clone();
        let _: usize = conn
            .zadd(
                RedisKey::JudgePendingQueue.as_key(),
                submission_id.get(),
                submission_id.get(),
            )
            .await
            .map_err(AppError::internal)?;
        Ok(())
    }

    pub async fn remove_pending_submission(&self, submission_id: SubmissionId) -> AppResult<()> {
        let mut conn = self.redis.clone();
        let _: usize = conn
            .zrem(RedisKey::JudgePendingQueue.as_key(), submission_id.get())
            .await
            .map_err(AppError::internal)?;
        Ok(())
    }

    /// Returns the number of submissions ahead, or `None` when the ID is absent.
    pub async fn pending_queue_ahead(&self, submission_id: SubmissionId) -> AppResult<Option<u64>> {
        let mut conn = self.redis.clone();
        let rank: Option<usize> = conn
            .zrank(RedisKey::JudgePendingQueue.as_key(), submission_id.get())
            .await
            .map_err(AppError::internal)?;
        queue_ahead_from_zrank(rank)
    }

    pub async fn list_pending_head(&self, limit: usize) -> AppResult<Vec<SubmissionId>> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let stop = isize::try_from(limit - 1).map_err(AppError::internal)?;
        let mut conn = self.redis.clone();
        let raw_ids: Vec<i64> = conn
            .zrange(RedisKey::JudgePendingQueue.as_key(), 0, stop)
            .await
            .map_err(AppError::internal)?;
        raw_ids
            .into_iter()
            .map(|raw_id| {
                SubmissionId::new(raw_id)
                    .ok_or_else(|| AppError::internal("invalid submission ID in pending queue"))
            })
            .collect()
    }

    pub async fn redis_info_sections(&self, sections: &[&str]) -> AppResult<String> {
        let mut command = redis::cmd("INFO");
        for section in sections {
            command.arg(section);
        }
        let mut conn = self.redis.clone();
        tokio::time::timeout(Duration::from_secs(3), command.query_async(&mut conn))
            .await
            .map_err(AppError::internal)?
            .map_err(AppError::internal)
    }

    pub async fn get_or_load<T, F, Fut>(&self, key: RedisKey<'_>, loader: F) -> AppResult<T>
    where
        T: Serialize + DeserializeOwned,
        F: FnOnce() -> Fut,
        Fut: Future<Output = AppResult<T>>,
    {
        let key_str = key.as_key();
        let mut conn = self.redis.clone();

        if let Ok(Some(cached)) = conn.get::<_, Option<String>>(&key_str).await {
            if let Ok(parsed) = serde_json::from_str::<T>(&cached) {
                return Ok(parsed);
            }
        }

        let ttl_policy = key.default_ttl();
        let redis_key = key_str.clone();
        let json_payload = self
            .l1_json
            .try_get_with(key_str.clone(), async move {
                let value = loader().await?;
                let serialized = serde_json::to_string(&value).map_err(AppError::internal)?;

                if let Some(ttl_secs) = ttl_policy.resolve_secs() {
                    if let Err(error) = conn
                        .set_ex::<_, _, ()>(&redis_key, &serialized, ttl_secs)
                        .await
                    {
                        tracing::warn!(key = %redis_key, error = %error, "Redis SETEX failed");
                    }
                }

                Ok::<String, AppError>(serialized)
            })
            .await
            .map_err(|arc_err| AppError::internal(arc_err.to_string()))?;

        self.l1_json.invalidate(&key_str).await;

        serde_json::from_str::<T>(&json_payload).map_err(AppError::internal)
    }

    pub async fn invalidate_many(&self, keys: &[RedisKey<'_>]) {
        if keys.is_empty() {
            return;
        }
        let raw_keys: Vec<String> = keys.iter().map(RedisKey::as_key).collect();
        for k in &raw_keys {
            self.l1_json.invalidate(k).await;
        }
        let mut conn = self.redis.clone();
        if let Err(error) = conn.del::<_, usize>(&raw_keys).await {
            tracing::warn!(keys = ?raw_keys, error = %error, "Redis DEL failed during cache invalidation");
        }
    }

    pub async fn renew_token_if_needed(&self, token: &str, uid: UserId) -> AppResult<()> {
        const LUA_RENEW: &str = r#"
            local t_key = KEYS[1]
            local u_key = KEYS[2]
            local threshold = tonumber(ARGV[1])
            local ttl = tonumber(ARGV[2])
            local rem = redis.call('TTL', t_key)
            if rem > 0 and rem < threshold then
                redis.call('EXPIRE', t_key, ttl)
                redis.call('EXPIRE', u_key, ttl)
                return 1
            end
            return 0
        "#;

        let mut conn = self.redis.clone();
        let script = Script::new(LUA_RENEW);
        let _: i32 = script
            .key(RedisKey::LoginToken(token).as_key())
            .key(RedisKey::LoginUser(uid).as_key())
            .arg(RedisKey::TOKEN_RENEW_THRESHOLD_SECS)
            .arg(RedisKey::TOKEN_TTL_SECS)
            .invoke_async(&mut conn)
            .await
            .map_err(AppError::internal)?;

        Ok(())
    }

    pub async fn update_token_user_keep_ttl<T: Serialize>(
        &self,
        token: &str,
        session: &T,
    ) -> AppResult<()> {
        let key = RedisKey::LoginToken(token).as_key();
        let payload = serde_json::to_string(session).map_err(AppError::internal)?;
        let mut conn = self.redis.clone();

        let _: () = redis::cmd("SET")
            .arg(&key)
            .arg(&payload)
            .arg("KEEPTTL")
            .query_async(&mut conn)
            .await
            .map_err(AppError::internal)?;

        Ok(())
    }

    pub async fn track_online_token(&self, token: &str, expires_at_unix: i64) -> AppResult<()> {
        let mut conn = self.redis.clone();
        let idx_key = RedisKey::OnlineTokenIndex.as_key();
        let _: () = conn
            .zadd(&idx_key, token, expires_at_unix)
            .await
            .map_err(AppError::internal)?;
        Ok(())
    }

    pub async fn count_online_tokens(&self, now_unix: i64) -> AppResult<usize> {
        let mut conn = self.redis.clone();
        let idx_key = RedisKey::OnlineTokenIndex.as_key();
        if let Err(error) = conn
            .zrembyscore::<_, _, _, usize>(&idx_key, "-inf", now_unix)
            .await
        {
            tracing::warn!(key = %idx_key, error = %error, "Redis ZREMRANGEBYSCORE failed");
        }
        let count: usize = conn.zcard(&idx_key).await.map_err(AppError::internal)?;
        Ok(count)
    }
}

#[cfg(test)]
#[path = "client_tests.rs"]
mod client_tests;
