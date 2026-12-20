pub(super) use super::locked_window::local_envelope;
use super::{keys::RedisKey, metrics::CacheCounter, CacheClient, CacheMetrics};
use super::{
    locked_versioned::{CacheLoad, CacheLoadSpec},
    singleflight::FlightWait,
};
use redis::{AsyncCommands, Script};
use rhenium_core::{AppError, AppResult, ErrorCode};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{
    future::Future,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const LOCK_FAILURE_REASON: &str = "Redis command or reply failed";
const PUBLISH: &str = "if redis.call('GET', KEYS[1]) ~= ARGV[1] then return 0 end; redis.call('SET', KEYS[2], ARGV[2], 'PX', tonumber(ARGV[3])); redis.call('DEL', KEYS[1]); return 1";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheEnvelope<T> {
    pub schema_ver: u16,
    pub epoch_tuple: String,
    pub published_at_ms: i64,
    pub valid_until_ms: Option<i64>,
    pub entry: CacheEntry<T>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum CacheEntry<T> {
    Found(T),
    NotFound,
}

impl CacheEnvelope<serde_json::Value> {
    pub(super) fn decode<T: DeserializeOwned>(
        raw: &str,
        spec: &CacheLoadSpec<'_>,
    ) -> Option<CacheEnvelope<T>> {
        let envelope = serde_json::from_str::<CacheEnvelope<serde_json::Value>>(raw).ok()?;
        if envelope.schema_ver != 1
            || envelope.epoch_tuple != spec.epoch_tuple
            || (spec.requires_valid_until && !super::locked_authz::bounded(&envelope, spec))
            || (spec.windowed
                && envelope.valid_until_ms != Some(spec.window_deadline(envelope.published_at_ms)))
            || envelope
                .valid_until_ms
                .is_some_and(|until| now_ms() >= until)
        {
            return None;
        }
        let entry = match envelope.entry {
            CacheEntry::Found(value) => CacheEntry::Found(serde_json::from_value(value).ok()?),
            CacheEntry::NotFound => CacheEntry::NotFound,
        };
        Some(CacheEnvelope {
            schema_ver: 1,
            epoch_tuple: envelope.epoch_tuple,
            published_at_ms: envelope.published_at_ms,
            valid_until_ms: envelope.valid_until_ms,
            entry,
        })
    }
}

struct ReleaseOnDrop<'a> {
    cache: &'a CacheClient,
    cache_tag: &'a str,
    lease: Option<super::LockLease>,
    heartbeat: Option<tokio::task::JoinHandle<()>>,
}

impl ReleaseOnDrop<'_> {
    async fn release(&mut self) {
        if let Some(lease) = &self.lease {
            self.cache
                .release_lock_best_effort(lease, self.cache_tag)
                .await;
            self.lease = None;
        }
    }

    async fn release_checked(&mut self, fail_closed: bool) -> AppResult<()> {
        if fail_closed {
            if let Some(lease) = self.lease.take() {
                self.cache.release_lock(&lease).await.map_err(|_| {
                    self.cache.metrics.record_redis_error(
                        self.cache_tag,
                        "release",
                        LOCK_FAILURE_REASON,
                    );
                    unavailable()
                })?;
            }
        } else {
            self.release().await;
        }
        Ok(())
    }
}

impl Drop for ReleaseOnDrop<'_> {
    fn drop(&mut self) {
        if let Some(heartbeat) = self.heartbeat.take() {
            heartbeat.abort();
        }
        if let Some(lease) = self.lease.take() {
            let cache = self.cache.clone();
            let cache_tag = self.cache_tag.to_owned();
            tokio::spawn(async move {
                cache.release_lock_best_effort(&lease, &cache_tag).await;
            });
        }
    }
}

impl CacheClient {
    async fn release_lock_best_effort(&self, lease: &super::LockLease, cache_tag: &str) {
        if self.release_lock(lease).await.is_err() {
            self.metrics
                .record_redis_error(cache_tag, "release", LOCK_FAILURE_REASON);
        }
    }

