use super::{
    locked::{local_envelope, unavailable, unwrap_loaded, CacheEnvelope},
    locked_window::{CacheLifetime, CacheWindow},
    metrics::CacheCounter,
    CacheClient,
};
use crate::{
    config::CacheConfig,
    db::{begin_read_snapshot, load_cache_epochs, PgPool},
};
use rhenium_core::{AppError, AppResult, ErrorCode};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use sqlx::PgConnection;
use std::{future::Future, ops::ControlFlow};

const DRIFT_LOAD_ATTEMPT: u8 = 3;
const LAST_ATTEMPT: u8 = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheLoadSpec<'a> {
    pub tag: &'a str,
    pub epoch_tuple: &'a str,
    pub ttl_ms: u64,
    pub valid_until_ms: Option<i64>,
    pub negative_ttl_secs: u64,
    pub not_found: (ErrorCode, &'a str),
    pub fail_closed: bool,
    pub(super) requires_valid_until: bool,
    pub(super) windowed: bool,
    pub config: CacheConfig,
}

impl<'a> CacheLoadSpec<'a> {
    pub fn new(
        tag: &'a str,
        epoch_tuple: &'a str,
        ttl_ms: u64,
        not_found: (ErrorCode, &'a str),
        config: CacheConfig,
    ) -> Self {
        Self {
            tag,
            epoch_tuple,
            ttl_ms,
            valid_until_ms: None,
            negative_ttl_secs: config.negative_ttl_secs,
            not_found,
            fail_closed: false,
            requires_valid_until: false,
            windowed: false,
            config,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[cfg_attr(test, derive(Debug, PartialEq))]
pub(super) enum CacheLoad<T> {
    Envelope(CacheEnvelope<T>),
    BoundaryElapsed,
    EpochChanged {
        epochs: Vec<i64>,
        value: EpochDriftValue<T>,
    },
}

#[derive(Serialize, Deserialize)]
#[cfg_attr(test, derive(Debug, PartialEq))]
pub(super) enum EpochDriftValue<T> {
    Skipped,
    Loaded(Option<T>),
}

fn after_epoch_drift<T>(
    attempt: u8,
    epochs: Vec<i64>,
    value: EpochDriftValue<T>,
    not_found: (ErrorCode, &str),
) -> ControlFlow<AppResult<T>, Vec<i64>> {
    match value {
        EpochDriftValue::Loaded(value) if attempt >= DRIFT_LOAD_ATTEMPT => {
            ControlFlow::Break(value.ok_or_else(|| AppError::biz(not_found.0, not_found.1)))
        }
        EpochDriftValue::Skipped if attempt == LAST_ATTEMPT => {
            ControlFlow::Break(Err(unavailable()))
        }
        // A follower's attempt can be ahead of the leader's. Retry on the observed key.
        _ => ControlFlow::Continue(epochs),
    }
}

impl CacheClient {
    pub async fn load_authoritative_epochs(
        &self,
        pool: &PgPool,
        cache_tag: &str,
        requested: &[(&str, i64)],
    ) -> AppResult<Vec<i64>> {
        self.metrics
            .count(CacheCounter::AuthoritativeEpochQuery, cache_tag);
        load_cache_epochs(pool, requested).await
    }

    /// The lock is chosen using a narrow pre-read. Its loader reads epochs and facts on
    /// one snapshot, so only facts matching the lock's generation can be published.
    pub async fn get_or_load_versioned<T, F>(
        &self,
        pool: &PgPool,
        requested: &[(&str, i64)],
        tag_prefix: &str,
        ttl_ms: u64,
        not_found: (ErrorCode, &str),
        loader: F,
    ) -> AppResult<T>
    where
        T: Serialize + DeserializeOwned,
        F: for<'c> Fn(
            &'c mut PgConnection,
        )
            -> std::pin::Pin<Box<dyn Future<Output = AppResult<Option<T>>> + Send + 'c>>,
    {
        self.load_versioned(
            pool,
            requested,
            tag_prefix,
            CacheLifetime::Fixed(ttl_ms),
            not_found,
            loader,
        )
        .await
        .map(|(value, _)| value)
    }

    /// Like the versioned loader, with an absolute window starting at snapshot commit.
    /// A v2 bypass or an unpublished epoch-drift fallback has no shared window.
    pub async fn get_or_load_versioned_windowed<T, F>(
        &self,
        pool: &PgPool,
        requested: &[(&str, i64)],
        tag_prefix: &str,
        ttl_ms: u64,
        not_found: (ErrorCode, &str),
        loader: F,
    ) -> AppResult<(T, Option<CacheWindow>)>
    where
        T: Serialize + DeserializeOwned,
        F: for<'c> Fn(
            &'c mut PgConnection,
        )
            -> std::pin::Pin<Box<dyn Future<Output = AppResult<Option<T>>> + Send + 'c>>,
    {
        self.load_versioned(
            pool,
            requested,
            tag_prefix,
            CacheLifetime::Windowed(ttl_ms),
            not_found,
            loader,
        )
        .await
    }

    async fn load_versioned<T, F>(
        &self,
        pool: &PgPool,
        requested: &[(&str, i64)],
        tag_prefix: &str,
        lifetime: CacheLifetime,
        not_found: (ErrorCode, &str),
        loader: F,
    ) -> AppResult<(T, Option<CacheWindow>)>
    where
        T: Serialize + DeserializeOwned,
        F: for<'c> Fn(
            &'c mut PgConnection,
        )
            -> std::pin::Pin<Box<dyn Future<Output = AppResult<Option<T>>> + Send + 'c>>,
    {
        let config = self.cache_config();
        let enabled = config.v2_read_enabled;
        let windowed = enabled && matches!(lifetime, CacheLifetime::Windowed(_));
        let mut expected = if enabled {
            self.load_authoritative_epochs(pool, tag_prefix, requested)
                .await?
        } else {
            Vec::new()
        };
        let mut wait_deadline = None;
        for attempt in 1..=LAST_ATTEMPT {
            let tuple = epoch_tuple(&expected);
            // Earlier families already use underscore-delimited tag prefixes.
            let separator = if tag_prefix.ends_with(':') { "" } else { "_" };
            let tag = format!("{tag_prefix}{separator}{tuple}");
            let mut spec = CacheLoadSpec::new(&tag, &tuple, lifetime.ttl_ms(), not_found, config);
            spec.windowed = windowed;
            if separator.is_empty() {
                spec.negative_ttl_secs = spec.negative_ttl_secs.min(30);
            }
            let loaded = self
                .get_or_load_checked(&spec, &mut wait_deadline, async {
                    let mut tx = begin_read_snapshot(pool).await?;
                    let observed = if enabled {
                        self.metrics
                            .count(CacheCounter::AuthoritativeEpochQuery, &tag);
                        load_cache_epochs(&mut *tx, requested).await?
                    } else {
                        Vec::new()
                    };
                    if observed != expected && attempt < DRIFT_LOAD_ATTEMPT {
                        tx.commit().await.map_err(AppError::internal)?;
                        return Ok(CacheLoad::EpochChanged {
                            epochs: observed,
                            value: EpochDriftValue::Skipped,
                        });
                    }
                    self.metrics.count(CacheCounter::BusinessLoaderCall, &tag);
                    let value = loader(&mut tx).await?;
                    tx.commit().await.map_err(AppError::internal)?;
                    if observed == expected {
                        Ok(CacheLoad::Envelope(local_envelope(&spec, value)))
                    } else {
                        Ok(CacheLoad::EpochChanged {
                            epochs: observed,
                            value: EpochDriftValue::Loaded(value),
                        })
                    }
                })
                .await?;
            match loaded {
                CacheLoad::Envelope(envelope) => {
                    let window = CacheWindow::from_envelope(&envelope);
                    return unwrap_loaded(envelope, not_found).map(|value| (value, window));
                }
                CacheLoad::BoundaryElapsed if windowed && attempt < LAST_ATTEMPT => continue,
                CacheLoad::BoundaryElapsed => return Err(unavailable()),
                CacheLoad::EpochChanged { epochs, value } => {
                    match after_epoch_drift(attempt, epochs, value, not_found) {
                        ControlFlow::Break(result) => return result.map(|value| (value, None)),
                        ControlFlow::Continue(epochs) => expected = epochs,
                    }
                }
            }
        }
        Err(AppError::internal("cache epoch attempts exhausted"))
    }

    /// Returns no projection on version drift. The caller then reads under its write lock.
    pub async fn get_or_load_judge_version<T, F>(
        &self,
        pool: &PgPool,
        family: super::SharedCacheFamily,
        problem: rhenium_core::ProblemId,
        expected: i64,
        loader: F,
    ) -> AppResult<Option<T>>
    where
        T: Serialize + DeserializeOwned,
        F: for<'c> FnOnce(
            &'c mut PgConnection,
        )
            -> std::pin::Pin<Box<dyn Future<Output = AppResult<T>> + Send + 'c>>,
    {
        let config = self.cache_config();
        if !config.v2_read_enabled {
            return Ok(None);
        }
        let tuple = format!("jv{expected}");
        let tag = format!("{}:{problem}:{tuple}", family.tag_prefix());
        let spec = CacheLoadSpec::new(
            &tag,
            &tuple,
            1_800_000,
            (ErrorCode::ProblemNotFound, "题目不存在"),
            config,
        );
        let load = self
            .get_or_load_checked(&spec, &mut None, async {
                let mut tx = begin_read_snapshot(pool).await?;
                self.metrics
                    .count(CacheCounter::AuthoritativeEpochQuery, &tag);
                let observed: Option<i64> =
                    sqlx::query_scalar("SELECT judge_version FROM problem WHERE id=$1")
                        .bind(problem)
                        .fetch_optional(&mut *tx)
                        .await
                        .map_err(AppError::internal)?;
                if observed != Some(expected) {
                    tx.commit().await.map_err(AppError::internal)?;
                    return Ok(CacheLoad::EpochChanged {
                        epochs: observed.into_iter().collect(),
                        value: EpochDriftValue::Skipped,
                    });
                }
                self.metrics.count(CacheCounter::BusinessLoaderCall, &tag);
                let value = loader(&mut tx).await?;
                tx.commit().await.map_err(AppError::internal)?;
                Ok(CacheLoad::Envelope(local_envelope(&spec, Some(value))))
            })
            .await?;
        match load {
            CacheLoad::Envelope(envelope) => unwrap_loaded(envelope, spec.not_found).map(Some),
            CacheLoad::EpochChanged { .. } => Ok(None),
            CacheLoad::BoundaryElapsed => Err(unavailable()),
        }
    }
}

