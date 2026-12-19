use crate::db::map_db_error;
use rhenium_core::AppResult;
use sqlx::{PgExecutor, Postgres, Transaction};

pub async fn bump_cache_epoch(
    tx: &mut Transaction<'_, Postgres>,
    scope: &str,
    entity_id: i64,
) -> AppResult<i64> {
    sqlx::query_scalar(
        "INSERT INTO cache_epoch (scope, entity_id) VALUES ($1, $2)
         ON CONFLICT (scope, entity_id) DO UPDATE
         SET version = cache_epoch.version + 1, updated_at = NOW()
         RETURNING version",
    )
    .bind(scope)
    .bind(entity_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(map_db_error)
}

pub async fn bump_cache_epochs_batch(
    tx: &mut Transaction<'_, Postgres>,
    scope: &str,
    entity_ids: &[i64],
) -> AppResult<Vec<(i64, i64)>> {
    if entity_ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut versions = sqlx::query_as(
        "INSERT INTO cache_epoch (scope, entity_id)
         SELECT DISTINCT $1::text, entity_id FROM UNNEST($2::bigint[]) AS input(entity_id)
         ORDER BY entity_id
         ON CONFLICT (scope, entity_id) DO UPDATE
         SET version = cache_epoch.version + 1, updated_at = NOW()
         RETURNING entity_id, version",
    )
    .bind(scope)
    .bind(entity_ids)
    .fetch_all(&mut **tx)
    .await
    .map_err(map_db_error)?;
    versions.sort_unstable();
    Ok(versions)
}

/// Versions are returned in request order. A missing PostgreSQL row has version zero.
pub async fn load_cache_epochs<'e>(
    executor: impl PgExecutor<'e>,
    requested: &[(&str, i64)],
) -> AppResult<Vec<i64>> {
    if requested.is_empty() {
        return Ok(Vec::new());
    }
    let (scopes, entity_ids): (Vec<_>, Vec<_>) = requested.iter().copied().unzip();
    sqlx::query_scalar(
        "SELECT COALESCE(epoch.version, 0)
         FROM UNNEST($1::text[], $2::bigint[]) WITH ORDINALITY AS input(scope, entity_id, ordinal)
         LEFT JOIN cache_epoch AS epoch USING (scope, entity_id)
         ORDER BY input.ordinal",
    )
    .bind(scopes)
    .bind(entity_ids)
    .fetch_all(executor)
    .await
    .map_err(map_db_error)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionRevocation {
    pub id: i64,
    pub user_id: i64,
    pub min_session_epoch: i64,
}

pub async fn due_session_revocations(
    pool: &crate::db::PgPool,
    limit: i64,
) -> AppResult<Vec<(SessionRevocation, i32)>> {
    let rows: Vec<(i64, i64, i64, i32)> = sqlx::query_as(
        "SELECT id, user_id, min_session_epoch, attempts
         FROM session_revocation_outbox
         WHERE next_retry_at <= NOW()
         ORDER BY next_retry_at ASC, id ASC LIMIT $1",
    )
    .bind(limit)
    .fetch_all(pool)
    .await
    .map_err(map_db_error)?;
    Ok(rows
        .into_iter()
        .map(|(id, user_id, min_session_epoch, attempts)| {
            (
                SessionRevocation {
                    id,
                    user_id,
                    min_session_epoch,
                },
                attempts,
            )
        })
        .collect())
}

pub async fn confirm_session_revocations_batch(
    pool: &crate::db::PgPool,
    completed: &[(i64, i64)],
) -> AppResult<()> {
    if completed.is_empty() {
        return Ok(());
    }
    let (ids, epochs): (Vec<_>, Vec<_>) = completed.iter().copied().unzip();
    sqlx::query(
        "DELETE FROM session_revocation_outbox AS pending
         USING UNNEST($1::bigint[], $2::bigint[]) AS completed(user_id, epoch)
         WHERE pending.user_id = completed.user_id
           AND pending.min_session_epoch <= completed.epoch",
    )
    .bind(ids)
    .bind(epochs)
    .execute(pool)
    .await
    .map_err(map_db_error)?;
    Ok(())
}

pub async fn retry_session_revocation(
    pool: &crate::db::PgPool,
    id: i64,
    delay_secs: i64,
) -> AppResult<()> {
    retry_session_revocations_batch(pool, &[(id, delay_secs)]).await
}

pub async fn retry_session_revocations_batch(
    pool: &crate::db::PgPool,
    failed: &[(i64, i64)],
) -> AppResult<()> {
    if failed.is_empty() {
        return Ok(());
    }
    let (ids, delays): (Vec<_>, Vec<_>) = failed.iter().copied().unzip();
    sqlx::query(
        "UPDATE session_revocation_outbox AS pending
         SET attempts = pending.attempts + 1,
             next_retry_at = NOW() + retry.delay_secs * INTERVAL '1 second'
         FROM UNNEST($1::bigint[], $2::bigint[]) AS retry(id, delay_secs)
         WHERE pending.id = retry.id",
    )
    .bind(ids)
    .bind(delays)
    .execute(pool)
    .await
    .map_err(map_db_error)?;
    Ok(())
}

pub async fn enqueue_session_revocations(
    tx: &mut Transaction<'_, Postgres>,
    user_epochs: &[(i64, i64)],
) -> AppResult<Vec<SessionRevocation>> {
    if user_epochs.is_empty() {
        return Ok(Vec::new());
    }
    let (user_ids, versions): (Vec<_>, Vec<_>) = user_epochs.iter().copied().unzip();
    let rows: Vec<(i64, i64, i64)> = sqlx::query_as(
        "INSERT INTO session_revocation_outbox (user_id, min_session_epoch)
         SELECT user_id, version
         FROM UNNEST($1::bigint[], $2::bigint[]) AS input(user_id, version)
         RETURNING id, user_id, min_session_epoch",
    )
    .bind(user_ids)
    .bind(versions)
    .fetch_all(&mut **tx)
    .await
    .map_err(map_db_error)?;
    Ok(rows
        .into_iter()
        .map(|(id, user_id, min_session_epoch)| SessionRevocation {
            id,
            user_id,
            min_session_epoch,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use crate::config::{ApiConfig, JudgerConfig};

    #[test]
    fn cache_settings_validate_defaults_overrides_and_judger_exclusion() {
        let defaults = ApiConfig::from_lookup(|_| None).unwrap();
        assert_eq!(defaults.cache.lock_lease_ms, 5_000);
        assert_eq!(defaults.cache.lock_renew_interval_ms, 1_500);
        assert!(defaults.cache.v2_read_enabled);
        let config = ApiConfig::from_toml_and_lookup(
            Some("[cache]\nlock_lease_ms=4000\nnegative_ttl_secs=12"),
            |key| match key {
                "CACHE_LOCK_LEASE_MS" => Some("3000".into()),
                "CACHE_LOCK_RENEW_INTERVAL_MS" => Some("1000".into()),
                "CACHE_V2_READ_ENABLED" => Some("false".into()),
                _ => None,
            },
        )
        .unwrap();
        assert_eq!(config.cache.lock_lease_ms, 3_000);
        assert_eq!(config.cache.lock_renew_interval_ms, 1_000);
        assert_eq!(config.cache.negative_ttl_secs, 12);
        assert!(!config.cache.v2_read_enabled);
        for (key, value) in [
            ("CACHE_LOCK_LEASE_MS", "1999"),
            ("CACHE_LOCK_RENEW_INTERVAL_MS", "2500"),
            ("CACHE_LOCK_WAIT_BUDGET_MS", "99"),
            ("CACHE_LOADER_DEADLINE_MS", "60001"),
            ("CACHE_NEGATIVE_TTL_SECS", "301"),
            ("CACHE_AUTHZ_MAX_TTL_SECS", "901"),
        ] {
            assert!(ApiConfig::from_lookup(|candidate| {
                (candidate == key).then(|| value.to_owned())
            })
            .is_err());
        }
        assert!(JudgerConfig::from_toml_and_lookup(Some("[cache]"), |_| None).is_err());
    }
}