    pub(super) async fn publish_locked_payload(
        &self,
        lease: &super::LockLease,
        data_key: &str,
        payload: &str,
        ttl_ms: u64,
    ) -> redis::RedisResult<i64> {
        Script::new(PUBLISH)
            .key(lease.key())
            .key(data_key)
            .arg(lease.token())
            .arg(payload)
            .arg(ttl_ms)
            .invoke_async(&mut self.redis_conn())
            .await
    }

    pub async fn get_or_load_locked<T, F, Fut>(
        &self,
        spec: CacheLoadSpec<'_>,
        loader: F,
    ) -> AppResult<T>
    where
        T: Serialize + DeserializeOwned,
        F: FnOnce() -> Fut,
        Fut: Future<Output = AppResult<Option<T>>>,
    {
        let loaded = self
            .get_or_load_checked(&spec, &mut None, async {
                self.metrics
                    .count(CacheCounter::BusinessLoaderCall, spec.tag);
                Ok(CacheLoad::Envelope(local_envelope(&spec, loader().await?)))
            })
            .await?;
        match loaded {
            CacheLoad::Envelope(envelope) => unwrap_loaded(envelope, spec.not_found),
            CacheLoad::BoundaryElapsed => Err(unavailable()),
            CacheLoad::EpochChanged { .. } => Err(AppError::internal(
                "unversioned cache loader changed epochs",
            )),
        }
    }

    pub(super) async fn get_or_load_checked<T>(
        &self,
        spec: &CacheLoadSpec<'_>,
        wait_deadline: &mut Option<tokio::time::Instant>,
        loader: impl Future<Output = AppResult<CacheLoad<T>>>,
    ) -> AppResult<CacheLoad<T>>
    where
        T: Serialize + DeserializeOwned,
    {
        spec.config.validate()?;
        if spec.config.v2_read_enabled && !valid_tag(spec.tag) {
            return Err(AppError::internal("invalid cache v2 tag"));
        }
        if !spec.config.v2_read_enabled {
            return self.run_loader(spec, loader).await;
        }

        let data_key = RedisKey::CacheV2Data(spec.tag).as_key();
        let redis_available = match self.read_envelope::<T>(&data_key, spec, "read").await {
            Ok(Some(value)) => {
                self.metrics.count(CacheCounter::Hit, spec.tag);
                return Ok(CacheLoad::Envelope(value));
            }
            Ok(None) => {
                self.metrics.count(CacheCounter::Miss, spec.tag);
                true
            }
            Err(error) if spec.fail_closed => return Err(error),
            Err(_) => false,
        };

        let wait = FlightWait {
            deadline: *wait_deadline.get_or_insert_with(|| {
                tokio::time::Instant::now() + Duration::from_millis(spec.config.lock_wait_budget_ms)
            }),
            tag: spec.tag,
            metrics: &self.metrics,
        };
        let flight_key = format!("{redis_available}:{}:{}", spec.tag, spec.epoch_tuple);
        let requested_at_ms = now_ms();
        let result = self
            .singleflight
            .run(flight_key, &wait, async {
                let loaded = if redis_available {
                    self.load_as_leader_or_follower(spec, data_key, &wait, loader)
                        .await?
                } else {
                    self.run_loader(spec, loader).await?
                };
                serde_json::to_string(&loaded).map_err(AppError::internal)
            })
            .await?;
        let loaded: CacheLoad<T> = serde_json::from_str(&result).map_err(|_| unavailable())?;
        // A windowed load can serve its current callers even if publishing took too long.
        // A new caller joining that flight after expiry must retry; fixed boundaries still fail closed.
        if matches!(&loaded, CacheLoad::Envelope(value) if value.valid_until_ms.is_some_and(
            |until| (if spec.windowed { requested_at_ms } else { now_ms() }) >= until
        )) {
            return Ok(CacheLoad::BoundaryElapsed);
        }
        Ok(loaded)
    }

    async fn read_envelope<T: DeserializeOwned>(
        &self,
        key: &str,
        spec: &CacheLoadSpec<'_>,
        op: &str,
    ) -> AppResult<Option<CacheEnvelope<T>>> {
        let raw: Option<String> = self
            .redis_conn()
            .get(key)
            .await
            .map_err(|error| redis_unavailable(&self.metrics, spec.tag, op, &error))?;
        Ok(raw.and_then(|raw| {
            let decoded = CacheEnvelope::decode(&raw, spec);
            if decoded.is_none() {
                tracing::warn!(
                    cache_tag = spec.tag,
                    "Ignoring corrupt, expired, or old cache envelope"
                );
            }
            decoded
        }))
    }

