use crate::{AuthSession, SessionStore};
use rhenium_core::UserId;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct StoredSession {
    #[serde(flatten)]
    pub session: AuthSession,
    #[serde(default)]
    pub session_epoch: Option<i64>,
}

impl StoredSession {
    pub fn versioned(session: AuthSession, session_epoch: i64) -> Self {
        Self {
            session,
            session_epoch: Some(session_epoch),
        }
    }
}

impl SessionStore {
    /// The committed outbox entry remains available for the sweep on failure.
    pub async fn try_complete_session_revocation(&self, user_id: UserId, min_epoch: i64) {
        if let Err(error) = self.revoke_user_sessions_at_epoch(user_id, min_epoch).await {
            tracing::warn!(%user_id, min_epoch, %error, "Session revocation deferred to the outbox sweep");
        }
    }
}

#[cfg(test)]
#[path = "session_epoch_tests.rs"]
mod tests;
