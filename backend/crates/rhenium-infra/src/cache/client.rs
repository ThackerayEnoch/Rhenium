use moka::future::Cache;
use redis::aio::ConnectionManager;
use redis::{AsyncCommands, Script};
use rhenium_core::{AppError, AppResult, JudgeStatus, SubmissionId, UserId};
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
    match serde_json::from_str(raw) {
        Ok(status) => Some(status),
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

impl CacheClient {
    pub fn new(redis: ConnectionManager) -> Self {
        let l1_json = Cache::builder()
            .max_capacity(10_000)
            .time_to_live(Duration::from_secs(2))
            .build();
        Self { redis, l1_json }
    }

    pub fn redis_conn(&self) -> ConnectionManager {
        self.redis.clone()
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
        status.validate()?;
        const LUA_STATUS_CAS: &str = r#"
            local key = KEYS[1]
            local incoming = cjson.decode(ARGV[1])
            local ttl = tonumber(ARGV[2])
            local current_json = redis.call('GET', key)
            if current_json then
                local decode_ok, current = pcall(cjson.decode, current_json)
                if not decode_ok or type(current) ~= 'table' then
                    redis.call('SET', key, ARGV[1], 'EX', ttl)
                    return 1
                end
                local incoming_version = tonumber(incoming.submission_judge_version)
                local current_version = tonumber(current.submission_judge_version)
                if current_version == nil then
                    redis.call('SET', key, ARGV[1], 'EX', ttl)
                    return 1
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
            redis.call('SET', key, ARGV[1], 'EX', ttl)
            return 1
        "#;

        let serialized = serde_json::to_string(status).map_err(AppError::internal)?;
        let ttl = RedisKey::judge_status_ttl(status.status)
            .resolve_secs()
            .ok_or_else(|| AppError::internal("judge status TTL must be finite"))?;
        let mut conn = self.redis.clone();
        let accepted: i32 = Script::new(LUA_STATUS_CAS)
            .key(RedisKey::SubmissionStatus(status.submit_id).as_key())
            .arg(serialized)
            .arg(ttl)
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
mod tests {
    use super::{
        cached_version_from_json, decode_cached_judge_status, queue_ahead_from_zrank,
        JudgeStatusCache,
    };
    use rhenium_core::{JudgeStatus, SubmissionId};
    use std::num::NonZeroI64;

    fn status(version: i64, status: JudgeStatus, passed_cases: Option<i32>) -> JudgeStatusCache {
        JudgeStatusCache {
            submit_id: SubmissionId(NonZeroI64::new(9).unwrap()),
            submission_judge_version: version,
            status,
            passed_cases,
            total_cases: Some(100),
            time_ms: Some(125),
            memory_kb: Some(2048),
            judger_node: Some("judge-a".to_owned()),
            updated_at: 1_700_000_000,
        }
    }

    #[test]
    fn status_serialization_contains_only_bounded_metadata() {
        let json = serde_json::to_value(status(3, JudgeStatus::Judging, Some(5))).unwrap();
        let fields = json.as_object().unwrap();
        assert_eq!(fields.len(), 9);
        assert_eq!(json["submit_id"], 9);
        assert_eq!(json["submission_judge_version"], 3);
        assert_eq!(json["status"], 7);
        assert_eq!(json["passed_cases"], 5);
        assert_eq!(json["total_cases"], 100);
        assert_eq!(json["time_ms"], 125);
        assert_eq!(json["memory_kb"], 2048);
        assert_eq!(json["judger_node"], "judge-a");
        assert_eq!(json["updated_at"], 1_700_000_000_i64);
        assert!(json.get("source_code").is_none());
        assert!(json.get("diagnostic").is_none());
        let mut optional_fields = status(3, JudgeStatus::Judging, Some(5));
        optional_fields.time_ms = None;
        optional_fields.memory_kb = None;
        optional_fields.judger_node = None;
        let optional_json = serde_json::to_value(optional_fields).unwrap();
        assert!(optional_json["time_ms"].is_null());
        assert!(optional_json["memory_kb"].is_null());
        assert!(optional_json["judger_node"].is_null());
        optional_fields_counts_assertions();
    }

    #[test]
    fn validates_optional_signed_metrics() {
        let mut value = status(3, JudgeStatus::Judging, None);
        value.total_cases = None;
        assert!(value.validate().is_ok());
        value.passed_cases = Some(-1);
        assert!(value.validate().is_err());
        value.passed_cases = Some(5);
        value.total_cases = Some(4);
        assert!(value.validate().is_err());
        value.total_cases = Some(5);
        value.time_ms = Some(-1);
        assert!(value.validate().is_err());
        value.time_ms = None;
        value.memory_kb = Some(-1);
        assert!(value.validate().is_err());
    }

    fn optional_fields_counts_assertions() {
        let mut missing_counts = status(3, JudgeStatus::Judging, None);
        missing_counts.total_cases = None;
        let json = serde_json::to_value(missing_counts).unwrap();
        assert!(json["passed_cases"].is_null());
        assert!(json["total_cases"].is_null());
    }

    #[test]
    fn status_cas_orders_versions_ranks_and_progress() {
        let judging = status(2, JudgeStatus::Judging, Some(4));
        assert!(JudgeStatusCache::accepts_update(
            &judging,
            &status(3, JudgeStatus::Pending, Some(0))
        ));
        assert!(!JudgeStatusCache::accepts_update(
            &judging,
            &status(1, JudgeStatus::Judging, Some(99))
        ));
        assert!(!JudgeStatusCache::accepts_update(
            &judging,
            &status(2, JudgeStatus::Compiling, Some(0))
        ));
        assert!(!JudgeStatusCache::accepts_update(
            &judging,
            &status(2, JudgeStatus::Judging, Some(3))
        ));
        assert!(!JudgeStatusCache::accepts_update(
            &judging,
            &status(2, JudgeStatus::Judging, Some(4))
        ));
        assert!(JudgeStatusCache::accepts_update(
            &judging,
            &status(2, JudgeStatus::Judging, Some(5))
        ));
        assert!(!JudgeStatusCache::accepts_update(
            &judging,
            &status(2, JudgeStatus::Judging, None)
        ));
        assert!(JudgeStatusCache::accepts_update(
            &status(2, JudgeStatus::Judging, None),
            &status(2, JudgeStatus::Judging, Some(5))
        ));
        assert!(!JudgeStatusCache::accepts_update(
            &status(2, JudgeStatus::Judging, None),
            &status(2, JudgeStatus::Judging, None)
        ));
        assert!(JudgeStatusCache::accepts_update(
            &judging,
            &status(2, JudgeStatus::Accepted, Some(0))
        ));
        let pending = status(4, JudgeStatus::Pending, Some(0));
        assert!(!JudgeStatusCache::accepts_update(
            &pending,
            &status(4, JudgeStatus::Pending, Some(0))
        ));
        assert!(JudgeStatusCache::accepts_update(
            &pending,
            &status(4, JudgeStatus::Compiling, Some(0))
        ));
        let compiling = status(4, JudgeStatus::Compiling, Some(0));
        assert!(!JudgeStatusCache::accepts_update(
            &compiling,
            &status(4, JudgeStatus::Compiling, Some(0))
        ));
        let terminal = status(4, JudgeStatus::Accepted, Some(0));
        assert!(!JudgeStatusCache::accepts_update(
            &terminal,
            &status(4, JudgeStatus::TimeLimitExceeded, Some(0))
        ));
        assert!(!JudgeStatusCache::accepts_update(
            &terminal,
            &status(4, JudgeStatus::Judging, Some(10))
        ));
    }

    #[test]
    fn state_ranks_match_judge_lifecycle() {
        assert_eq!(JudgeStatusCache::state_rank(JudgeStatus::Pending), 1);
        assert_eq!(JudgeStatusCache::state_rank(JudgeStatus::Compiling), 2);
        assert_eq!(JudgeStatusCache::state_rank(JudgeStatus::Judging), 3);
        assert_eq!(JudgeStatusCache::state_rank(JudgeStatus::Accepted), 4);
    }

    #[test]
    fn corrupt_or_unknown_cached_status_falls_back_to_database() {
        let submission_id = SubmissionId(NonZeroI64::new(9).unwrap());
        let valid = serde_json::to_string(&status(3, JudgeStatus::Judging, Some(5))).unwrap();
        assert_eq!(
            decode_cached_judge_status(submission_id, &valid),
            Some(status(3, JudgeStatus::Judging, Some(5)))
        );
        assert!(decode_cached_judge_status(submission_id, "{broken").is_none());
        let unknown_status = valid.replace("\"status\":7", "\"status\":99");
        assert!(decode_cached_judge_status(submission_id, &unknown_status).is_none());
    }

    #[test]
    fn absent_zrank_is_distinct_from_first_position() {
        assert_eq!(queue_ahead_from_zrank(None).unwrap(), None);
        assert_eq!(queue_ahead_from_zrank(Some(0)).unwrap(), Some(0));
        assert_eq!(queue_ahead_from_zrank(Some(3)).unwrap(), Some(3));
    }

    #[test]
    fn malformed_or_versionless_cached_json_is_replaceable() {
        assert_eq!(cached_version_from_json("{"), None);
        assert_eq!(cached_version_from_json("[]"), None);
        assert_eq!(cached_version_from_json("{}"), None);
        assert_eq!(
            cached_version_from_json(r#"{"submission_judge_version":null}"#),
            None
        );
        assert_eq!(
            cached_version_from_json(r#"{"submission_judge_version":"bad"}"#),
            None
        );
        assert_eq!(
            cached_version_from_json(r#"{"submission_judge_version":2}"#),
            Some(2.0)
        );
    }
}