    async fn run_loader<T>(
        &self,
        spec: &CacheLoadSpec<'_>,
        loader: impl Future<Output = AppResult<CacheLoad<T>>>,
    ) -> AppResult<CacheLoad<T>> {
        let deadline = Duration::from_millis(spec.config.loader_deadline_ms);
        tokio::time::timeout(deadline, loader)
            .await
            .map_err(|_| unavailable())?
    }

    async fn load_as_leader_or_follower<T>(
        &self,
        spec: &CacheLoadSpec<'_>,
        data_key: String,
        wait: &FlightWait<'_>,
        loader: impl Future<Output = AppResult<CacheLoad<T>>>,
    ) -> AppResult<CacheLoad<T>>
    where
        T: Serialize + DeserializeOwned,
    {
        let lease_ttl = Duration::from_millis(spec.config.lock_lease_ms);
        let deadline = wait.deadline;
        let lock_timeout = || wait.timed_out();
        let mut backoff = 25;
        let lease = loop {
            if tokio::time::Instant::now() >= deadline {
                return Err(lock_timeout());
            }
            let acquired = tokio::time::timeout_at(
                deadline,
                self.acquire_lock(RedisKey::CacheV2Lock(spec.tag), lease_ttl),
            )
            .await
            .map_err(|_| lock_timeout())?;
            match acquired {
                Ok(Some(lease)) => break lease,
                Ok(None) => {
                    wait.waiting();
                    let cached = tokio::time::timeout_at(
                        deadline,
                        self.read_envelope::<T>(&data_key, spec, "follower_read"),
                    )
                    .await
                    .map_err(|_| lock_timeout())?;
                    match cached {
                        Ok(Some(value)) => return Ok(CacheLoad::Envelope(value)),
                        Ok(None) => {}
                        Err(error) if spec.fail_closed => return Err(error),
                        Err(_) => return self.run_loader(spec, loader).await,
                    }
                    let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
                    tokio::time::sleep(
                        Duration::from_millis(backoff + rand::random::<u64>() % 25).min(remaining),
                    )
                    .await;
                    backoff = (backoff * 2).min(100);
                }
                Err(_) => {
                    self.metrics
                        .record_redis_error(spec.tag, "acquire", LOCK_FAILURE_REASON);
                    if spec.fail_closed {
                        return Err(unavailable());
                    }
                    return self.run_loader(spec, loader).await;
                }
            }
        };
        let mut release = ReleaseOnDrop {
            cache: self,
            cache_tag: spec.tag,
            lease: Some(lease.clone()),
            heartbeat: None,
        };
        match self
            .read_envelope::<T>(&data_key, spec, "leader_read")
            .await
        {
            Ok(Some(value)) => {
                release.release_checked(spec.fail_closed).await?;
                return Ok(CacheLoad::Envelope(value));
            }
            Ok(None) => {}
            Err(error) => {
                release.release().await;
                if spec.fail_closed {
                    return Err(error);
                }
                return self.run_loader(spec, loader).await;
            }
        }

        let lost = std::sync::Arc::new(AtomicBool::new(false));
        let heartbeat_cache = self.clone();
        let heartbeat_lease = lease.clone();
        let heartbeat_lost = std::sync::Arc::clone(&lost);
        let renew_every = Duration::from_millis(spec.config.lock_renew_interval_ms);
        let heartbeat_tag = spec.tag.to_owned();
        let heartbeat = tokio::spawn(async move {
            loop {
                tokio::time::sleep(renew_every).await;
                match heartbeat_cache
                    .renew_lock(&heartbeat_lease, lease_ttl)
                    .await
                {
                    Ok(true) => continue,
                    Ok(false) => {}
                    Err(_) => heartbeat_cache.metrics.record_redis_error(
                        &heartbeat_tag,
                        "renew",
                        LOCK_FAILURE_REASON,
                    ),
                }
                heartbeat_lost.store(true, Ordering::SeqCst);
                heartbeat_cache
                    .metrics
                    .count(CacheCounter::RenewFailure, &heartbeat_tag);
                return;
            }
        });
        release.heartbeat = Some(heartbeat);
        let loaded = self.run_loader(spec, loader).await;
        if let Some(heartbeat) = release.heartbeat.take() {
            heartbeat.abort();
        }
        let lease_lost = lost.load(Ordering::SeqCst);
        if lease_lost {
            release.lease = None;
            if spec.fail_closed {
                return Err(unavailable());
            }
        }
        let envelope = match loaded {
            Ok(CacheLoad::Envelope(envelope)) => envelope,
            Ok(changed @ (CacheLoad::EpochChanged { .. } | CacheLoad::BoundaryElapsed)) => {
                release.release_checked(spec.fail_closed).await?;
                return Ok(changed);
            }
            Err(error) => {
                release.release().await;
                return Err(error);
            }
        };
        if lease_lost && !spec.windowed {
            return self.read_after_lease_loss(spec, &data_key).await;
        }
        let payload = serde_json::to_string(&envelope).map_err(AppError::internal)?;
        let remaining = envelope
            .valid_until_ms
            .map(|until| until.saturating_sub(now_ms()));
        if remaining.is_some_and(|millis| millis <= 0) {
            release.release_checked(spec.fail_closed).await?;
            return Ok(if spec.windowed {
                CacheLoad::Envelope(envelope)
            } else {
                CacheLoad::BoundaryElapsed
            });
        }
        if lease_lost {
            return self.read_after_lease_loss(spec, &data_key).await;
        }
        let ttl = remaining
            .map(|millis| spec.ttl_ms.min(millis as u64))
            .unwrap_or(spec.ttl_ms);
        let ttl = if matches!(envelope.entry, CacheEntry::NotFound) {
            ttl.min(spec.negative_ttl_secs.saturating_mul(1_000))
        } else {
            ttl
        };
        if ttl == 0 {
            release.release().await;
            return Ok(CacheLoad::Envelope(envelope));
        }
        let published = self
            .publish_locked_payload(&lease, &data_key, &payload, ttl)
            .await;
        let published = match published {
            Ok(published) => published,
            Err(error) => {
                let error = redis_unavailable(&self.metrics, spec.tag, "publish", &error);
                if spec.fail_closed {
                    return Err(error);
                }
                return Ok(CacheLoad::Envelope(envelope));
            }
        };
        release.lease = None;
        if published == 0 {
            return self.read_after_lease_loss(spec, &data_key).await;
        }
        Ok(CacheLoad::Envelope(envelope))
    }