pub(super) fn epoch_tuple(epochs: &[i64]) -> String {
    let mut tuple = String::from("e");
    for (index, epoch) in epochs.iter().enumerate() {
        if index != 0 {
            tuple.push('_');
        }
        tuple.push_str(&epoch.to_string());
    }
    tuple
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_epoch_drift_preserves_all_three_wire_states() {
        for value in [
            EpochDriftValue::Skipped,
            EpochDriftValue::Loaded(None),
            EpochDriftValue::Loaded(Some(42)),
        ] {
            let shared = CacheLoad::EpochChanged {
                epochs: vec![2],
                value,
            };
            let json = serde_json::to_string(&shared).unwrap();
            assert_eq!(
                serde_json::from_str::<CacheLoad<i32>>(&json).unwrap(),
                shared
            );
        }
    }

    #[test]
    fn early_epoch_drift_and_third_round_skips_retry_with_the_observed_epochs() {
        let not_found = (ErrorCode::UserNotFound, "missing user");
        for attempt in [1, 2] {
            for value in [EpochDriftValue::Skipped, EpochDriftValue::Loaded(Some(42))] {
                assert!(matches!(
                    after_epoch_drift(attempt, vec![7], value, not_found),
                    ControlFlow::Continue(epochs) if epochs == [7]
                ));
            }
        }
        assert!(matches!(
            after_epoch_drift(3, vec![8], EpochDriftValue::<i32>::Skipped, not_found),
            ControlFlow::Continue(epochs) if epochs == [8]
        ));
    }

    #[test]
    fn late_epoch_drift_returns_the_loaded_value_or_the_original_not_found() {
        let not_found = (ErrorCode::UserNotFound, "missing user");
        for attempt in [3, 4] {
            assert!(matches!(
                after_epoch_drift(
                    attempt,
                    vec![9],
                    EpochDriftValue::Loaded(Some(42)),
                    not_found
                ),
                ControlFlow::Break(Ok(42))
            ));
            assert!(matches!(
                after_epoch_drift(attempt, vec![9], EpochDriftValue::<i32>::Loaded(None), not_found),
                ControlFlow::Break(Err(AppError::Business { code, message, details: None }))
                    if code == not_found.0 && code.default_http_status().as_u16() == 404
                        && message == not_found.1
            ));
        }
    }

    #[test]
    fn fourth_round_skip_ends_with_service_unavailable() {
        assert!(matches!(
            after_epoch_drift(
                4,
                vec![10],
                EpochDriftValue::<i32>::Skipped,
                (ErrorCode::UserNotFound, "missing user"),
            ),
            ControlFlow::Break(Err(AppError::Business {
                code: ErrorCode::ServiceUnavailable,
                ..
            }))
        ));
    }
}
