use rhenium_auth::SessionStore;
use rhenium_core::{AppResult, UserId};
use rhenium_infra::{
    cache::{CacheClient, RedisKey},
    db::{
        confirm_session_revocations_batch, due_session_revocations,
        retry_session_revocations_batch, PgPool,
    },
};
use std::time::Duration;
use tokio::{task::JoinHandle, time::MissedTickBehavior};

const BATCH_SIZE: i64 = 100;
const RETRY_LIMIT_SECS: u64 = 3_600;

pub fn spawn(
    pool: PgPool,
    cache: CacheClient,
    sessions: SessionStore,
    mut shutdown: tokio::sync::watch::Receiver<bool>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(5));
        interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                _ = shutdown.changed() => {
                    if *shutdown.borrow() { break; }
                }
                _ = interval.tick() => {
                    let result = cache.try_with_lock(
                        RedisKey::LockCronJob("session_revocation_sweep"),
                        Duration::from_secs(30),
                        || sweep_batch(&pool, &sessions),
                    ).await;
                    if let Err(error) = result {
                        tracing::warn!(%error, "Session revocation sweep failed");
                    }
                }
            }
        }
    })
}

async fn sweep_batch(pool: &PgPool, sessions: &SessionStore) -> AppResult<()> {
    let due = due_session_revocations(pool, BATCH_SIZE).await?;
    let mut completed = Vec::with_capacity(due.len());
    let mut failed = Vec::new();
    for (revocation, attempts) in due {
        let Some(user_id) = UserId::new(revocation.user_id) else {
            tracing::error!(
                outbox_id = revocation.id,
                user_id = revocation.user_id,
                "Invalid user id in revocation outbox"
            );
            continue;
        };
        match sessions
            .revoke_session_cache_at_epoch(user_id, revocation.min_session_epoch)
            .await
        {
            Ok(()) => {
                completed.push((revocation.user_id, revocation.min_session_epoch));
            }
            Err(error) => {
                let delay = 2_u64
                    .saturating_pow(attempts.clamp(0, 12) as u32)
                    .min(RETRY_LIMIT_SECS);
                failed.push((revocation.id, delay as i64));
                tracing::warn!(outbox_id = revocation.id, %error, "Session revocation will be retried");
            }
        }
    }
    // Schedule failed rows before confirming successes. A newer successful floor
    // can legitimately clear an earlier failed cleanup for the same user.
    if let Err(error) = retry_session_revocations_batch(pool, &failed).await {
        tracing::warn!(%error, "Failed to schedule session revocation retries");
    }
    confirm_session_revocations_batch(pool, &completed).await
}