    async fn read_after_lease_loss<T: DeserializeOwned>(
        &self,
        spec: &CacheLoadSpec<'_>,
        data_key: &str,
    ) -> AppResult<CacheLoad<T>> {
        self.metrics
            .count(CacheCounter::StalePublishRejection, spec.tag);
        self.read_envelope(data_key, spec, "read_after_lease_loss")
            .await?
            .map(CacheLoad::Envelope)
            .ok_or_else(unavailable)
    }
}

pub(super) fn unwrap_loaded<T>(
    envelope: CacheEnvelope<T>,
    not_found: (ErrorCode, &str),
) -> AppResult<T> {
    match envelope.entry {
        CacheEntry::Found(value) => Ok(value),
        CacheEntry::NotFound => Err(AppError::biz(not_found.0, not_found.1)),
    }
}

fn valid_tag(tag: &str) -> bool {
    !tag.is_empty()
        && tag.len() <= 200
        && tag
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_:-.".contains(&byte))
}

pub(super) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis().min(i64::MAX as u128) as i64)
        .unwrap_or_default()
}

pub(super) fn unavailable() -> AppError {
    AppError::biz(
        ErrorCode::ServiceUnavailable,
        "cache service temporarily unavailable",
    )
}
pub(super) fn redis_unavailable(
    metrics: &CacheMetrics,
    cache_tag: &str,
    op: &str,
    error: &redis::RedisError,
) -> AppError {
    metrics.record_redis_error(cache_tag, op, error.category());
    unavailable()
}
