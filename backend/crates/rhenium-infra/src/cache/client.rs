use moka::future::Cache;
use redis::aio::ConnectionManager;
use redis::{AsyncCommands, Script};
use rhenium_core::{AppError, AppResult, UserId};
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::future::Future;
use std::time::Duration;

use crate::cache::keys::RedisKey;

#[derive(Clone)]
pub struct CacheClient {
    redis: ConnectionManager,
    l1_json: Cache<String, String>,
}

impl CacheClient {
    pub fn new(redis: ConnectionManager) -> Self {
        let l1_json = Cache::builder()
            .max_capacity(10_000)
            .time_to_live(Duration::from_secs(30))
            .build();
        Self { redis, l1_json }
    }

    pub fn redis_conn(&self) -> ConnectionManager {
        self.redis.clone()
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
        let json_payload = self
            .l1_json
            .try_get_with(key_str.clone(), async move {
                let value = loader().await?;
                let serialized =
                    serde_json::to_string(&value).map_err(AppError::internal)?;

                if let Some(ttl_secs) = ttl_policy.resolve_secs() {
                    let _: () = conn
                        .set_ex(&key_str, &serialized, ttl_secs)
                        .await
                        .unwrap_or_else(|e| {
                            tracing::warn!(key = %key_str, error = %e, "Redis SETEX failed");
                        });
                }

                Ok::<String, AppError>(serialized)
            })
            .await
            .map_err(|arc_err| AppError::internal(arc_err.to_string()))?;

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
        let _: Result<usize, _> = conn.del(&raw_keys).await;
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
        let _: usize = conn
            .zrembyscore(&idx_key, "-inf", now_unix)
            .await
            .unwrap_or(0);
        let count: usize = conn.zcard(&idx_key).await.map_err(AppError::internal)?;
        Ok(count)
    }
}
