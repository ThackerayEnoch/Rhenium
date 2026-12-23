use std::{collections::HashMap, time::Duration};

use redis::{AsyncCommands, Script};
use rhenium_core::{AppError, AppResult, JudgeStatus, SubmissionId};
use serde::Serialize;

use super::{CacheClient, RedisKey};

/// Bounded judge progress metadata. Source code and diagnostics are intentionally absent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct JudgeStatusCache {
    pub submit_id: SubmissionId,
    pub submission_judge_version: i64,
    pub status: JudgeStatus,
    #[serde(default)]
    pub completed_cases: Option<i32>,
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
            || self
                .completed_cases
                .zip(self.total_cases)
                .is_some_and(|(completed, total)| completed > total)
            || self
                .passed_cases
                .zip(self.completed_cases)
                .is_some_and(|(passed, completed)| passed > completed)
            || self.completed_cases.is_some_and(|value| value < 0)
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
    pub(super) fn accepts_update(current: &Self, incoming: &Self) -> bool {
        Self::merge_update(current, incoming).is_some()
    }

    #[cfg(test)]
    pub(super) fn merge_update(current: &Self, incoming: &Self) -> Option<Self> {
        use std::cmp::Ordering;

        match incoming
            .submission_judge_version
            .cmp(&current.submission_judge_version)
        {
            Ordering::Greater => return Some(incoming.clone()),
            Ordering::Less => return None,
            Ordering::Equal => {}
        }
        if incoming.status != JudgeStatus::Judging || current.status != JudgeStatus::Judging {
            return (Self::state_rank(incoming.status) > Self::state_rank(current.status))
                .then(|| incoming.clone());
        }
        let current_passed = current.passed_cases;
        let incoming_passed = incoming.passed_cases;
        if incoming_passed < current_passed {
            return None;
        }
        if let Some(completed) = incoming.completed_cases {
            let lower_bound = current.completed_cases.or(current_passed);
            let advanced = match lower_bound {
                None => true,
                Some(bound) if completed == bound => {
                    current.completed_cases.is_none()
                        || current_passed
                            .zip(incoming_passed)
                            .is_some_and(|(old, new)| new > old)
                }
                Some(bound) => completed > bound,
            };
            return advanced.then(|| incoming.clone());
        }
        let passed = incoming_passed?;
        if let Some(completed) = current.completed_cases {
            if passed <= completed {
                return None;
            }
            let mut merged = incoming.clone();
            merged.completed_cases = Some(passed);
            return Some(merged);
        }
        (incoming_passed > current_passed).then(|| incoming.clone())
    }
}

pub(super) fn decode_cached_judge_status(
    submission_id: SubmissionId,
    raw: &str,
) -> Option<JudgeStatusCache> {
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
pub(super) fn cached_version_from_json(raw: &str) -> Option<f64> {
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

impl CacheClient {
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
            local function store(payload)
                if ARGV[3] == 'enqueue' then
                    redis.call('ZADD', KEYS[2], ARGV[4], ARGV[4])
                elseif ARGV[3] == 'remove' then
                    redis.call('ZREM', KEYS[2], ARGV[4])
                end
                redis.call('SET', key, payload or ARGV[1], 'EX', ttl)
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
                local version_delta = incoming_version - current_version
                if version_delta == 0 and math.abs(current_version) >= 9007199254740992 then
                    -- cjson stores numbers as doubles. Compare the exact integer tokens
                    -- when distinct versions could have rounded to the same value.
                    local function exact_version(json)
                        return json:match('"submission_judge_version"%s*:%s*(-?%d+)%s*[,}]')
                    end
                    local inc = exact_version(ARGV[1])
                    local cur = exact_version(current_json)
                    if inc and cur and inc ~= cur then
                        version_delta = #inc - #cur
                        if version_delta == 0 then version_delta = inc > cur and 1 or -1 end
                        if current_version < 0 then version_delta = -version_delta end
                    end
                end
                local accepted = version_delta > 0
                if version_delta == 0 then
                    accepted = rank(incoming.status) > rank(current.status)
                    if incoming.status == 7 and current.status == 7 then
                        local function count(value)
                            if value == nil or value == cjson.null then return nil end
                            return tonumber(value)
                        end
                        local cur_c = count(current.completed_cases)
                        local cur_p = count(current.passed_cases)
                        local inc_c = count(incoming.completed_cases)
                        local inc_p = count(incoming.passed_cases)
                        if cur_p and (not inc_p or inc_p < cur_p) then return 0 end
                        local cur_lb = cur_c or cur_p
                        if inc_c then
                            accepted = not cur_lb or inc_c > cur_lb or
                                (inc_c == cur_lb and
                                    (not cur_c or (cur_p and inc_p and inc_p > cur_p)))
                        elseif not inc_p then
                            return 0
                        elseif cur_c then
                            if inc_p <= cur_c then return 0 end
                            -- Preserve the original JSON spelling of 64-bit submission IDs.
                            local merged = ARGV[1]:gsub('"completed_cases":null',
                                '"completed_cases":' .. inc_p, 1)
                            return store(merged)
                        else
                            accepted = not cur_p or inc_p > cur_p
                        end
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
        let mut conn = self.redis_conn();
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
        let mut conn = self.redis_conn();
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
        let mut conn = self.redis_conn();
        let mut command = redis::cmd("MGET");
        command.arg(&keys);
        let raw: Vec<Option<String>> =
            tokio::time::timeout(Duration::from_secs(3), command.query_async(&mut conn))
                .await
                .map_err(AppError::internal)?
                .map_err(AppError::internal)?;
        decode_submission_statuses(ids, raw)
    }
}

#[cfg(test)]
mod batch_status_tests {
    use super::*;

    #[test]
    fn mismatched_mget_lengths_are_rejected() -> Result<(), Box<dyn std::error::Error>> {
        let ids = [SubmissionId::new(1).ok_or("invalid test submission ID")?];
        assert!(decode_submission_statuses(&ids, vec![]).is_err());
        assert!(decode_submission_statuses(&ids, vec![None, None]).is_err());
        assert!(decode_submission_statuses(&ids, vec![None])?.is_empty());
        Ok(())
    }
}
