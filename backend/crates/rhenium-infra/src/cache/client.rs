use moka::future::Cache;
use redis::aio::ConnectionManager;
use redis::{AsyncCommands, Script};
use rhenium_core::{AppError, AppResult, JudgeStatus, SubmissionId, UserId};
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::collections::HashMap;
use std::future::Future;
use std::time::Duration;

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

/// Bounded judge progress metadata. Source code and diagnostics are intentionally absent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct JudgeStatusCache {
    pub submit_id: SubmissionId,
    pub submission_judge_version: i64,
    pub status: JudgeStatus,
    pub passed_cases: Option<i32>,
    pub total_cases: Option<i32>,
    pub time_ms: Option<i32>,
    pub memory_kb: Option<i32>,
    pub judger_node: Option<String>,
    pub updated_at: i64,
}

impl JudgeStatusCache {
    pub fn validate(&self) -> AppResult<()> {
        if self
            .passed_cases
            .zip(self.total_cases)
            .is_some_and(|(passed, total)| passed > total)
            || self.passed_cases.is_some_and(|value| value < 0)
            || self.total_cases.is_some_and(|value| value < 0)
            || self.time_ms.is_some_and(|value| value < 0)
            || self.memory_kb.is_some_and(|value| value < 0)
            || self
                .judger_node
                .as_ref()
                .is_some_and(|node| node.len() > 128)
        {
            return Err(AppError::internal("invalid bounded judge status metadata"));
        }
        Ok(())
    }

    pub fn state_rank(status: JudgeStatus) -> u8 {
        status.state_rank()
    }

    #[cfg(test)]
    fn accepts_update(current: &Self, incoming: &Self) -> bool {
        if incoming.submission_judge_version > current.submission_judge_version {
            return true;
        }
        if incoming.submission_judge_version < current.submission_judge_version {
            return false;
        }
        (incoming.status == JudgeStatus::Judging
            && current.status == JudgeStatus::Judging
            && match (current.passed_cases, incoming.passed_cases) {
                (None, Some(_)) => true,
                (Some(old), Some(new)) => new > old,
                _ => false,
            })
            || Self::state_rank(incoming.status) > Self::state_rank(current.status)
    }
}

fn decode_cached_judge_status(submission_id: SubmissionId, raw: &str) -> Option<JudgeStatusCache> {
    match serde_json::from_str::<JudgeStatusCache>(raw) {
        Ok(status) if status.submit_id == submission_id && status.validate().is_ok() => {
            Some(status)
        }
        Ok(_) => {
            tracing::warn!(%submission_id, "Ignoring mismatched or invalid cached judge status");
            None
        }
        Err(error) => {
            tracing::warn!(
                %submission_id,
                error = %error,
                "Ignoring invalid cached judge status"
            );
            None
        }
    }
}

fn decode_submission_statuses(
    ids: &[SubmissionId],
    raw: Vec<Option<String>>,
) -> AppResult<HashMap<SubmissionId, JudgeStatusCache>> {
    if raw.len() != ids.len() {
        return Err(AppError::internal(
            "Redis MGET returned an unexpected number of values",
        ));
    }
    Ok(ids
        .iter()
        .copied()
        .zip(raw)
        .filter_map(|(id, value)| {
            value
                .and_then(|json| decode_cached_judge_status(id, &json))
                .map(|status| (id, status))
        })
        .collect())
}

