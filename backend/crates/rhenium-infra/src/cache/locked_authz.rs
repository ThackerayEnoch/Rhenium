use super::locked::{local_envelope, now_ms, unavailable, unwrap_loaded};
use super::locked_versioned::{epoch_tuple, CacheLoad, EpochDriftValue};
use super::metrics::CacheCounter;
use super::{keys::authz_decision_tag, CacheClient, CacheLoadSpec};
use crate::{
    authz_read::{load_authz_projection, AuthEntryState, AuthzProjection, AuthzResource},
    db::{load_cache_epochs, PgPool},
};
use rhenium_core::{AppError, AppResult, ErrorCode, UserId};
use serde::{de::DeserializeOwned, Serialize};
use sqlx::PgConnection;
use std::{future::Future, pin::Pin};

pub struct AuthzCacheKey<'a> {
    pub policy: &'a str,
    pub user: UserId,
    pub resource: Option<AuthzResource>,
}

pub struct AuthzEvaluation<T> {
    pub decision: T,
    pub boundaries_ms: [Option<i64>; 3],
}

pub(super) fn bounded<T>(envelope: &super::CacheEnvelope<T>, spec: &CacheLoadSpec<'_>) -> bool {
    let max_ttl_ms = spec
        .config
        .authz_max_ttl_secs
        .min(900)
        .saturating_mul(1_000) as i64;
    envelope.valid_until_ms.is_some_and(|until| {
        until > envelope.published_at_ms
            && until <= envelope.published_at_ms.saturating_add(max_ttl_ms)
    })
}

fn key_epochs<'a>(key: &AuthzCacheKey<'_>, expected: &'a [i64]) -> AppResult<(&'a [i64], i64)> {
    let invalid = || authz_unavailable("authz_invalid_epochs");
    if let Some(resource) = key.resource {
        let (&phase, epochs) = expected.split_last().ok_or_else(invalid)?;
        // Every projection starts with the three account epochs and ends with
        // the submission existence marker before the phase bucket.
        let valid_length = match resource {
            AuthzResource::Issue(_) | AuthzResource::Problem(_) => epochs.len() == 6,
            AuthzResource::Contest(_) => epochs.len() == 7,
            AuthzResource::Submission(_) => matches!(epochs.len(), 4 | 5 | 8),
        };
        if !valid_length || !(-1..=2).contains(&phase) {
            return Err(invalid());
        }
        return Ok((epochs, phase));
    }
    if expected.len() != 3 {
        return Err(invalid());
    }
    if key.policy == "auth:active" {
        // Role writes advance user_session for affected users. Unrelated global
        // RBAC changes leave this user's account decision valid.
        return expected
            .get(..2)
            .map(|epochs| (epochs, -1))
            .ok_or_else(invalid);
    }
    Ok((expected, -1))
}

#[derive(Default)]
struct RetryBudget {
    epoch_drifts: u8,
    boundary_elapsed: bool,
}

impl RetryBudget {
    fn handle<T>(&mut self, outcome: CacheLoad<T>, now: i64) -> AppResult<Retry<T>> {
        match outcome {
            CacheLoad::Envelope(envelope)
                if envelope.valid_until_ms.is_some_and(|until| now < until) =>
            {
                Ok(Retry::Ready(envelope))
            }
            CacheLoad::Envelope(_) | CacheLoad::BoundaryElapsed if !self.boundary_elapsed => {
                self.boundary_elapsed = true;
                Ok(Retry::SameEpoch)
            }
            CacheLoad::EpochChanged {
                epochs,
                value: EpochDriftValue::Skipped,
            } if self.epoch_drifts < 2 => {
                self.epoch_drifts += 1;
                Ok(Retry::NewEpoch(epochs))
            }
            CacheLoad::Envelope(_) | CacheLoad::BoundaryElapsed => {
                Err(authz_unavailable("authz_boundary_elapsed"))
            }
            CacheLoad::EpochChanged { .. } => Err(authz_unavailable("authz_epoch_drift")),
        }
    }
}

enum Retry<T> {
    Ready(super::CacheEnvelope<T>),
    SameEpoch,
    NewEpoch(Vec<i64>),
}

fn valid_until(evaluated_at: i64, max_secs: u64, boundaries: impl IntoIterator<Item = i64>) -> i64 {
    let ceiling = evaluated_at.saturating_add((max_secs.min(900) * 1_000) as i64);
    boundaries
        .into_iter()
        .filter(|&boundary| boundary > evaluated_at)
        .fold(ceiling, i64::min)
}

