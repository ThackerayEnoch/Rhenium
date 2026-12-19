use super::{expired, AuthzContext};
use crate::AuthSession;
use rhenium_core::{AppResult, UtcDateTime};
use rhenium_infra::authz_read::{load_authoritative_user_rbac, PgConnection};

/// Call after the transaction has obtained the locks that protect the resource.
pub async fn actor(
    connection: &mut PgConnection,
    original: &AuthSession,
) -> AppResult<AuthSession> {
    let facts = load_authoritative_user_rbac(connection, original.user_id)
        .await?
        .filter(|facts| facts.active_at(UtcDateTime::now()))
        .ok_or_else(expired)?;
    if AuthzContext::current()
        .and_then(|context| context.session_epoch())
        .is_some_and(|session_epoch| session_epoch != facts.session_epoch)
    {
        return Err(expired());
    }
    let mut actor = original.clone();
    actor.roles = facts.roles;
    actor.perms = facts.perms;
    Ok(actor)
}

pub async fn require(
    connection: &mut PgConnection,
    original: &AuthSession,
    permission: &str,
) -> AppResult<()> {
    crate::PolicyGuard::require_permission(&actor(connection, original).await?, permission)
}