#[cfg(test)]
fn cached_version_from_json(raw: &str) -> Option<f64> {
    let value = serde_json::from_str::<serde_json::Value>(raw).ok()?;
    let object = value.as_object()?;
    let version = object.get("submission_judge_version")?;
    let parsed = match version {
        serde_json::Value::Number(number) => number.as_f64()?,
        serde_json::Value::String(value) => value.parse::<f64>().ok()?,
        _ => return None,
    };
    parsed.is_finite().then_some(parsed)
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

    pub async fn upsert_submission_status_cas(&self, status: &JudgeStatusCache) -> AppResult<bool> {
        self.update_submission_status(status, "").await
    }

    pub async fn index_pending_submission(&self, status: &JudgeStatusCache) -> AppResult<bool> {
        self.update_submission_status(status, "enqueue").await
    }

    pub async fn finish_pending_submission(&self, status: &JudgeStatusCache) -> AppResult<bool> {
        self.update_submission_status(status, "remove").await
    }

    async fn update_submission_status(
        &self,
        status: &JudgeStatusCache,
        queue_action: &str,
    ) -> AppResult<bool> {
        status.validate()?;
        const LUA_STATUS_CAS: &str = r#"
            local key = KEYS[1]
            local incoming = cjson.decode(ARGV[1])
            local ttl = tonumber(ARGV[2])
            local function store()
                if ARGV[3] == 'enqueue' then
                    redis.call('ZADD', KEYS[2], ARGV[4], ARGV[4])
                elseif ARGV[3] == 'remove' then
                    redis.call('ZREM', KEYS[2], ARGV[4])
                end
                redis.call('SET', key, ARGV[1], 'EX', ttl)
                return 1
            end
            local current_json = redis.call('GET', key)
            if current_json then
                local decode_ok, current = pcall(cjson.decode, current_json)
                if not decode_ok or type(current) ~= 'table' then
                    return store()
                end
                local incoming_version = tonumber(incoming.submission_judge_version)
                local current_version = tonumber(current.submission_judge_version)
                if current_version == nil then
                    return store()
                end
                local function rank(status)
                    if status == 5 then return 1 end
                    if status == 6 then return 2 end
                    if status == 7 then return 3 end
                    return 4
                end
                local accepted = incoming_version > current_version
                if incoming_version == current_version then
                    accepted = rank(incoming.status) > rank(current.status)
                    if incoming.status == 7 and current.status == 7 then
                        accepted = incoming.passed_cases ~= nil and
                            incoming.passed_cases ~= cjson.null and
                            (current.passed_cases == nil or current.passed_cases == cjson.null or
                             tonumber(incoming.passed_cases) > tonumber(current.passed_cases))
                    end
                end
                if not accepted then return 0 end
            end
            return store()
        "#;

        let serialized = serde_json::to_string(status).map_err(AppError::internal)?;
        let ttl = RedisKey::judge_status_ttl(status.status)
            .resolve_secs()
            .ok_or_else(|| AppError::internal("judge status TTL must be finite"))?;
        let mut conn = self.redis.clone();
        let accepted: i32 = Script::new(LUA_STATUS_CAS)
            .key(RedisKey::SubmissionStatus(status.submit_id).as_key())
            .key(RedisKey::JudgePendingQueue.as_key())
            .arg(serialized)
            .arg(ttl)
            .arg(queue_action)
            .arg(status.submit_id.get())
            .invoke_async(&mut conn)
            .await
            .map_err(AppError::internal)?;
        Ok(accepted == 1)
    }

    pub async fn get_submission_status(
        &self,
        submission_id: SubmissionId,
    ) -> AppResult<Option<JudgeStatusCache>> {
        let mut conn = self.redis.clone();
        let value: Option<String> = conn
            .get(RedisKey::SubmissionStatus(submission_id).as_key())
            .await
            .map_err(AppError::internal)?;
        Ok(value.and_then(|json| decode_cached_judge_status(submission_id, &json)))
    }

    pub async fn get_submission_statuses(
        &self,
        ids: &[SubmissionId],
    ) -> AppResult<HashMap<SubmissionId, JudgeStatusCache>> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let keys: Vec<String> = ids
            .iter()
            .map(|id| RedisKey::SubmissionStatus(*id).as_key())
            .collect();
        let mut conn = self.redis.clone();
        let mut command = redis::cmd("MGET");
        command.arg(&keys);
        let raw: Vec<Option<String>> =
            tokio::time::timeout(Duration::from_secs(3), command.query_async(&mut conn))
                .await
                .map_err(AppError::internal)?
                .map_err(AppError::internal)?;
        decode_submission_statuses(ids, raw)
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

#[cfg(test)]
mod batch_status_tests {
    use super::*;

    #[test]
    fn mismatched_mget_lengths_are_rejected() {
        let ids = [SubmissionId::new(1).unwrap()];
        assert!(decode_submission_statuses(&ids, vec![]).is_err());
        assert!(decode_submission_statuses(&ids, vec![None, None]).is_err());
        assert!(decode_submission_statuses(&ids, vec![None])
            .unwrap()
            .is_empty());
    }
}