/// Report a fixed operation label instead of a SQL or Redis error payload.
pub fn authz_unavailable(operation: &'static str) -> AppError {
    tracing::warn!(target: "rhenium_cache", operation, "Authoritative authorization unavailable");
    unavailable()
}

pub(crate) fn authz_db_error(operation: &'static str, error: &sqlx::Error) -> AppError {
    if matches!(error, sqlx::Error::PoolTimedOut) {
        tracing::warn!(target: "rhenium_cache", operation, pool_acquire_timeouts = 1);
    }
    authz_unavailable(operation)
}

impl CacheClient {
    pub fn record_authz_epoch_query(&self, policy: &str) {
        self.metrics
            .count(CacheCounter::AuthoritativeEpochQuery, policy);
    }

    /// The caller's narrow pre-read chooses the lock. Only epochs and decisions from
    /// the same PostgreSQL snapshot can populate it.
    pub async fn get_or_load_authz<T, F>(
        &self,
        pool: &PgPool,
        key: AuthzCacheKey<'_>,
        entry_epochs: Vec<i64>,
        evaluate: F,
    ) -> AppResult<(T, Vec<i64>)>
    where
        T: Serialize + DeserializeOwned,
        F: for<'c> Fn(
            &'c mut PgConnection,
            i64,
            &'c [i64],
            Option<&'c AuthzProjection>,
        )
            -> Pin<Box<dyn Future<Output = AppResult<AuthzEvaluation<T>>> + Send + 'c>>,
    {
        let config = self.cache_config();
        let mut expected = if let Some(resource) = key.resource {
            self.record_authz_epoch_query(key.policy);
            load_authz_projection(pool, key.user, resource)
                .await?
                .epoch_tuple(now_ms())
        } else {
            entry_epochs
        };
        let mut wait_deadline = None;
        let mut retries = RetryBudget::default();
        let counter = if key.resource.is_some() {
            CacheCounter::ResourceAuthzLoaderCall
        } else {
            CacheCounter::EntryAuthzLoaderCall
        };
        loop {
            if wait_deadline.is_some_and(|deadline| tokio::time::Instant::now() >= deadline) {
                return Err(authz_unavailable("authz_retry_deadline"));
            }
            let (epochs, phase) = key_epochs(&key, &expected)?;
            let tuple = epoch_tuple(epochs);
            let tag = authz_decision_tag(
                key.policy,
                key.user.get(),
                key.resource.map(AuthzResource::id),
                &tuple,
                phase,
            );
            let mut spec = CacheLoadSpec::new(
                &tag,
                &tuple,
                config.authz_max_ttl_secs * 1_000,
                (
                    ErrorCode::ServiceUnavailable,
                    "cache service temporarily unavailable",
                ),
                config,
            );
            spec.fail_closed = true;
            spec.requires_valid_until = true;
            let loaded = self
                .get_or_load_checked(&spec, &mut wait_deadline, async {
                    let mut tx = pool
                        .begin()
                        .await
                        .map_err(|error| authz_db_error("authz_begin_snapshot", &error))?;
                    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
                        .execute(&mut *tx)
                        .await
                        .map_err(|error| authz_db_error("authz_configure_snapshot", &error))?;
                    self.record_authz_epoch_query(&tag);
                    let evaluated_at;
                    let (observed, projection) = if let Some(resource) = key.resource {
                        let projection =
                            load_authz_projection(&mut *tx, key.user, resource).await?;
                        evaluated_at = now_ms();
                        (projection.epoch_tuple(evaluated_at), Some(projection))
                    } else {
                        let epochs = load_cache_epochs(&mut *tx, &AuthEntryState::scopes(key.user))
                            .await
                            .map_err(|_| authz_unavailable("authz_snapshot_epochs"))?;
                        evaluated_at = now_ms();
                        (epochs, None)
                    };
                    if observed != expected {
                        return Ok(CacheLoad::EpochChanged {
                            epochs: observed,
                            value: EpochDriftValue::Skipped,
                        });
                    }
                    self.metrics.count(counter, &tag);
                    let value = evaluate(&mut tx, evaluated_at, &observed, projection.as_ref())
                        .await
                        .map_err(|_| authz_unavailable("authz_evaluate"))?;
                    tx.commit()
                        .await
                        .map_err(|_| authz_unavailable("authz_snapshot_commit"))?;
                    let mut envelope = local_envelope(&spec, Some(value.decision));
                    let boundaries = projection
                        .as_ref()
                        .map_or(value.boundaries_ms, AuthzProjection::boundaries_ms);
                    envelope.valid_until_ms = Some(valid_until(
                        evaluated_at,
                        config.authz_max_ttl_secs,
                        boundaries.into_iter().flatten(),
                    ));
                    Ok(CacheLoad::Envelope(envelope))
                })
                .await?;
            match retries.handle(loaded, now_ms())? {
                Retry::Ready(envelope) => {
                    return unwrap_loaded(envelope, spec.not_found).map(|value| (value, expected));
                }
                Retry::SameEpoch => {}
                Retry::NewEpoch(epochs) => expected = epochs,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sixty_second_consumer_rejects_a_nine_hundred_second_envelope() {
        let mut spec = CacheLoadSpec::new(
            "authz:test:1:0:e0_0_0",
            "e0_0_0",
            60_000,
            (ErrorCode::ServiceUnavailable, "unused on hit"),
            crate::config::CacheConfig {
                authz_max_ttl_secs: 60,
                ..Default::default()
            },
        );
        spec.requires_valid_until = true;
        let mut envelope = local_envelope(&spec, Some(true));
        envelope.valid_until_ms = Some(envelope.published_at_ms + 900_000);
        let raw = serde_json::to_string(&envelope).unwrap();
        assert!(super::super::CacheEnvelope::decode::<bool>(&raw, &spec).is_none());
        envelope.valid_until_ms = Some(envelope.published_at_ms + 60_000);
        let raw = serde_json::to_string(&envelope).unwrap();
        assert!(super::super::CacheEnvelope::decode::<bool>(&raw, &spec).is_some());
    }

    #[test]
    fn malformed_epoch_lengths_fail_closed() {
        let user = UserId::new(1).unwrap();
        for policy in ["auth:active", "rbac:exact:monitor:view"] {
            let key = AuthzCacheKey {
                policy,
                user,
                resource: None,
            };
            for malformed in [&[][..], &[0, 0], &[0, 0, 0, 0]] {
                assert!(is_unavailable(key_epochs(&key, malformed)));
            }
            assert!(matches!(key_epochs(&key, &[2, 3, 4]), Ok((_, -1))));
        }
        let key = AuthzCacheKey {
            policy: "contest:content_read",
            user,
            resource: Some(AuthzResource::Contest(
                rhenium_core::ContestId::new(1).unwrap(),
            )),
        };
        assert!(is_unavailable(key_epochs(&key, &[])));
        assert!(is_unavailable(key_epochs(&key, &[0; 7])));
        assert!(matches!(key_epochs(&key, &[0; 8]), Ok((_, 0))));
    }

    #[test]
    fn decision_lifetime_has_a_hard_cap_and_uses_only_future_boundaries() {
        let evaluated_at = 50_000;
        assert_eq!(valid_until(evaluated_at, 899, []), 949_000);
        assert_eq!(valid_until(evaluated_at, 900, []), 950_000);
        assert_eq!(valid_until(evaluated_at, 901, []), 950_000);
        assert_eq!(
            valid_until(evaluated_at, 900, [21_000, 50_000, 130_000, 79_000]),
            79_000
        );
    }

    fn is_unavailable<T>(result: AppResult<T>) -> bool {
        matches!(
            result,
            Err(AppError::Business {
                code: ErrorCode::ServiceUnavailable,
                ..
            })
        )
    }

    #[test]
    fn the_third_epoch_mismatch_fails_closed() {
        let mut retries = RetryBudget::default();
        let skipped = |epoch| CacheLoad::<bool>::EpochChanged {
            epochs: vec![epoch],
            value: EpochDriftValue::Skipped,
        };
        assert!(
            matches!(retries.handle(skipped(2), 0), Ok(Retry::NewEpoch(epochs)) if epochs == [2])
        );
        assert!(
            matches!(retries.handle(skipped(3), 0), Ok(Retry::NewEpoch(epochs)) if epochs == [3])
        );
        assert!(is_unavailable(retries.handle(skipped(4), 0)));
    }

    #[test]
    fn lose_the_boundary_at_equality_then_retry_once() {
        let mut retries = RetryBudget::default();
        let allow = || {
            CacheLoad::Envelope(super::super::CacheEnvelope {
                schema_ver: 1,
                epoch_tuple: "e0".to_owned(),
                published_at_ms: 10,
                valid_until_ms: Some(20),
                entry: super::super::CacheEntry::Found(true),
            })
        };
        assert!(matches!(retries.handle(allow(), 19), Ok(Retry::Ready(_))));
        assert!(matches!(retries.handle(allow(), 20), Ok(Retry::SameEpoch)));
        assert!(is_unavailable(
            retries.handle(CacheLoad::<bool>::BoundaryElapsed, 20)
        ));
    }
}
